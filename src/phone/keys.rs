//! Keeps keys from the game while the phone app uses them (typing a search must not move the
//! character). The launcher reads the keyboard with GetAsyncKeyState and the pads with
//! XInputGetState: its own imports of both are pointed at a filter. Nothing else in the
//! process is touched: VISE and the app still see every key.
//! (VISE has no such call; this was our change to VISE before, now it lives in the mod.)

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU16, AtomicU32, AtomicU64, Ordering::*};
use std::sync::Mutex;

/// Backspace, Escape, B.
pub const BACK: u32 = 1;
/// Letters, digits, space, Delete, punctuation. Enter stays available as the normal submit/menu key.
pub const TYPING: u32 = 2;
/// Arrows, Enter, D-pad, A, X, Y, LB, RB: when no page of the phone holds the focus.
pub const NAV: u32 = 4;

static MODE: AtomicU32 = AtomicU32::new(0);
static KEYS_ORIGINAL: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static PADS_ORIGINAL: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static HIDDEN_KEYS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static HIDDEN_PADS: [AtomicU16; 4] = [const { AtomicU16::new(0) }; 4];
static INSTALLED: Mutex<Option<(bool, bool)>> = Mutex::new(None);
static STOPPED: AtomicBool = AtomicBool::new(false);
static VICE_BLOCK_KEY: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static VICE_KEY_TO_TEXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static VICE_BLOCK_LOGGED: AtomicBool = AtomicBool::new(false);
static NATIVE_TYPED_LOGGED: AtomicBool = AtomicBool::new(false);
static NATIVE_TEXT_LOGGED: AtomicBool = AtomicBool::new(false);
static VICE_HANDLER_REGISTERED: AtomicBool = AtomicBool::new(false);
#[derive(Default)]
struct TypedCapture { text: String, delete: bool }
/// Written by ViceHook's keyboardHandler callback, drained on the next phone tick.
static TYPED_QUEUE: Mutex<Vec<TypedCapture>> = Mutex::new(Vec::new());
/// Presses of Backspace / Escape / B the GAME saw: each one leaves the phone page it shows. A
/// press can be too short for the script to notice, never for this.
static BACKS: AtomicU32 = AtomicU32::new(0);
static BACK_HELD: AtomicU32 = AtomicU32::new(0); // bits: Backspace, Escape, then B of pads 0-3

fn note_back(bit: u32, down: bool) {
    let was = if down { BACK_HELD.fetch_or(1 << bit, AcqRel) } else { BACK_HELD.fetch_and(!(1 << bit), AcqRel) };
    if down && was & (1 << bit) == 0 {
        BACKS.fetch_add(1, AcqRel);
    }
}

pub fn backs_seen() -> u32 {
    BACKS.load(Acquire)
}

fn key_hidden(vk: i32, mode: u32) -> bool {
    let typing = matches!(vk, 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0x20 | 0x2E | 0xA1 | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2);
    (mode & BACK != 0 && matches!(vk, 0x08 | 0x1B))
        || (mode & TYPING != 0 && typing)
        || (mode & NAV != 0 && matches!(vk, 0x25..=0x28 | 0x0D))
}

fn pad_mask(mode: u32) -> u16 {
    const B: u16 = 0x2000;
    const DPAD_SHOULDERS_AXY: u16 = 0x000F | 0x0300 | 0x1000 | 0x4000 | 0x8000;
    (if mode & BACK != 0 { B } else { 0 }) | (if mode & NAV != 0 { DPAD_SHOULDERS_AXY } else { 0 })
}

/// What the game sees of one key. A key hidden while held stays hidden until it is let go,
/// so the game never sees half of a press.
fn filter_key(vk: i32, real: i16, mode: u32) -> i16 {
    if !(0..256).contains(&vk) {
        return real;
    }
    let (word, bit) = (&HIDDEN_KEYS[vk as usize >> 6], 1u64 << (vk & 63));
    let down = real < 0;
    if key_hidden(vk, mode) {
        if down {
            word.fetch_or(bit, AcqRel);
        } else {
            word.fetch_and(!bit, AcqRel);
        }
        return 0;
    }
    if word.load(Acquire) & bit != 0 {
        if down {
            return 0;
        }
        word.fetch_and(!bit, AcqRel);
    }
    real
}

