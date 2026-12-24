//! VISE native plugin: bridges the Luau phone app (scripts/spotify_phone.luau)
//! to the Spotify Web API. Luau emits `spotify:cmd`, we answer with
//! `spotify:state`, `spotify:list` and `spotify:error`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{mpsc, Mutex};

pub mod phone;
pub mod smtc;
pub mod spotify;

// ---- VISE C ABI (sdk/include/vise.h, ABI 1.3 subset) ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StrView {
    data: *const u8,
    len: usize,
}

impl StrView {
    const fn new(s: &'static str) -> Self {
        Self { data: s.as_ptr(), len: s.len() }
    }
    fn of(s: &str) -> Self {
        Self { data: s.as_ptr(), len: s.len() }
    }
    unsafe fn to_string(self) -> String {
        if self.data.is_null() || self.len == 0 {
            return String::new();
        }
        String::from_utf8_lossy(std::slice::from_raw_parts(self.data, self.len)).into_owned()
    }
}

#[repr(C)]
pub struct Handle {
    id: u32,
    generation: u32,
}

type HudFn = unsafe extern "C" fn(*mut c_void, *const c_void);
type EventFn = unsafe extern "C" fn(*mut c_void, StrView, StrView);

#[repr(C)]
pub struct HostApi {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    ctx: *mut c_void,
    log: Option<unsafe extern "C" fn(*mut c_void, i32, StrView)>,
    // register_tick .. target_image (ABI 1.0-1.2), unused here.
    _unused: [usize; 10],
    subscribe_event:
        Option<unsafe extern "C" fn(*mut c_void, StrView, EventFn, *mut c_void, *mut Handle) -> i32>,
    _unsubscribe_event: usize,
    emit_event: Option<unsafe extern "C" fn(*mut c_void, StrView, StrView, u32) -> i32>,
}

#[repr(C)]
pub struct PluginInfo {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    name: StrView,
    version: StrView,
    author: StrView,
}

const VISE_OK: i32 = 0;
const VISE_ERR_INVALID_ARG: i32 = 1;
const VISE_ERR_ABI_MISMATCH: i32 = 2;
const EMIT_DEFERRED: u32 = 1;
/// `register_hud` in the host table (ABI 1.4): read only when the table is long enough.
const REGISTER_HUD_AT: usize = 152;

static HOST: AtomicPtr<HostApi> = AtomicPtr::new(std::ptr::null_mut());
static TX: Mutex<Option<mpsc::Sender<String>>> = Mutex::new(None);

/// Send an event to Luau. Safe from any thread (VISE queues it for the next tick).
pub fn emit(name: &str, json: &str) {
    let h = HOST.load(Ordering::SeqCst);
    if h.is_null() {
        return;
    }
    // ponytail: tiny race if VISE unloads mid-call; the host table outlives plugins in practice.
    unsafe {
        if let Some(f) = (*h).emit_event {
            f((*h).ctx, StrView::of(name), StrView::of(json), EMIT_DEFERRED);
        }
    }
}

pub fn log(msg: &str) {
    let h = HOST.load(Ordering::SeqCst);
    if h.is_null() {
        return;
    }
    unsafe {
        if let Some(f) = (*h).log {
            f((*h).ctx, 2, StrView::of(msg));
        }
    }
}

unsafe extern "C" fn on_cmd(_user: *mut c_void, _name: StrView, payload: StrView) {
    // Runs on the game's script thread: never block here, hand off to the worker.
    let json = payload.to_string();
    // Per-frame selective input block: ViceHook keeps only typing virtual keys from the game on this frame.
    if json.contains("\"block_typing\"") {
        if let Some(typed) = phone::keys::block_typing_keys() {
            // The phone worker already owns the proven native -> Luau event and runs off the script thread.
            phone::message(&serde_json::json!({ "typed": typed }).to_string());
        }
        return;
    }
    if let Ok(guard) = TX.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(json);
        }
    }
}

unsafe extern "C" fn on_screen(_user: *mut c_void, _name: StrView, payload: StrView) {
    phone::message(&payload.to_string());
}

unsafe extern "C" fn on_frame(_user: *mut c_void, _draw: *const c_void) {
    phone::game_draws();
}

#[no_mangle]
pub unsafe extern "C" fn vise_plugin_init(host: *const HostApi, info: *mut PluginInfo) -> i32 {
    if host.is_null() || info.is_null() {
        return VISE_ERR_INVALID_ARG;
    }
    let h = &*host;
    if h.abi_major != 1 || h.abi_minor < 3 || h.subscribe_event.is_none() || h.emit_event.is_none() {
        return VISE_ERR_ABI_MISMATCH;
    }
    *info = PluginInfo {
        size: std::mem::size_of::<PluginInfo>() as u32,
        abi_major: 1,
        abi_minor: 3,
        name: StrView::new("spotify-phone"),
        version: StrView::new(env!("CARGO_PKG_VERSION")),
        author: StrView::new("spotify-phone"),
    };
    HOST.store(host as *mut HostApi, Ordering::SeqCst);
    spotify::install_fonts();
    log(&format!("spotify-phone: scripts folder {}", spotify::scripts_dir().display()));

    let (tx, rx) = mpsc::channel();
    *TX.lock().unwrap() = Some(tx);
    std::thread::spawn(move || spotify::worker(rx));

    let mut handle = Handle { id: 0, generation: 0 };
    let sub = h.subscribe_event.unwrap();
    let st = sub(h.ctx, StrView::new("spotify:cmd"), on_cmd, std::ptr::null_mut(), &mut handle);
    let mut handle = Handle { id: 0, generation: 0 };
    if st == VISE_OK && sub(h.ctx, StrView::new("spotify:screen"), on_screen, std::ptr::null_mut(), &mut handle) == VISE_OK {
        phone::start("spotify:glass", spotify::scripts_dir());
        if h.abi_minor >= 4 && h.size as usize >= REGISTER_HUD_AT + 8 {
            type Register = unsafe extern "C" fn(*mut c_void, HudFn, *mut c_void, *mut Handle) -> i32;
            if let Some(hud) = host.cast::<u8>().add(REGISTER_HUD_AT).cast::<Option<Register>>().read() {
                hud(h.ctx, on_frame, std::ptr::null_mut(), &mut Handle { id: 0, generation: 0 });
            }
        }
    }
    if st == VISE_OK {
        log("spotify-phone: ready");
    }
    st
}

