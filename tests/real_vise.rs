//! Everything real but the game: the official VISE script engine (vise-luau.asi from VISE's
//! Developer SDK), this mod's script and its .asi, and a phone screen made on this PC's graphics
//! card. The test plays VISE's core: events, ticks, the phone's home and the keyboard.
//!
//! `set VISE_SDK=<folder with bin\vise-luau.asi>` (and `set VISE_ABI_MINOR=10` for VISE 0.9.x) then
//! `cargo test --release --test real_vise -- --ignored --nocapture`
//! MOD_ASI names another .asi than target\release's.

#![allow(function_casts_as_integer)]

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{Interface, PCSTR};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const APP: &str = "spotify";
const NAME: &str = "spotify_phone";
const LABEL: &str = "Spotify";
const RIGHTS_TO_LIBRARY: usize = 3;

#[repr(C)]
#[derive(Clone, Copy)]
struct Str { data: *const u8, len: usize }
impl Str {
    fn of(s: &str) -> Str { Str { data: s.as_ptr(), len: s.len() } }
    unsafe fn text(self) -> String {
        if self.data.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(self.data, self.len)).into_owned() }
    }
}
type EventFn = unsafe extern "C" fn(*mut c_void, Str, Str);
type TickFn = unsafe extern "C" fn(*mut c_void, f64);
type HudFn = unsafe extern "C" fn(*mut c_void, *const c_void);

static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static QUEUE: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static SEEN: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static SUBS: Mutex<Vec<(String, usize, usize)>> = Mutex::new(Vec::new());
static TICKS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
static HUDS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
static TEXTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static TILE: Mutex<Option<(String, String, u64, u32)>> = Mutex::new(None);
static PHONE_OPEN: AtomicBool = AtomicBool::new(false);
static LAUNCHED: AtomicU32 = AtomicU32::new(0);
static REMOVED: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn unsupported() -> i32 { 3 }
unsafe extern "C" fn nothing() -> i32 { 0 }
unsafe extern "C" fn log(_: *mut c_void, level: i32, m: Str) { LOGS.lock().unwrap().push(format!("[{level}] {}", m.text())) }
unsafe extern "C" fn register_tick(_: *mut c_void, f: TickFn, u: *mut c_void, h: *mut u32) -> i32 { TICKS.lock().unwrap().push((f as usize, u as usize)); *h = 1; 0 }
unsafe extern "C" fn capability(_: *mut c_void, n: Str, out: *mut i32) -> i32 { *out = ["script_tick", "events"].contains(&n.text().as_str()) as i32; 0 }
unsafe extern "C" fn subscribe(_: *mut c_void, n: Str, f: EventFn, u: *mut c_void, h: *mut u32) -> i32 { SUBS.lock().unwrap().push((n.text(), f as usize, u as usize)); *h = 1; 0 }
unsafe extern "C" fn emit(_: *mut c_void, n: Str, p: Str, _: u32) -> i32 {
    assert!(p.len <= 32768, "over VISE's event size");
    QUEUE.lock().unwrap().push((n.text(), p.text()));
    0
}
unsafe extern "C" fn register_hud(_: *mut c_void, f: HudFn, u: *mut c_void, h: *mut u32) -> i32 { HUDS.lock().unwrap().push((f as usize, u as usize)); *h = 1; 0 }

// VISE's phone home
unsafe extern "C" fn picture_load(_: *mut c_void, path: *const c_char, _: *const c_char, out: *mut u64) -> i32 {
    assert!(CStr::from_ptr(path).to_string_lossy().ends_with("icon.png"));
    *out = 0x1234_5678_9ABC_DEF0;
    0
}
unsafe extern "C" fn add_clone(_: *mut c_void, n: *const c_char, l: *const c_char, icon: u64, stock: u32, out: *mut u32) -> i32 {
    *TILE.lock().unwrap() = Some((CStr::from_ptr(n).to_string_lossy().into(), CStr::from_ptr(l).to_string_lossy().into(), icon, stock));
    *out = 77;
    0
}
unsafe extern "C" fn app_poll(_: *mut c_void, id: u32, out: *mut u32) -> i32 { assert_eq!(id, 77); *out = LAUNCHED.swap(0, SeqCst); 0 }
unsafe extern "C" fn app_remove(_: *mut c_void, id: u32) -> i32 { REMOVED.store(id, SeqCst); 0 }
unsafe extern "C" fn is_open(_: *mut c_void, out: *mut i32) -> i32 { *out = PHONE_OPEN.load(SeqCst) as i32; 0 }
// VISE's overlay
unsafe extern "C" fn viewport(_: *mut c_void, w: *mut f32, h: *mut f32) { *w = 1920.0; *h = 1080.0 }
unsafe extern "C" fn measure(_: *mut c_void, t: *const c_char, _: u32, w: *mut f32, h: *mut f32) { *w = CStr::from_ptr(t).to_bytes().len() as f32 * 7.0; *h = 14.0 }
unsafe extern "C" fn load_font(_: *mut c_void, _: *const c_char, _: f32) -> u32 { 5 }
unsafe extern "C" fn draw_text(_: *mut c_void, _: f32, _: f32, t: *const c_char, _: f32, _: f32, _: f32, _: f32, _: u32) { TEXTS.lock().unwrap().push(CStr::from_ptr(t).to_string_lossy().into()) }

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: PCSTR) -> *const c_void;
}
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vk: i32) -> i16;
}

