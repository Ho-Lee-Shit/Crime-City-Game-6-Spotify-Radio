//! The phone's side that VISE does not do, kept in this mod so that VISE stays untouched and can
//! be updated on its own: the picture on the 3D phone (raster + handset) and the keys kept from
//! the game (keys). The same folder is used by both mods (YouTube Music and Spotify).
//!
//! The Luau script and this talk through VISE's event bus:
//!   script -> `<app>:screen`  { hello } | { draw = {strings}, keys = n } | { keep, keys = n, phone = bool } | { off }
//!   here   -> `<app>:glass`   { fonts = { regular = {...}, bold = {...} } } | { live, back, keys, pads }
//! `back`: how many Back presses the game saw since the app opened; `keys` / `pads`: whether they
//! can be kept from the game at all with this launcher.
//! The script says it is there at least twice a second while its app is open; without news for
//! 1.5 s (script reloaded, stopped, game paused) the phone and the keys go back to the game.

pub mod handset;
pub mod keys;
pub mod raster;

use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SILENCE: Duration = Duration::from_millis(1500);
const POLL: Duration = Duration::from_millis(50);

static TX: Mutex<Option<Sender<Value>>> = Mutex::new(None);
static GAME_DRAWS: AtomicBool = AtomicBool::new(false);

/// Once the game calls into this module, it must never be unloaded.
pub(crate) fn pin_module() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExW(flags: u32, at: *const u16, out: *mut *mut std::ffi::c_void) -> i32;
    }
    let mut m = std::ptr::null_mut();
    // FROM_ADDRESS | PIN
    unsafe { GetModuleHandleExW(0x4 | 0x1, pin_module as *const u16, &mut m) };
}

/// VISE's overlay drew a frame: the game's graphics are up, ours can look at them.
pub fn game_draws() {
    GAME_DRAWS.store(true, Release);
}

/// `event`: the name of the answers (`ytm:glass`...). `scripts`: where the pictures are read.
pub fn start(event: &'static str, scripts: PathBuf) {
    let (tx, rx) = channel();
    *TX.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    let _ = std::thread::Builder::new().name("phone screen".into()).spawn(move || {
        // a fault here must never reach the game: the app then uses VISE's overlay
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(rx, event, scripts))).is_err() {
            keys::stop();
            crate::log("phone screen: stopped after an internal error");
        }
    });
}

/// A message from the script (on the game's script thread: hand it over, never wait).
pub fn message(json: &str) {
    if let Ok(v) = serde_json::from_str(json) {
        if let Some(tx) = TX.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send(v);
        }
    }
}

pub fn stop() {
    TX.lock().unwrap_or_else(|e| e.into_inner()).take();
    keys::stop();
}

#[derive(PartialEq, Clone, Copy)]
struct Status {
    live: bool,
    back: u32,
    keys: bool,
    pads: bool,
}

fn tell(event: &str, s: Status) {
    crate::emit(event, &json!({ "live": s.live, "back": s.back, "keys": s.keys, "pads": s.pads }).to_string());
}

fn run(rx: Receiver<Value>, event: &'static str, scripts: PathBuf) {
    let mut art = raster::Raster::new(scripts);
    let mut hand = handset::Handset::default();
    let mut heard = Instant::now();
    let mut told = Status { live: false, back: 0, keys: true, pads: true };
    let mut backs_before = 0; // seen by the game when the app opened
    let mut wants_phone = false; // else the app is on VISE's overlay: only the keys matter
    let mut last_error = String::new();
    let (mut open, mut was_open, mut installed, mut keys_logged, mut live_logged, mut have_picture) =
        (false, false, false, false, false, false);
    loop {
        // the game draws: watch its phone screen from the start, so the first opening is seen
        if !installed && (GAME_DRAWS.load(Acquire) || open) {
            installed = true;
            match handset::install() {
                Ok(()) => crate::log("phone screen: watching the game's phone texture"),
                Err(e) => crate::log(&format!("phone screen: unavailable ({e}); the app uses VISE's overlay")),
            }
        }
        let first = match rx.recv_timeout(if open { POLL } else { Duration::from_millis(500) }) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => {
                hand.hide();
                return;
            }
        };
        // several pictures waiting: only the last one is worth drawing
        let mut picture: Option<Value> = None;
        let mut kept = (told.keys, told.pads);
        for m in first.into_iter().chain(rx.try_iter()) {
            heard = Instant::now();
            if m.get("typed").is_some() {
                // Separate captured characters from the blocked VISE input API, on the existing glass channel.
                crate::emit(event, &json!({ "typed": m["typed"] }).to_string());
            }
            if m["hello"] == json!(true) {
                game_draws(); // scripts run: the game is up, even with VISE's overlay turned off
                let fonts = json!({ "regular": art.widths(false), "bold": art.widths(true) });
                crate::emit(event, &json!({ "fonts": fonts }).to_string());
                tell(event, told);
            }
            if m["off"] == json!(true) {
                open = false;
                picture = None;
            }
            if m["draw"].is_array() || m["keep"] == json!(true) {
                if !open {
                    open = true;
                    backs_before = keys::backs_seen();
                }
                wants_phone = m["phone"] != json!(false);
                let (k, p) = keys::set(m["keys"].as_u64().unwrap_or(0) as u32);
                kept = (k, p);
                if !keys_logged && keys::installed() {
                    keys_logged = true;
                    let w = |ok| if ok { "kept from the game while the app uses them" } else { "cannot be kept from the game with this launcher" };
                    crate::log(&format!("phone screen: keyboard {}; gamepad {}", w(k), w(p)));
                }
            }
            if m["draw"].is_array() {
                picture = Some(m["draw"].clone());
            }
        }
        open &= heard.elapsed() <= SILENCE;
        if !open {
            if was_open {
                was_open = false;
                keys::set(0);
                hand.hide();
                told = Status { live: false, back: 0, ..told };
                tell(event, told);
            }
            continue;
        }
        was_open = true;
        let shown = match &picture {
            Some(p) => {
                let parts: Vec<&str> = p.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                have_picture = true;
                hand.show(Some(art.draw(parts.iter().flat_map(|s| s.split('\n')))))
            }
            None if have_picture && wants_phone => hand.show(None),
            None => {
                hand.hide();
                Ok(false)
            }
        };
        let live = shown.unwrap_or_else(|e| {
            if e != last_error {
                crate::log(&format!("phone screen: {e}"));
                last_error = e;
            }
            false
        });
        if live && !live_logged {
            live_logged = true;
            crate::log("phone screen: the app is on the 3D phone");
        }
        let now = Status { live, back: keys::backs_seen().wrapping_sub(backs_before), keys: kept.0, pads: kept.1 };
        if now != told {
            told = now;
            tell(event, told);
        }
    }
}
