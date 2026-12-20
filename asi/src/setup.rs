//! Step 2: the v1 recipe in-process. Clone an idle wheel station (VCRR by default) into our own page as the "Spotify"
//! station, and repurpose one hidden UI row for our own hash and donor icon. The row keeps the hidden donor's real
//! station label; its text object is retargeted to "Spotify" (The Vault's label is not used). What the clone's music
//! streams do is silence.rs's and inject.rs's business.
use crate::game::*;
use crate::{log, verbose};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Memory::{VirtualAlloc, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_PRIVATE, MEM_RESERVE,
    PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

pub const RC_HASH: u32 = 0xF60CF1EA;   // joaat("vip_radio_custom")
pub const TEMPLATE: u32 = 0xa7e557a1;  // VCRR
pub const NAME_DONOR: u32 = 0xFD094486; // hidden station's UI table row we reuse (text/icon keys are its own donor's)
pub const VAULT_KEY: u32 = 0x6c6e7c4a;  // text key of "The Vault": its object is only the vtable model; its text is never changed
pub const ST_SIZE: usize = 0x670; pub const AS_OFF: usize = 0x700; pub const AS_MAX: usize = 0x400; pub const ST_SLOT: usize = 0x61c;
pub const O_TAB: usize = 0x8; pub const O_TAB_CNT: usize = 0x10;
pub const NAME_MAX: usize = 0x100; pub const NAME_OFF: usize = 0xe00; // state/tools label buffer inside the clone page
pub const LABEL_OFF: usize = 0xf00; // the real donor station-label text buffer (separate from the state/tools one)
/// The hidden donor row's own station-name label (Thrillbilly Mud Club Radio). It is a real text label the game
/// already knows, unlike the private key the first attempt put on the row. The UI row keeps this label; we retarget
/// the label's text object to "Spotify" through the dictionary lookup hook (and/or a direct scan). The Vault's label
/// is not involved.
pub static DONOR_LABEL: AtomicU32 = AtomicU32::new(0xFD094486);
pub static LABEL_OBJ: AtomicUsize = AtomicUsize::new(0);

pub const KNOWN_ENTRY: usize = 0x1a404dc7f0; // key table entry seen on every launch so far; verified before use
pub static CLONE: AtomicUsize = AtomicUsize::new(0);
pub static TEXT_OBJ: AtomicUsize = AtomicUsize::new(0);
/// The 64-bit icon key of the UI row's donor (the hidden station whose row we reuse). The game streams that icon;
/// icon.rs swaps its texture for ours, so no real station's icon is changed.
pub static UI_ICON_KEY: AtomicU64 = AtomicU64::new(0);

#[inline] unsafe fn wq(a: usize, v: usize) { core::ptr::write_unaligned(a as *mut usize, v) }
#[inline] unsafe fn wd(a: usize, v: u32) { core::ptr::write_unaligned(a as *mut u32, v) }

fn find_in_list(r: usize, hash: u32) -> Option<(usize, usize)> {
    let n = station_count(r) as usize;
    (0..n).map(|i| (i, station_at(r, i))).find(|&(_, s)| s != 0 && station_hash(s) == hash)
}

// ---- read-only readiness checks (loaded by larp at process start from Larp\mods\: wait until these hold) ----

/// The station list is filled and holds our clone, or the template in the layout add_station expects.
pub unsafe fn template_ready(r: usize) -> bool {
    let count = station_count(r) as usize; let wheel = wheel_count(r) as usize;
    if !(100..255).contains(&count) || !(20..=24).contains(&wheel) { return false; }
    if find_in_list(r, RC_HASH).is_some() { return true; }
    match find_in_list(r, TEMPLATE) {
        Some((_, tpl)) => rq(tpl) == tpl && rq(tpl + 0x18) == tpl + 0x20 && rq(tpl + 0x190) == tpl + 0x198
            && rq(tpl + 0x268) == tpl + 0x270 && rq(tpl + ST_ASSET) != 0,
        None => false,
    }
}

/// The wheel's UI table is there with the row patch_ui repurposes (or already ours).
pub unsafe fn ui_ready(r: usize) -> bool {
    let tab = rq(r + O_TAB); let n = (rd(r + O_TAB_CNT) & 0xffff) as usize;
    tab != 0 && (0..n).any(|i| { let h = rd(tab + i * 0x18); h == RC_HASH || h == NAME_DONOR })
}

/// The Vault's text entry is at the known address (no scan).
pub unsafe fn text_known() -> bool { text_at_known(VAULT_KEY).is_some() }

/// Clone the template into a fresh page and insert it at the end of the wheel. Returns the clone address.
pub unsafe fn add_station(r: usize) -> Result<usize, String> {
    if let Some((i, s)) = find_in_list(r, RC_HASH) { CLONE.store(s, Ordering::SeqCst); verbose(&format!("custom station already in the list at {i} ({s:#x})")); return Ok(s); }
    let (ti, tpl) = find_in_list(r, TEMPLATE).ok_or("template station (VCRR) not in the list")?;
    let ok = rq(tpl) == tpl && rq(tpl + 0x18) == tpl + 0x20 && rq(tpl + 0x190) == tpl + 0x198 && rq(tpl + 0x268) == tpl + 0x270;
    if !ok { return Err("template self pointers do not match the known layout".into()); }
    let count = station_count(r) as usize; let wheel = wheel_count(r) as usize;
    if !(100..255).contains(&count) || !(20..=24).contains(&wheel) { return Err(format!("unexpected count {count} / wheel {wheel}")); }
    let asset = rq(tpl + ST_ASSET);
    let page = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
    if page == 0 { return Err("VirtualAlloc failed".into()); }
    let st = std::slice::from_raw_parts_mut(page as *mut u8, ST_SIZE);
    st.copy_from_slice(std::slice::from_raw_parts(tpl as *const u8, ST_SIZE));
    let a = std::slice::from_raw_parts_mut((page + AS_OFF) as *mut u8, AS_MAX);
    a.copy_from_slice(std::slice::from_raw_parts(asset as *const u8, AS_MAX));
    let mut alen = AS_MAX;
    for k in 12..AS_MAX - 5 { if a[k] == 0x10 && a[k + 2] == 0xa0 && a[k + 3] == 0xaa && a[k + 4] == 0xaa { alen = k; break; } }
    for x in &mut a[alen..] { *x = 0; }
    // self pointers, asset pointer
    for (off, d) in [(0usize, 0usize), (0x18, 0x20), (0x190, 0x198), (0x268, 0x270)] { wq(page + off, page + d); }
    wq(page + ST_ASSET, page + AS_OFF);
    // The clone inherits VCRR's audio id. Leave it unassigned so the game gives our station a distinct id when first
    // selected; otherwise inject.rs's sound-id match replaces VCRR's own wave players too.
    core::ptr::write_unaligned((page + crate::inject::ST_SOUND_ID) as *mut u16, u16::MAX);
    // add3 resets: empty stream list, PS5 T3 resets shifted -8 from +0x330, no physical slot
    wd(page + 0x14, 0); st[0x20..0x120].fill(0);
    wq(page + 0x330, 0xffffffff); wd(page + 0x338, 0); wq(page + 0x340, 0x7f); wq(page + 0x348, 0x7f);
    st[0x350..0x360].fill(0); st[0x368..0x3a0].fill(0); wq(page + 0x3a0, 0xbff0000000000000);
    st[0x3e7..0x60a].fill(0); wd(page + ST_SLOT, 0xffffffff);
    // asset: our hash, no tracks, no refs. The refs (+0x14..+0x2c) and the two stock music sources are intentionally
    // cleared so the clone never plays VCRR's own music/DJ streams. +0x30 is not a ref: it is the station's resource
    // (logo/effect; a32750 loads it), and wiping it here (as the old blanket fill did) left the station without its
    // normal UI/audio resource. VI-Patch and the other custom-radio mods keep it. inject.rs still turns a real stereo
    // submix effect (+0x2c) off if the template has one.
    wd(page + AS_OFF + 8, RC_HASH);
    if alen > 0x48 { wd(page + AS_OFF + 0x3c, 0); a[0x40..alen].fill(0); }
    wd(page + AS_OFF + 0x38, 0); wd(page + AS_OFF + 0x14, 0xffffffff); a[0x18..0x30].fill(0);
    wd(page + AS_OFF + 0x2c, 0xffffffff); // no stereo submix effect (0 is not "none"; matters once the station plays, item 3)
    a[0x34..0x40].fill(0);                // no physical station slot; the resource at +0x30 stays
    verbose(&format!("clone page {page:#x} from template wheel[{ti}] {tpl:#x} (asset {alen:#x} bytes)"));
    CLONE.store(page, Ordering::SeqCst);   // before the insert: the hook must already know it
    // list insert: list[count] = list[wheel]; count+1; list[wheel] = clone; wheel+1; changed
    let l = r + O_LIST;
    wq(l + 8 * count, rq(l + 8 * wheel)); wd(r + O_COUNT, (count + 1) as u32);
    wq(l + 8 * wheel, page); wd(r + O_WHEEL, (wheel + 1) as u32); wd(r + O_CHANGE, 1);
    log(&format!("custom station inserted at wheel slot {wheel}; count {count}->{}", count + 1));
    Ok(page)
}

/// UI table row: NAME_DONOR's row -> our hash, the donor row's **real station-name label**, and the donor row's own
/// icon key. The hidden donor's label text object is retargeted to "Spotify"; The Vault's label and icon are not
/// touched. The private made-up key from the first attempt is gone: the wheel does not resolve a key that is not an
/// existing station label. Idempotent.
pub unsafe fn patch_ui(r: usize) -> Result<(), String> {
    let tab = rq(r + O_TAB); let n = (rd(r + O_TAB_CNT) & 0xffff) as usize;
    let mut ours_row = None; let mut our_icon = 0usize; let mut donor_icon = 0usize; let mut donor_label = 0u32;
    for i in 0..n {
        let e = tab + i * 0x18; let h = rd(e);
        if h == RC_HASH { ours_row = Some(e); our_icon = rq(e + 8); donor_label = rd(e + 4); }
        if h == NAME_DONOR { ours_row = Some(e); donor_icon = rq(e + 8); donor_label = rd(e + 4); }
    }
    let e = ours_row.ok_or("neither our row nor the donor row in the UI table")?;
    let icon = if donor_icon != 0 { donor_icon } else { our_icon };
    if icon == 0 { return Err("the donor UI row has no icon key".into()); }
    if donor_label == 0 {
        donor_label = DONOR_LABEL.load(Ordering::SeqCst);
        if donor_label == 0 { donor_label = 0xFD094486; }
        log(&format!("UI row has no donor label field; using {donor_label:#x}"));
    }
    UI_ICON_KEY.store(icon as u64, Ordering::SeqCst);
    DONOR_LABEL.store(donor_label, Ordering::SeqCst);
    wd(e, RC_HASH);
    // Keep the donor's real text label in +4. No private key: the wheel resolves real labels.
    wd(e + 4, donor_label);
    // Leave the donor's icon key in the row (do not replace it with another station's icon).
    wq(e + 8, icon);
    wd(r + O_CHANGE, 0x00010001);
    verbose(&format!("UI row {:#x}: hash {RC_HASH:#x}, donor station label {donor_label:#x}, icon {icon:#x} (donor row)", e));
    // Rename the real donor label object now if it is already loaded; the dictionary hook catches it on first lookup
    // if it is loaded later.
    match retarget_donor_label() {
        Ok(obj) => verbose(&format!("station label: donor label {donor_label:#x} uses text object {obj:#x}, now \"Spotify\"")),
        Err(e) => log(&format!("station label: donor label {donor_label:#x}: {e}; will retarget on lookup")),
    }
    Ok(())
}

/// Find the text key table entry {u32 key, u32 0, u64 obj} for VAULT_KEY whose obj -> {vtable, char* "The Vault"}.
unsafe fn find_text_obj(key: u32) -> Option<usize> {
        if let Some(obj) = text_at_known(key) { verbose("text object found at the known address"); return Some(obj); }
        verbose("text object: known address did not match, scanning");
    find_text_scan(key)
}

/// The key-table entry at KNOWN_ENTRY (seen there on every launch so far), if it is `key`'s and its object holds The
/// Vault's (or our) text.
unsafe fn text_at_known(key: u32) -> Option<usize> {
    let e = copy::<16>(KNOWN_ENTRY)?;
    if u32::from_le_bytes(e[0..4].try_into().ok()?) != key || u32::from_le_bytes(e[4..8].try_into().ok()?) != 0 { return None; }
    let obj = usize::from_le_bytes(e[8..16].try_into().ok()?);
    vault_text_obj(obj)
}

/// `N` bytes at `a` in this process, copied with ReadProcessMemory: None (not a fault inside the game) when that
/// memory is not there or was freed meanwhile. This runs while the game is still loading and freeing memory: a
/// VirtualQuery check followed by a plain read could still fault in between.
unsafe fn copy<const N: usize>(a: usize) -> Option<[u8; N]> {
    let mut out = [0u8; N];
    let mut got = 0usize;
    let ok = ReadProcessMemory(GetCurrentProcess(), a as *const _, out.as_mut_ptr() as *mut _, N, &mut got);
    (ok != 0 && got == N).then_some(out)
}

/// `obj` if it is a text object {vtable, char*} whose string is The Vault's (or, renamed already, ours).
unsafe fn vault_text_obj(obj: usize) -> Option<usize> {
    if obj <= 0x10000 { return None; }
    let sp = usize::from_le_bytes(copy::<8>(obj + 8)?);
    if sp <= 0x10000 { return None; }
    let s = copy::<10>(sp)?;
    (s == *b"The Vault\0" || s.starts_with(b"Spotify")).then_some(obj)
}

/// The Vault's text entry is somewhere in memory (a scan: see find_text_scan). For hosts that do not keep it at
/// KNOWN_ENTRY (vodka): lib.rs wait_ready asks this, a few seconds apart, instead of waiting for the address.
pub unsafe fn text_scan_finds() -> bool { find_text_scan(VAULT_KEY).is_some() }

/// Every private region, for the entry {key, 0, obj} whose obj holds The Vault's (or our) text. The regions are copied
/// out in chunks with ReadProcessMemory, which fails on memory the game frees while we read (this runs while the game
/// is still loading) instead of faulting inside the game process.
unsafe fn find_text_scan(key: u32) -> Option<usize> {
    const CHUNK: usize = 1 << 20;
    let proc = GetCurrentProcess();
    let mut buf = vec![0u8; CHUNK + 16];
    let mut a = 0usize; let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
    while a < 0x7fff_ffff_0000 {
        if VirtualQuery(a as *const _, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) == 0 { break; }
        let base = mbi.BaseAddress as usize; let size = mbi.RegionSize;
        if mbi.State == MEM_COMMIT && mbi.Type == MEM_PRIVATE && (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0 && size <= (512 << 20) {
            let mut off = 0usize;
            while off < size {
                // 16 bytes more than the step, so an entry across a chunk edge is whole in one of them
                let want = (size - off).min(CHUNK + 16);
                let mut got = 0usize;
                ReadProcessMemory(proc, (base + off) as *const _, buf.as_mut_ptr() as *mut _, want, &mut got); // partial copies count
                let mut i = 0usize;
                while i + 16 <= got {
                    let p = buf.as_ptr().add(i);
                    if core::ptr::read_unaligned(p as *const u32) == key && core::ptr::read_unaligned(p.add(4) as *const u32) == 0 {
                        let obj = core::ptr::read_unaligned(p.add(8) as *const usize);
                        if let Some(obj) = vault_text_obj(obj) { return Some(obj); }
                    }
                    i += 8; // entries are 8-aligned
                }
                off += CHUNK;
            }
        }
        a = base + size;
    }
    None
}

/// The text kind of a real label text object: Some(true) for UTF-16LE, Some(false) for UTF-8, None if `obj` is not a
/// readable text object with a non-empty printable string.
unsafe fn label_text_kind(obj: usize) -> Option<bool> {
    if obj <= 0x10000 { return None; }
    let vt = usize::from_le_bytes(copy::<8>(obj)?);
    if vt <= 0x10000 || !crate::probe::readable(vt, 8) { return None; }
    let sp = usize::from_le_bytes(copy::<8>(obj + 8)?);
    if sp <= 0x10000 { return None; }
    let b = copy::<64>(sp)?;
    let utf16 = b[0] != 0 && b[1] == 0 && b[2] != 0 && b[3] == 0;
    if utf16 {
        let mut i = 0usize;
        while i + 1 < b.len() {
            let u = u16::from_le_bytes([b[i], b[i + 1]]);
            if u == 0 { break; }
            if u < 0x20 && u != 9 { return None; }
            i += 2;
        }
        return (i != 0).then_some(true);
    }
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    if n == 0 || !b[..n].iter().all(|&c| c >= 0x20 || c >= 0x80) { return None; }
    Some(false)
}

unsafe fn write_label_text(buf: usize, text: &str, utf16: bool) {
    std::ptr::write_bytes(buf as *mut u8, 0, NAME_MAX);
    let mut p = buf;
    if utf16 {
        for u in text.encode_utf16() {
            std::ptr::write_unaligned(p as *mut u16, u);
            p += 2;
        }
        std::ptr::write_unaligned(p as *mut u16, 0);
    } else {
        let n = text.len().min(NAME_MAX - 1);
        std::ptr::copy_nonoverlapping(text.as_ptr(), p as *mut u8, n);
        std::ptr::write_bytes((p + n) as *mut u8, 0, 1);
    }
}

/// Scan private memory for the real text key-table entry `{key, 0, obj}` and return a readable text object. This is
/// how the donor station label is found while it is already loaded; if it is loaded later, the dictionary hook in
/// songs.rs catches it.
unsafe fn find_label_obj(key: u32) -> Option<usize> {
    const CHUNK: usize = 1 << 20;
    let proc = GetCurrentProcess();
    let mut buf = vec![0u8; CHUNK + 16];
    let mut a = 0usize; let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
    while a < 0x7fff_ffff_0000 {
        if VirtualQuery(a as *const _, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) == 0 { break; }
        let base = mbi.BaseAddress as usize; let size = mbi.RegionSize;
        if mbi.State == MEM_COMMIT && mbi.Type == MEM_PRIVATE && (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0 && size <= (512 << 20) {
            let mut off = 0usize;
            while off < size {
                let want = (size - off).min(CHUNK + 16);
                let mut got = 0usize;
                ReadProcessMemory(proc, (base + off) as *const _, buf.as_mut_ptr() as *mut _, want, &mut got);
                let mut i = 0usize;
                while i + 16 <= got {
                    let p = buf.as_ptr().add(i);
                    if core::ptr::read_unaligned(p as *const u32) == key && core::ptr::read_unaligned(p.add(4) as *const u32) == 0 {
                        let obj = core::ptr::read_unaligned(p.add(8) as *const usize);
                        if label_text_kind(obj).is_some() { return Some(obj); }
                    }
                    i += 8;
                }
                off += CHUNK;
            }
        }
        a = base + size;
    }
    None
}

/// Point a real label text object's string at our "Spotify" buffer in the clone page, in the same encoding it already
/// uses. Returns true when the object was changed or already pointed at our buffer. Never touches The Vault's model
/// object: the donor label must be a different object.
pub unsafe fn retarget_label_object(obj: usize, source: &str) -> bool {
    if obj == 0 || obj == TEXT_OBJ.load(Ordering::SeqCst) { return false; }
    let utf16 = match label_text_kind(obj) { Some(k) => k, None => return false };
    let clone = CLONE.load(Ordering::SeqCst);
    if clone == 0 { return false; }
    let buf = clone + LABEL_OFF;
    let old = rq(obj + 8);
    if old != buf {
        write_label_text(buf, "Spotify", utf16);
        wq(obj + 8, buf);
        verbose(&format!("station label: {source} text object {obj:#x} string {old:#x} -> clone label buffer {buf:#x} (\"Spotify\", {})", if utf16 { "UTF-16" } else { "UTF-8" }));
    }
    LABEL_OBJ.store(obj, Ordering::SeqCst);
    true
}

/// Retarget the loaded donor-label text object. The UI row keeps the donor's real label; only its text changes. The
/// donor is the hidden station whose UI row this mod already repurposes, not The Vault.
pub unsafe fn retarget_donor_label() -> Result<usize, String> {
    let key = DONOR_LABEL.load(Ordering::SeqCst);
    if key == 0 || key == VAULT_KEY { return Err("donor label is unset or points at The Vault".into()); }
    let cached = LABEL_OBJ.load(Ordering::SeqCst);
    if cached != 0 && retarget_label_object(cached, "cached label") { return Ok(cached); }
    match find_label_obj(key) {
        Some(obj) if retarget_label_object(obj, "scan") => Ok(obj),
        _ => Err("label text object is not loaded yet".into()),
    }
}

/// Find a real text object to use as the model for our own fake song-title/artist objects. The Vault's string object
/// is not modified: its vtable is copied for the title/artist objects in songs.rs. The station label itself uses the
/// donor label's real text object (see retarget_donor_label), not a fake object.
pub unsafe fn set_name(text: &str) -> Result<usize, String> {
    let clone = CLONE.load(Ordering::SeqCst);
    if clone == 0 { return Err("no clone".into()); }
    let obj = find_text_obj(VAULT_KEY).ok_or("text object for The Vault not found")?;
    let buf = clone + NAME_OFF;
    write_name(buf, text);
    TEXT_OBJ.store(obj, Ordering::SeqCst);
    verbose(&format!("song-text model {obj:#x} (The Vault's own text and icon are untouched; the station label uses the donor's real label object)"));
    Ok(buf)
}
pub unsafe fn write_name(buf: usize, text: &str) {
    let b = text.as_bytes(); let n = b.len().min(NAME_MAX - 1);
    std::ptr::copy_nonoverlapping(b.as_ptr(), buf as *mut u8, n); std::ptr::write_bytes((buf + n) as *mut u8, 0, NAME_MAX - n);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn donor_label_is_not_the_vault() {
        assert_ne!(DONOR_LABEL.load(Ordering::SeqCst), VAULT_KEY, "The Vault's label must not be retargeted");
        assert_eq!(DONOR_LABEL.load(Ordering::SeqCst), 0xFD094486, "the hidden donor's label key");
    }

    /// The real-label scanner finds a text key-table entry whose object is a readable text object (the fallback when
    /// the donor label is already loaded but no dictionary lookup happens again).
    #[test]
    fn label_scan_finds_a_text_object() {
        unsafe {
            let size = 4usize << 20;
            let region = VirtualAlloc(std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(region, 0);
            let (obj, text, vt) = (region + 0x2000, region + 0x3000, region + 0x4000);
            std::ptr::copy_nonoverlapping(b"Thrillbilly\0".as_ptr(), text as *mut u8, 12);
            wq(obj, vt); wq(obj + 8, text);
            wd(region + 0x500, 0x0051_ab_cd); wd(region + 0x504, 0); wq(region + 0x508, obj);
            assert_eq!(find_label_obj(0x0051_ab_cd), Some(obj));
            windows_sys::Win32::System::Memory::VirtualFree(region as *mut _, 0, windows_sys::Win32::System::Memory::MEM_RELEASE);
        }
    }

    #[test]
    fn label_text_buffer_encodes_utf8_and_utf16() {
        unsafe {
            let mut b = [0u8; 0x100];
            write_label_text(b.as_mut_ptr() as usize, "Spotify", false);
            assert_eq!(&b[..8], b"Spotify\0");
            b.fill(0);
            write_label_text(b.as_mut_ptr() as usize, "Spotify", true);
            let mut expect = Vec::new();
            for u in "Spotify".encode_utf16() { expect.extend_from_slice(&u.to_le_bytes()); }
            expect.extend_from_slice(&[0, 0]);
            assert_eq!(&b[..expect.len()], expect.as_slice());
        }
    }

    /// find_text_scan (chunked ReadProcessMemory copies) sees an entry that crosses a chunk edge and one at the start of a
    /// later chunk, and finds nothing for a key that is not there.
    #[test]
    fn text_scan_finds_entries_around_chunk_edges() {
        unsafe {
            let size = 4usize << 20;
            let region = VirtualAlloc(std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(region, 0);
            // a text object {vtable, char*} and its string, as set_name leaves them
            let (obj, text) = (region + 0x2000, region + 0x3000);
            std::ptr::copy_nonoverlapping(b"Spotify\0".as_ptr(), text as *mut u8, 8);
            wq(obj, 0x1234_5678); wq(obj + 8, text);
            // entries {key, 0, obj}: the first spans the 1 MiB edge (last 8 bytes of chunk 0 and first 8 of chunk 1)
            let entry_a = region + (1 << 20) - 8;
            wd(entry_a, 0x00a1_b2c3); wd(entry_a + 4, 0); wq(entry_a + 8, obj);
            let entry_b = region + (2 << 20);
            wd(entry_b, 0x00d4_e5f6); wd(entry_b + 4, 0); wq(entry_b + 8, obj);
            assert_eq!(find_text_scan(0x00a1_b2c3), Some(obj));
            assert_eq!(find_text_scan(0x00d4_e5f6), Some(obj));
            assert_eq!(find_text_scan(0x00ee_ee01), None);
            windows_sys::Win32::System::Memory::VirtualFree(region as *mut _, 0, windows_sys::Win32::System::Memory::MEM_RELEASE);
        }
    }
}