unsafe fn load(path: &std::path::Path) -> impl Fn(&str) -> *const c_void {
    let w: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let m = LoadLibraryW(w.as_ptr());
    assert!(!m.is_null(), "cannot load {}", path.display());
    move |name| {
        let z = format!("{name}\0");
        let p = GetProcAddress(m, PCSTR(z.as_ptr()));
        assert!(!p.is_null(), "{name} missing");
        p
    }
}

struct Vise { dispatch_ui: unsafe extern "C" fn(i32) -> i32, set_key: unsafe extern "C" fn(Str, i32) -> i32 }
impl Vise {
    /// One script tick, then one overlay frame.
    unsafe fn tick(&self) {
        let events: Vec<_> = std::mem::take(&mut *QUEUE.lock().unwrap());
        let subs = SUBS.lock().unwrap().clone();
        for (name, payload) in events {
            // what the script says goes to the .asi, what the .asi says to the scripts ("*")
            let from_script = name.ends_with(":cmd") || name.ends_with(":screen");
            for (want, f, u) in &subs {
                if if from_script { *want == name } else { want == "*" } {
                    let f: EventFn = std::mem::transmute(*f);
                    f(*u as *mut c_void, Str::of(&name), Str::of(&payload));
                }
            }
            SEEN.lock().unwrap().push((name, payload));
        }
        for (f, u) in TICKS.lock().unwrap().clone() {
            let f: TickFn = std::mem::transmute(f);
            f(u as *mut c_void, 1.0 / 30.0);
        }
        TEXTS.lock().unwrap().clear();
        (self.dispatch_ui)(0);
        for (f, u) in HUDS.lock().unwrap().clone() {
            let f: HudFn = std::mem::transmute(f);
            f(u as *mut c_void, std::ptr::null());
        }
        std::thread::sleep(Duration::from_millis(33));
    }
    unsafe fn run(&self, n: usize) { for _ in 0..n { self.tick() } }
    unsafe fn key(&self, k: &str) {
        assert_eq!((self.set_key)(Str::of(k), 1), 0, "{k}");
        self.run(2);
        (self.set_key)(Str::of(k), 0);
        self.run(2);
    }
    unsafe fn until(&self, what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(8), "never: {what}\n{}\n{}", LOGS.lock().unwrap().join("\n"), SEEN.lock().unwrap().iter().map(|e| format!("{} {}", e.0, e.1.chars().take(150).collect::<String>())).collect::<Vec<_>>().join("\n"));
            self.tick();
        }
        println!("{what}: {:?}", t.elapsed());
    }
}
fn say(what: &str, json: &str) { QUEUE.lock().unwrap().push((format!("{APP}:{what}"), json.into())) }
fn last(what: &str) -> serde_json::Value {
    let name = format!("{APP}:{what}");
    SEEN.lock().unwrap().iter().rev().find(|e| e.0 == name).map(|e| serde_json::from_str(&e.1).unwrap()).unwrap_or_default()
}
fn live() -> bool { last("glass")["live"] == true }
fn sent(what: &str, f: impl Fn(&serde_json::Value) -> bool) -> bool {
    let name = format!("{APP}:{what}");
    SEEN.lock().unwrap().iter().any(|e| e.0 == name && f(&serde_json::from_str(&e.1).unwrap()))
}