fn filter_pad(slot: usize, buttons: u16, mode: u32) -> u16 {
    let hidden = &HIDDEN_PADS[slot & 3];
    // hidden now: asked for, or still held since it was
    let now = buttons & (pad_mask(mode) | hidden.load(Acquire));
    hidden.store(now, Release);
    buttons & !now
}

unsafe extern "system" fn game_keys(vk: i32) -> i16 {
    let f = KEYS_ORIGINAL.load(Acquire);
    if f.is_null() {
        return 0;
    }
    let f: unsafe extern "system" fn(i32) -> i16 = std::mem::transmute(f);
    let seen = filter_key(vk, f(vk), MODE.load(Acquire));
    if vk == 0x08 || vk == 0x1B {
        note_back((vk == 0x1B) as u32, seen < 0);
    }
    seen
}

/// Is the player typing (a letter, a digit...) or was, a moment ago?
/// VISE's vise-mnk plugin turns W A S D into the left stick: hiding the keys is not enough.
fn typing_now() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount64() -> u64;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = unsafe { GetTickCount64() };
    // Only real typing keys hide the keyboard-as-gamepad state. Backspace and Escape are Back actions and
    // must reach the native page during search so its normal close/back transition still works.
    let down = (0x08..0xE3).any(|vk| key_hidden(vk, TYPING) && unsafe { GetAsyncKeyState(vk) } < 0);
    if down {
        LAST.store(now, Release);
    }
    down || now.wrapping_sub(LAST.load(Acquire)) < 100
}