#[no_mangle]
pub unsafe extern "C" fn vise_plugin_shutdown(_host: *const HostApi) {
    phone::stop();
    HOST.store(std::ptr::null_mut(), Ordering::SeqCst);
    // Dropping the sender ends the worker loop after its current request.
    if let Ok(mut g) = TX.lock() {
        g.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    static EMITTED: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    static SUB: Mutex<Option<usize>> = Mutex::new(None);
    static SCREEN: Mutex<Option<usize>> = Mutex::new(None);
    static FRAMES: Mutex<Option<usize>> = Mutex::new(None);

    unsafe extern "C" fn fake_log(_: *mut c_void, _: i32, _: StrView) {}
    unsafe extern "C" fn fake_sub(_: *mut c_void, name: StrView, f: EventFn, _: *mut c_void, h: *mut Handle) -> i32 {
        match name.to_string().as_str() {
            "spotify:cmd" => *SUB.lock().unwrap() = Some(f as usize),
            "spotify:screen" => *SCREEN.lock().unwrap() = Some(f as usize),
            other => panic!("{other}"),
        }
        (*h).id = 1;
        VISE_OK
    }
    unsafe extern "C" fn fake_emit(_: *mut c_void, n: StrView, p: StrView, flags: u32) -> i32 {
        assert_eq!(flags, EMIT_DEFERRED);
        EMITTED.lock().unwrap().push((n.to_string(), p.to_string()));
        VISE_OK
    }

    unsafe extern "C" fn fake_hud(_: *mut c_void, f: HudFn, _: *mut c_void, _: *mut Handle) -> i32 {
        *FRAMES.lock().unwrap() = Some(f as usize);
        VISE_OK
    }

    /// The table of a VISE with ABI 1.4 or later: register_hud right after three more entries.
    #[repr(C)]
    struct NewerHost {
        base: HostApi,
        more: [usize; 3],
        register_hud: unsafe extern "C" fn(*mut c_void, HudFn, *mut c_void, *mut Handle) -> i32,
    }

    #[test]
    fn host_roundtrip() {
        // Same offsets as vise.h: emit_event sits at byte 120.
        assert_eq!(std::mem::offset_of!(HostApi, emit_event), 120);
        let host = Box::leak(Box::new(NewerHost { base: HostApi {
            size: std::mem::size_of::<NewerHost>() as u32,
            abi_major: 1,
            abi_minor: 6,
            ctx: std::ptr::null_mut(),
            log: Some(fake_log),
            _unused: [0; 10],
            subscribe_event: Some(fake_sub),
            _unsubscribe_event: 0,
            emit_event: Some(fake_emit),
        }, more: [0; 3], register_hud: fake_hud }));
        assert_eq!(std::mem::offset_of!(NewerHost, register_hud), REGISTER_HUD_AT);
        let host: *const HostApi = (host as *const NewerHost).cast();
        let mut info: PluginInfo = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { vise_plugin_init(host, &mut info) }, VISE_OK);
        assert_eq!(unsafe { info.name.to_string() }, "spotify-phone");

        // Luau sends a bogus command; the worker must answer with spotify:error, not crash.
        let f: EventFn = unsafe { std::mem::transmute(SUB.lock().unwrap().unwrap()) };
        let p = r#"{"cmd":"nope"}"#;
        unsafe { f(std::ptr::null_mut(), StrView::of("spotify:cmd"), StrView::of(p)) };
        for _ in 0..50 {
            if !EMITTED.lock().unwrap().is_empty() { break; }
            std::thread::sleep(Duration::from_millis(20));
        }
        let got = EMITTED.lock().unwrap().clone();
        assert_eq!(got[0].0, "spotify:error");
        // the script says hello: it gets the fonts' widths and the state of the phone
        assert!(FRAMES.lock().unwrap().is_some(), "asks VISE to say when the game draws");
        let f: EventFn = unsafe { std::mem::transmute(SCREEN.lock().unwrap().unwrap()) };
        unsafe { f(std::ptr::null_mut(), StrView::of("spotify:screen"), StrView::of(r#"{"hello":true}"#)) };
        let mut glass = Vec::new();
        for _ in 0..100 {
            glass = EMITTED.lock().unwrap().iter().filter(|e| e.0 == "spotify:glass").cloned().collect();
            if glass.len() >= 2 { break; }
            std::thread::sleep(Duration::from_millis(20));
        }
        let fonts: serde_json::Value = serde_json::from_str(&glass[0].1).unwrap();
        assert!(fonts["fonts"]["bold"][0].as_str().unwrap().starts_with("32:"));
        assert!(glass[0].1.len() < 32768, "fits one VISE event: {}", glass[0].1.len());
        assert_eq!(serde_json::from_str::<serde_json::Value>(&glass[1].1).unwrap()["live"], false);
        assert!(got[0].1.contains("commande inconnue"));
        unsafe { vise_plugin_shutdown(host) };
    }
}