/// The game opens the phone: a new screen and a view of it.
unsafe fn open_phone(dev: &ID3D12Device, heap: &ID3D12DescriptorHeap) -> ID3D12Resource {
    let mut t: Option<ID3D12Resource> = None;
    dev.CreateCommittedResource(
        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() },
        D3D12_HEAP_FLAG_NONE,
        &D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: 512, Height: 1024, DepthOrArraySize: 1, MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, ..Default::default() },
        D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut t).unwrap();
    let t = t.unwrap();
    dev.CreateShaderResourceView(&t, None, heap.GetCPUDescriptorHandleForHeapStart());
    PHONE_OPEN.store(true, SeqCst);
    t
}

#[test]
#[ignore]
fn works_with_the_official_vise() {
    let sdk = std::env::var("VISE_SDK").expect("set VISE_SDK to the folder that holds bin\\vise-luau.asi");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let asi = std::env::var("MOD_ASI").map(Into::into).unwrap_or_else(|_| root.join(format!("target/release/{NAME}.dll")));
    // a launcher's folder, as a player has it: VISE's engine and this mod's files, nothing else
    let stage = std::env::temp_dir().join(format!("{NAME}-real-vise-{}", std::process::id()));
    for d in ["plugins", &format!("scripts/{NAME}")] { std::fs::create_dir_all(stage.join(d)).unwrap() }
    std::fs::copy(std::path::Path::new(&sdk).join("bin/vise-luau.asi"), stage.join("plugins/vise-luau.asi")).unwrap();
    std::fs::copy(asi, stage.join(format!("plugins/{NAME}.asi"))).unwrap();
    std::fs::copy(root.join(format!("scripts/{NAME}.luau")), stage.join(format!("scripts/{NAME}.luau"))).unwrap();
    std::fs::copy(root.join(format!("scripts/{NAME}/icon.png")), stage.join(format!("scripts/{NAME}/icon.png"))).unwrap();
    unsafe {
        std::hint::black_box(GetAsyncKeyState(0x41)); // this program reads the keyboard like a launcher does
        // VISE's host table: 28 functions after the context, the same in ABI 1.8 (VISE 0.8.0) and 1.10 (VISE 0.9.5).
        // VISE_ABI_MINOR=10 for a newer vise-luau.asi, which refuses an older host.
        let minor: usize = std::env::var("VISE_ABI_MINOR").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
        let mut f = [unsupported as usize; 28];
        for (i, p) in [(0, log as usize), (1, register_tick as usize), (3, capability as usize), (11, subscribe as usize), (13, emit as usize), (17, register_hud as usize)] { f[i] = p }
        let host: &'static mut [usize] = Box::leak([8 + 8 + 28 * 8 | (1 | minor << 16) << 32, 0].into_iter().chain(f).collect::<Vec<_>>().into_boxed_slice());
        type Init = unsafe extern "C" fn(*const usize, *mut [usize; 7]) -> i32;
        let mut inits = Vec::new();
        for file in ["vise-luau.asi", &format!("{NAME}.asi")] {
            let sym = load(&stage.join("plugins").join(file));
            let init: Init = std::mem::transmute(sym("vise_plugin_init"));
            let mut info = [0usize; 7];
            assert_eq!(init(host.as_ptr(), &mut info), 0, "{file}\n{}", LOGS.lock().unwrap().join("\n"));
            inits.push(sym);
        }
        let luau = &inits[0];
        // the overlay: 28 functions; the phone and the rest of the game's UI: 78
        let mut ui = vec![256 - 16, 1usize];
        ui.extend([nothing as usize; 28]);
        ui[0] = 16 + 28 * 8;
        for (i, p) in [(18, measure as usize), (15, load_font as usize), (19, draw_text as usize), (24, viewport as usize)] { ui[2 + i] = p }
        let mut game_ui = vec![(16 + 8 + 78 * 8) | 1 << 32, 1, 1];
        game_ui.extend([unsupported as usize; 78]);
        for (i, p) in [(33, picture_load as usize), (16, app_remove as usize), (47, add_clone as usize), (45, app_poll as usize), (39, is_open as usize)] { game_ui[3 + i] = p }
        let (ui, game_ui) = (Box::leak(ui.into_boxed_slice()), Box::leak(game_ui.into_boxed_slice()));
        let set: unsafe extern "C" fn(*const usize) -> i32 = std::mem::transmute(luau("vise_luau_set_ui_bridge"));
        assert_eq!(set(ui.as_ptr()), 0);
        let set: unsafe extern "C" fn(*const usize) -> i32 = std::mem::transmute(luau("vise_luau_set_gameui_bridge"));
        assert_eq!(set(game_ui.as_ptr()), 0);
        let vise = Vise { dispatch_ui: std::mem::transmute(luau("vise_luau_dispatch_ui")), set_key: std::mem::transmute(luau("vise_luau_set_test_key")) };
        (vise.set_key)(Str::of("F12"), 0); // from here on, the real keyboard is not read by scripts
        let watch: unsafe extern "C" fn(Str) -> i32 = std::mem::transmute(luau("vise_luau_watch_directory"));
        let dir = stage.join("scripts").to_string_lossy().into_owned();
        assert_eq!(watch(Str::of(&dir)), 0);

        vise.until("the tile is on the phone", || TILE.lock().unwrap().is_some());
        assert_eq!(TILE.lock().unwrap().clone().unwrap(), (NAME.into(), LABEL.into(), 0x1234_5678_9ABC_DEF0, 0x5E18DE2B));
        vise.until("the letters' widths are known", || sent("glass", |v| v["fonts"]["bold"].is_array()));
        vise.until("the graphics are watched", || LOGS.lock().unwrap().iter().any(|l| l.contains("watching the game's phone texture")));

        let mut dev: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut dev).unwrap();
        let dev = dev.unwrap();
        let heap: ID3D12DescriptorHeap = dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 4, ..Default::default() }).unwrap();
        let phone = open_phone(&dev, &heap);
        vise.run(5);
        LAUNCHED.store(77, SeqCst);
        vise.until("the app is on the 3D phone", live);
        assert!(TEXTS.lock().unwrap().is_empty(), "nothing on the overlay meanwhile");
        assert_eq!((last("glass")["keys"].clone(), last("glass")["back"].clone()), (true.into(), 0.into()), "keyboard filtered");

        // as if linked and playing; the real .asi also answers with this PC's own state
        let state = r#"{"logged_in":true,"app":true,"spotify":true,"playing":true,"title":"Été « à Lyon »","artist":"X","cover":"","progress_ms":1000,"duration_ms":200000,"routed":true,"radio_mod":true,"volume":80}"#;
        say("state", state);
        vise.run(4);
        assert!(sent("screen", |v| v["draw"].to_string().contains("Été « à Lyon »")), "the title reaches the picture");
        for _ in 0..RIGHTS_TO_LIBRARY { vise.key("RIGHT") }
        say("state", state);
        vise.run(1);
        vise.key("ENTER");
        assert_eq!(last("screen")["keys"], 1, "Back kept from the game in the library");
        say("list", r#"{"kind":"playlists","items":[]}"#);
        vise.run(2);
        vise.key("ENTER");
        for k in ["D", "A", "F", "T"] { vise.key(k) }
        assert_eq!(last("screen")["keys"], 3, "typing keys kept from the game in the search");
        assert!(sent("screen", |v| v["draw"].to_string().contains(" daft")), "typed");
        // the phone closed, then opened again on a new screen
        PHONE_OPEN.store(false, SeqCst);
        vise.until("the phone closed closes the app", || last("screen")["off"] == true && !live());
        drop(phone);
        let _phone = open_phone(&dev, &heap);
        vise.run(3);
        LAUNCHED.store(77, SeqCst);
        vise.until("opened again, on the phone's new screen", live);
        PHONE_OPEN.store(false, SeqCst);
        vise.until("closed with the phone", || !live());
        vise.run(15);
        vise.key("F8");
        vise.run(4);
        assert!(!live() && TEXTS.lock().unwrap().is_empty(), "no hotkey: F8 opens nothing");

        for sym in inits.iter().rev() {
            let stop: unsafe extern "C" fn(*const usize) = std::mem::transmute(sym("vise_plugin_shutdown"));
            stop(host.as_ptr());
        }
        let logs = LOGS.lock().unwrap().clone();
        println!("--- log\n{}", logs.join("\n"));
        assert!(!logs.iter().any(|l| l.contains("failed") || l.contains("budget") || l.contains("error")), "VISE reported a problem");
        let pictures = SEEN.lock().unwrap().iter().filter(|e| e.0.ends_with(":screen") && e.1.contains("\"draw\"")).count();
        println!("{pictures} pictures sent, device {:p}", dev.as_raw());
    }
    let _ = std::fs::remove_dir_all(&stage); // the loaded files stay until the process ends
}