unsafe extern "system" fn game_pads(slot: u32, state: *mut u8) -> u32 {
    let f = PADS_ORIGINAL.load(Acquire);
    if f.is_null() {
        return 1167; // ERROR_DEVICE_NOT_CONNECTED
    }
    let f: unsafe extern "system" fn(u32, *mut u8) -> u32 = std::mem::transmute(f);
    let r = f(slot, state);
    if r == 0 && !state.is_null() && slot < 4 {
        // XINPUT_STATE: dwPacketNumber, then wButtons
        let p = state.add(4).cast::<u16>();
        let mode = MODE.load(Acquire);
        let seen = filter_pad(slot as usize, p.read_unaligned(), mode);
        p.write_unaligned(seen);
        if mode & TYPING != 0 && typing_now() {
            std::ptr::write_bytes(state.add(4), 0, 12); // the whole XINPUT_GAMEPAD at rest
        }
        note_back(2 + slot, seen & 0x2000 != 0);
    }
    r
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn VirtualProtect(at: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
}

fn clear_typed_capture() {
    if let Ok(mut q) = TYPED_QUEUE.lock() { q.clear(); }
}

fn typed_key_text(vk: u32) -> String {
    let ktt_ptr = VICE_KEY_TO_TEXT.load(Acquire);
    if !ktt_ptr.is_null() {
        let ktt: unsafe extern "system" fn(u32, *mut c_char, i32) -> i32 = unsafe { std::mem::transmute(ktt_ptr) };
        let mut buf = [0u8; 64];
        let n = unsafe { ktt(vk, buf.as_mut_ptr().cast(), buf.len() as i32) };
        if n > 0 { return String::from_utf8_lossy(&buf[..(n as usize).min(buf.len())]).into_owned(); }
    }
    // Layout-aware conversion returned nothing: ordinary ASCII keys still type in every keyboard layout.
    match vk {
        0x41..=0x5A => ((vk as u8 - b'A' + b'a') as char).to_string(),
        0x30..=0x39 => (vk as u8 as char).to_string(),
        0x60..=0x69 => ((b'0' + (vk as u8 - 0x60)) as char).to_string(),
        0x20 => " ".to_string(),
        _ => String::new(),
    }
}

/// ViceHook calls registered handlers for physical key transitions even while blockGameKey keeps those
/// keys from the game/LMB and VISE's normal GetAsyncKeyState-backed input API. Only fresh typing-key downs
/// are captured; Enter, Backspace, Escape, arrows and gamepad buttons continue through their normal paths.
unsafe extern "system" fn vice_typed_key(
    vk: u32, _repeats: u16, _scan: u8, _extended: i32, _alt: i32, was_down: i32, is_up: i32,
) {
    if STOPPED.load(Acquire) || MODE.load(Acquire) & TYPING == 0 || was_down != 0 || is_up != 0 { return; }
    let capture = if vk == 0x2E || vk == 0xA1 { // Delete or Right Shift: one-character phone backspace
        TypedCapture { text: String::new(), delete: true }
    } else if key_hidden(vk as i32, TYPING) {
        let text = typed_key_text(vk);
        if text.is_empty() { return; }
        TypedCapture { text, delete: false }
    } else {
        return;
    };
    if let Ok(mut q) = TYPED_QUEUE.lock() { q.push(capture); }
}

/// ViceHook is the input layer LMB actually reads (`mods/ViceHook.dll`). JasonLashFix uses its
/// `blockGameInput` while its menu is open; the per-key `blockGameKey(vk)` is the selective version: other
/// keys and the mouse still reach the game. Call once per game frame from the phone's script tick.
pub fn block_typing_keys() -> Option<serde_json::Value> {
    if STOPPED.load(Acquire) || MODE.load(Acquire) & TYPING == 0 { return None; }
    let mut f = VICE_BLOCK_KEY.load(Acquire);
    if f.is_null() {
        unsafe {
            let name: Vec<u16> = "ViceHook.dll".encode_utf16().chain(Some(0)).collect();
            let module = GetModuleHandleW(name.as_ptr());
            if !module.is_null() {
                f = GetProcAddress(module, b"blockGameKey\0".as_ptr());
                if !f.is_null() {
                    VICE_BLOCK_KEY.store(f, Release);
                    VICE_KEY_TO_TEXT.store(GetProcAddress(module, b"keyToText\0".as_ptr()), Release);
                    let register_ptr = GetProcAddress(module, b"keyboardHandlerRegister\0".as_ptr());
                    if !register_ptr.is_null() && !VICE_HANDLER_REGISTERED.swap(true, AcqRel) {
                        let register: unsafe extern "system" fn(Option<unsafe extern "system" fn(u32, u16, u8, i32, i32, i32, i32)>) =
                            std::mem::transmute(register_ptr);
                        register(Some(vice_typed_key));
                        crate::log("phone keys: ViceHook keyboardHandler registered for native typing");
                    }
                }
            }
        }
    }
    if !f.is_null() {
        let block: unsafe extern "system" fn(i32) = unsafe { std::mem::transmute(f) };
        for vk in 0..256 { if key_hidden(vk, TYPING) { unsafe { block(vk); } } }
        if !VICE_BLOCK_LOGGED.swap(true, AcqRel) {
            crate::log("phone keys: ViceHook blockGameKey active; native typing capture enabled");
        }
    }
    let captures = TYPED_QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    if captures.is_empty() { return None; }
    let text_bytes: usize = captures.iter().map(|c| c.text.len()).sum();
    let deletes = captures.iter().filter(|c| c.delete).count();
    if !NATIVE_TYPED_LOGGED.swap(true, AcqRel) {
        crate::log(&format!("phone keys: keyboardHandler queued text_bytes={text_bytes} deletes={deletes}"));
    }
    if text_bytes > 0 && !NATIVE_TEXT_LOGGED.swap(true, AcqRel) {
        crate::log(&format!("phone keys: native typed text captured, bytes={text_bytes}"));
    }
    let events: Vec<serde_json::Value> = captures.into_iter()
        .map(|c| serde_json::json!({ "text": c.text, "delete": c.delete })).collect();
    Some(serde_json::Value::Array(events))
}

/// Points every `function` the launcher imports from `dll` at `detour`; its old value goes to
/// `original`. Returns how many were changed. Every offset is checked against the image size.
unsafe fn patch_import(dll: &str, function: &str, detour: *mut c_void, original: &AtomicPtr<c_void>) -> usize {
    let base = GetModuleHandleW(std::ptr::null()).cast::<u8>();
    if base.is_null() || base.cast::<u16>().read_unaligned() != 0x5A4D {
        return 0;
    }
    let u32_at = |o: usize| base.add(o).cast::<u32>().read_unaligned();
    let nt = u32_at(0x3C) as usize;
    if nt > 0x1000 || u32_at(nt) != 0x4550 {
        return 0;
    }
    let size = u32_at(nt + 24 + 56) as usize; // SizeOfImage
    let imports = u32_at(nt + 24 + 112 + 8) as usize; // data directory 1
    if imports == 0 || imports + 20 > size {
        return 0;
    }
    let name_is = |rva: usize, want: &str| {
        rva + want.len() < size
            && CStr::from_ptr(base.add(rva).cast::<c_char>()).to_bytes().eq_ignore_ascii_case(want.as_bytes())
    };
    let mut patched = 0;
    let mut d = imports;
    while d + 20 <= size {
        let (names, name, slots) = (u32_at(d) as usize, u32_at(d + 12) as usize, u32_at(d + 16) as usize);
        if name == 0 || slots == 0 {
            break;
        }
        d += 20;
        if names == 0 || !name_is(name, dll) {
            continue;
        }
        let mut i = 0;
        while names + i + 8 <= size && slots + i + 8 <= size {
            let entry = base.add(names + i).cast::<u64>().read_unaligned();
            if entry == 0 {
                break;
            }
            let slot = base.add(slots + i).cast::<*mut c_void>();
            i += 8;
            if entry >> 63 != 0 || entry as usize + 2 >= size || !name_is(entry as usize + 2, function) {
                continue;
            }
            let current = slot.read();
            if current == detour {
                continue;
            }
            let mut old = 0;
            if VirtualProtect(slot.cast(), 8, 4, &mut old) == 0 { // PAGE_READWRITE
                continue;
            }
            if original.load(Acquire).is_null() {
                original.store(current, Release);
            }
            (*slot.cast::<AtomicPtr<c_void>>()).store(detour, SeqCst);
            let mut ignored = 0;
            VirtualProtect(slot.cast(), 8, old, &mut ignored);
            patched += 1;
        }
    }
    patched
}

/// 0 lets everything through; else BACK / TYPING / NAV together. The filter goes in at the
/// first call that asks to keep a key: until then the launcher's imports are left as they are
/// (other mods hook the same functions; a player who never needs it never gets it). Returns
/// whether the keyboard and the pads are filtered (before the filter is in: that they can be).
pub fn set(mode: u32) -> (bool, bool) {
    if STOPPED.load(Acquire) {
        return (false, false);
    }
    let Ok(mut g) = INSTALLED.lock() else { return (false, false) };
    if g.is_none() && mode == 0 {
        return (true, true);
    }
    let got = *g.get_or_insert_with(|| {
        super::pin_module();
        unsafe {
            (patch_import("user32.dll", "GetAsyncKeyState", game_keys as *mut c_void, &KEYS_ORIGINAL) > 0,
             patch_import("xinput1_4.dll", "XInputGetState", game_pads as *mut c_void, &PADS_ORIGINAL) > 0)
        }
    });
    let old = MODE.swap(mode, AcqRel);
    if (old & TYPING != 0) != (mode & TYPING != 0) { clear_typed_capture(); }
    got
}

/// Whether the filter is in (it never goes out: see `stop`).
pub fn installed() -> bool {
    INSTALLED.lock().map(|g| g.is_some()).unwrap_or(false)
}

/// The game gets its keys back for good (the filter itself stays, letting everything through).
pub fn stop() {
    STOPPED.store(true, Release);
    MODE.store(0, Release);
    clear_typed_capture();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_whole_presses_only() {
        const DOWN: i16 = i16::MIN;
        assert_eq!(filter_key(0x57, DOWN, 0), DOWN, "W goes through");
        assert_eq!(filter_key(0x57, DOWN, TYPING), 0, "W hidden while typing");
        assert_eq!(filter_key(0x57, DOWN, 0), 0, "still held from the search: still hidden");
        assert_eq!(filter_key(0x57, 0, 0), 0, "let go");
        assert_eq!(filter_key(0x57, DOWN, 0), DOWN, "a new press goes through");
        for vk in [b'Q', b'E', b'R', b'T'] {
            assert_eq!(filter_key(vk as i32, DOWN, TYPING), 0, "gameplay typing key hidden during search");
            filter_key(vk as i32, 0, TYPING);
        }
        assert_eq!(filter_key(0x2E, DOWN, TYPING), 0, "Delete erases in the phone, not the game");
        filter_key(0x2E, 0, TYPING);
        assert_eq!(filter_key(0x08, DOWN, TYPING), DOWN, "Backspace stays with the game for native Back");
        assert_eq!(filter_key(0x08, 0, TYPING), 0);
        assert_eq!(filter_key(0x1B, DOWN, TYPING), DOWN, "Escape stays with the game for native Back");
        assert_eq!(filter_key(0x1B, 0, TYPING), 0);
        assert_eq!(filter_key(0x0D, DOWN, TYPING), DOWN, "Enter is never blocked: it submits the search normally");
        assert_eq!(filter_key(0x0D, 0, TYPING), 0);
        assert_eq!(filter_key(0xA1, DOWN, TYPING), 0, "Right Shift is the ergonomic phone backspace during typing");
        filter_key(0xA1, 0, TYPING);
        assert_eq!(filter_key(0xA0, DOWN, TYPING), DOWN, "Left Shift still works normally for capitals");
        filter_key(0xA0, 0, TYPING);
        assert_eq!(filter_key(0x08, DOWN, BACK), 0);
        filter_key(0x08, 0, 0);
        assert_eq!(filter_key(0x26, DOWN, BACK | TYPING), DOWN, "arrows are the game's unless NAV");
        assert_eq!(filter_key(0x26, DOWN, NAV), 0);
        filter_key(0x26, 0, 0);
        assert_eq!(filter_key(9999, DOWN, TYPING), DOWN);
        // pad: B hidden on our sub-pages, the other buttons go through
        assert_eq!(filter_pad(0, 0x2000 | 0x1000 | 0x0040, BACK), 0x1000 | 0x0040);
        assert_eq!(filter_pad(0, 0x2000, 0), 0, "B still held: the game does not see it");
        assert_eq!(filter_pad(0, 0, 0), 0);
        assert_eq!(filter_pad(0, 0x2000, 0), 0x2000);
        assert_eq!(filter_pad(1, 0xFFFF, BACK | NAV), 0x0CF0, "Start, Back and the sticks' clicks stay the game's");
        // a press held over several reads counts once
        let n = backs_seen();
        for down in [true, true, false, false, true] {
            note_back(5, down);
        }
        note_back(5, false);
        assert_eq!(backs_seen(), n + 2);
    }

    #[test]
    fn nothing_is_touched_until_a_key_is_kept() {
        assert_eq!(set(0), (true, true), "mode 0 before anything: the imports stay as they are");
        assert!(!installed());
    }

    /// The test program's own import table, walked and patched for real.
    #[test]
    fn patches_a_real_import() {
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(vk: i32) -> i16;
        }
        unsafe extern "system" fn fake(_: i32) -> i16 {
            1234
        }
        static ORIGINAL: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
        static AGAIN: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
        unsafe {
            assert_eq!(patch_import("user32.dll", "NoSuchFunction", fake as *mut c_void, &ORIGINAL), 0);
            assert_eq!(patch_import("nosuch.dll", "GetAsyncKeyState", fake as *mut c_void, &ORIGINAL), 0);
            GetAsyncKeyState(0x41);
            assert!(patch_import("USER32.dll", "GetAsyncKeyState", fake as *mut c_void, &ORIGINAL) >= 1);
            assert_eq!(GetAsyncKeyState(0x41), 1234, "the call goes to the detour");
            assert!(!ORIGINAL.load(Acquire).is_null());
            patch_import("user32.dll", "GetAsyncKeyState", ORIGINAL.load(Acquire), &AGAIN);
            assert_ne!(GetAsyncKeyState(0x41), 1234, "put back");
        }
    }
}
