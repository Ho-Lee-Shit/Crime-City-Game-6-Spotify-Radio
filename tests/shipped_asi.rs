//! Loads the exact file that ships (package\plugins\spotify_phone.asi) the way VISE does:
//! LoadLibrary, vise_plugin_init with a host table laid out like vise.h (ABI 1.3), a
//! "state" command through the subscribed callback, then vise_plugin_shutdown.
//! Ignored by default: it reads this PC's media session and Spotify link.
//! `cargo test --release --test shipped_asi -- --ignored --nocapture`

use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Clone, Copy)]
struct StrView {
    data: *const u8,
    len: usize,
}
impl StrView {
    fn of(s: &str) -> Self {
        Self { data: s.as_ptr(), len: s.len() }
    }
    unsafe fn text(self) -> String {
        if self.data.is_null() { return String::new(); }
        String::from_utf8_lossy(std::slice::from_raw_parts(self.data, self.len)).into_owned()
    }
}
#[repr(C)]
struct Handle { id: u32, generation: u32 }
type EventFn = unsafe extern "C" fn(*mut c_void, StrView, StrView);
#[repr(C)]
struct Host {
    size: u32, abi_major: u16, abi_minor: u16, ctx: *mut c_void,
    log: unsafe extern "C" fn(*mut c_void, i32, StrView),
    unused: [usize; 10],
    subscribe: unsafe extern "C" fn(*mut c_void, StrView, EventFn, *mut c_void, *mut Handle) -> i32,
    unsubscribe: usize,
    emit: unsafe extern "C" fn(*mut c_void, StrView, StrView, u32) -> i32,
}
#[repr(C)]
struct Info { size: u32, abi_major: u16, abi_minor: u16, name: StrView, version: StrView, author: StrView }

static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static EMITS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static SUBS: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());

unsafe extern "C" fn log(_: *mut c_void, _: i32, m: StrView) { LOGS.lock().unwrap().push(m.text()); }
unsafe extern "C" fn subscribe(_: *mut c_void, n: StrView, f: EventFn, _: *mut c_void, h: *mut Handle) -> i32 {
    SUBS.lock().unwrap().push((n.text(), f as usize));
    (*h).id = 1;
    0
}
unsafe extern "C" fn emit(_: *mut c_void, n: StrView, p: StrView, _: u32) -> i32 {
    EMITS.lock().unwrap().push((n.text(), p.text()));
    0
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}

#[test]
#[ignore]
fn shipped_asi_loads_and_answers() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "\\package\\plugins\\spotify_phone.asi");
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let m = unsafe { LoadLibraryW(wide.as_ptr()) };
    assert!(!m.is_null(), "LoadLibrary failed (missing DLL dependency?)");
    let init = unsafe { GetProcAddress(m, b"vise_plugin_init\0".as_ptr()) };
    let shutdown = unsafe { GetProcAddress(m, b"vise_plugin_shutdown\0".as_ptr()) };
    assert!(!init.is_null() && !shutdown.is_null(), "exports");
    let init: unsafe extern "C" fn(*const Host, *mut Info) -> i32 = unsafe { std::mem::transmute(init) };
    let shutdown: unsafe extern "C" fn(*const Host) = unsafe { std::mem::transmute(shutdown) };

    let host = Box::leak(Box::new(Host {
        size: std::mem::size_of::<Host>() as u32, abi_major: 1, abi_minor: 6, ctx: std::ptr::null_mut(),
        log, unused: [0; 10], subscribe, unsubscribe: 0, emit,
    }));
    let mut info: Info = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { init(host, &mut info) }, 0, "vise_plugin_init");
    println!("PLUGIN: {} {} (abi {}.{})", unsafe { info.name.text() }, unsafe { info.version.text() }, info.abi_major, info.abi_minor);
    println!("LOGS: {:?}", LOGS.lock().unwrap());
    let subs = SUBS.lock().unwrap().clone();
    assert_eq!(subs.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["spotify:cmd", "spotify:screen"]);
    let f = subs[0].1;
    let f: EventFn = unsafe { std::mem::transmute(f) };

    let t = Instant::now();
    let cmd = r#"{"cmd":"state","full":true}"#;
    unsafe { f(std::ptr::null_mut(), StrView::of("spotify:cmd"), StrView::of(cmd)) };
    while EMITS.lock().unwrap().is_empty() && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let emits = EMITS.lock().unwrap().clone();
    println!("ANSWER in {:?}: {:?}", t.elapsed(), emits);
    assert_eq!(emits[0].0, "spotify:state");
    let st: serde_json::Value = serde_json::from_str(&emits[0].1).unwrap();
    assert!(st.get("spotify").is_some() && st.get("logged_in").is_some());
    assert_eq!(st["radio_mod"], false, "vi_radio is not loaded in this test process");

    // the 3D phone's side: says hello, sends a picture; without a game there is no phone to show it on
    let g: EventFn = unsafe { std::mem::transmute(subs[1].1) };
    unsafe { g(std::ptr::null_mut(), StrView::of("spotify:screen"), StrView::of(r#"{"hello":true}"#)) };
    unsafe { g(std::ptr::null_mut(), StrView::of("spotify:screen"), StrView::of(r#"{"draw":["r 0 0 512 1024 000000ff 0"],"keys":0}"#)) };
    std::thread::sleep(Duration::from_millis(1500));
    let glass: Vec<_> = EMITS.lock().unwrap().iter().filter(|e| e.0 == "spotify:glass").cloned().collect();
    assert!(glass[0].1.contains("fonts"));
    println!("PHONE: {:?}\nLOGS: {:?}", &glass[1..], LOGS.lock().unwrap().iter().filter(|l| l.contains("phone screen")).collect::<Vec<_>>());
    assert!(LOGS.lock().unwrap().iter().any(|l| l.contains("watching the game's phone texture")));

    unsafe { shutdown(host) };
}
