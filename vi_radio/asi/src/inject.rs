//! Item 3: Spotify through the game's own audio (car speakers, distance, ducking, the game's radio volume).
//!
//! The PS5 VI-Patch method (ref/VI-Patch/src/radioinject/ri.c), found again on the Xbox build (2026-12-09):
//! - the wave player's GenerateFrame is slot 0 of its vtable (image+0x65f4e20 -> image+0x34eb0). Each mixer tick it
//!   decodes 256 frames per channel into the mixer's channel buffers: `[[image+0xa923120] + 0x28] + slot * 0x400`
//!   (256 f32), slots = u16 at wave player +0x08 (count u16 at +0x78, 0xffff = unused). It returns 0 when it produced
//!   nothing (early exits at 0x351bc).
//! - wave player +0x34 (u16) = the sound id of the station it plays for (station +0x8; our clone has its own, 0x23 on
//!   2026-12-09: no other station shares it).
//! - mixer tick: u32 at `[image+0xa924088] + 0x1548` (187.5/s = 48000 / 256).
//! Our hook runs the game's GenerateFrame, and for wave players of our station overwrites what it wrote with 256 frames
//! of Spotify from a ring (filled by the capture thread, beat.rs). All wave players of the station in one tick get the
//! same block (built once per tick), except the outgoing one while the carrier's next song starts (MUTE_WP), which gets
//! silence. With nothing queued they get silence, never the carrier's song. Each wave player's
//! copy is raised by its song's headroom (+0xec, see WP_HEADROOM), which the game takes off again later.
//!
//! The carrier: our station needs a real music stream for the game to run wave players for it, so the music guard
//! (silence.rs) lets the clone's stream creates through while the hook is in (it plays a song we overwrite).
//!
//! Spotify's own output: muting it or setting its volume to 0 in the Windows mixer also silences the process-loopback
//! capture (the tap is after the per-app volume; measured 2026-12-09, tools/mute_probe). At 0.0001 (-80 dB) the capture
//! still carries the full signal in float (x 10000 gives the original level, no zeros), so while our station plays we
//! set Spotify's session volume to V_LOW and capture x 1/V_LOW. The original volume is saved to a file next to the DLL
//! until restored, so a crash leaves it to the next start to put back.
use crate::game::*;
use crate::log;
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};

pub const VT_WAVE_PLAYER: usize = 0x65f4e20;
pub const FN_GENERATE: usize = 0x34eb0;
pub const G_OUT: usize = 0xa923120;      // [g] + 0x28 = mixer channel buffers
pub const G_AUDIO: usize = 0xa924088;    // [g] + 0x1548 = mixer tick
pub(crate) const OUT_BUFS: usize = 0x28;
pub(crate) const AUDIO_TICK: usize = 0x1548;
pub(crate) const WP_SLOTS: usize = 0x08;
pub(crate) const WP_SOUND_ID: usize = 0x34;
pub(crate) const WP_CHANNELS: usize = 0x78;
pub(crate) const ST_SOUND_ID: usize = 0x08;
const AS_EFFECT: usize = 0x2c;           // station asset: stereo submix effect, 0xffffffff = none (139 of 141 stations)
pub(crate) const FRAMES: usize = 256;
/// Wave player +0xec (f32): the wave's headroom in dB, from its AWC channel header (s16 in 1/100 dB). The game plays a
/// wave at -headroom, after the wave player (measured 2026-12-10: radio songs reach the speakers at -8.22 dB - headroom
/// at 1 kHz, 9 identified songs within +-0.1 dB; the wave player's own output is the file's decode at 0.0 dB). Its music
/// is mastered so that file loudness - headroom = -14 LUFS (median of 1052 songs, 637 within +-0.25 dB). Our audio
/// inherits the carrier song's headroom, so each block we write is raised by it: Spotify, normalized to -14 LUFS, then
/// plays as loud as the game's own songs, whatever song carries it.
pub(crate) const WP_HEADROOM: usize = 0xec;
const HEADROOM_MAX: f32 = 24.0;          // dB; anything else read there = not a headroom, leave the block as it is

const SR: f64 = 48000.0;
const NFR: usize = 1 << 16;              // ring frames (1.37 s), stereo f32
const PREROLL: u32 = 2880;               // start (again) once 60 ms are queued
const HIGH: u32 = 14400;                 // more than 300 ms queued: drop back to PREROLL (only after a stall)
pub const V_LOW: f32 = 0.0001;           // Spotify's session volume while it plays through the game (-80 dB)
const HOLD: Duration = Duration::from_millis(700); // after lowering a playing Spotify: Windows ramps it, don't feed meanwhile
const HOLD_PAUSED: Duration = Duration::from_millis(150); // lowered while paused: nothing to ramp
/// A compensated packet louder than this (+18 dB) = Spotify's volume is not where we think (its lowest mixer step, 1%, is
/// already +40 dB). It was 2.0: with the 7.1 capture (beat.rs CH) hot songs come at their real level and tripped it again
/// and again, the music cutting out (upstream issue #32, fixed the same way in v0.3.4-rc.1).
const PEAK_MAX: f32 = 8.0;
const OUT_LATENCY: f64 = 0.03;           // the game's mix -> speakers (guess), for the dance clock

/// The hook is in (vtable slot points at us).
static INSTALLED: AtomicBool = AtomicBool::new(false);
static IMAGE: AtomicUsize = AtomicUsize::new(0);
static SLOT: AtomicUsize = AtomicUsize::new(0);
/// Our station (the clone); its wave players get our audio (0 = none). Its sound id (+0x8) is read live: the game
/// gives the station one the first time it plays (0xffff until then, the value unused wave players carry too, so a
/// copy taken at start-up matched thousands of other wave players and never ours; 2026-12-10).
static CLONE: AtomicUsize = AtomicUsize::new(0);
/// The capture thread writes into the ring (our station is on, Spotify is lowered).
static FEED: AtomicBool = AtomicBool::new(false);
/// Capture gain: 1/V_LOW while Spotify is lowered, else 1 (f32 bits). beat.rs multiplies every sample by it.
static COMP: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// No feeding before this QPC time (f64 bits): the volume ramp after lowering.
static HOLD_UNTIL: AtomicU64 = AtomicU64::new(0);
/// Output gain (f32 bits), vi_inject_gain.
static GAIN: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// Bass boost in dB (f32 bits): separate for the player's car speakers and for headphones / earbuds.
static BASS_CAR_DB: AtomicU32 = AtomicU32::new(0);
static BASS_EARBUDS_DB: AtomicU32 = AtomicU32::new(0);
/// Party mode: experimental +50 dB input drive in the existing outside-car gain stage, with its own true-peak limiter.
static PARTY_MODE: AtomicBool = AtomicBool::new(false);
/// A local file's loudness gain as applied now (dB, f32 bits), ramping to loud::target_db().
static NORM_DB: AtomicU32 = AtomicU32::new(0);
/// Headroom of the carrier song last written over (f32 bits, NaN = none yet), for the log.
static CARRIER_DB: AtomicU32 = AtomicU32::new(0x7fc0_0000);
static INFLIGHT: AtomicU32 = AtomicU32::new(0);
/// Issue #11's diagnostics (diag.rs): 1 = Spotify was just lowered, 2 = its volume was just put back. Link thread only.
static VOL_EVENT: AtomicU8 = AtomicU8::new(0);
/// +1 at each of those changes, for beat.rs's level either side of it (a re-lowering keeps the same capture gain).
static VOL_GEN: AtomicU32 = AtomicU32::new(0);

/// Interleaved stereo f32 bits. Relaxed atomics (plain moves on x86): if the capture ever laps a stalled reader,
/// that block is torn audio, never a data race.
static RING: [AtomicU32; NFR * 2] = [const { AtomicU32::new(0) }; NFR * 2];
static W: AtomicU32 = AtomicU32::new(0);     // frames written (capture thread)
static R: AtomicU32 = AtomicU32::new(0);     // frames played (mixer)
static PRIMED: AtomicBool = AtomicBool::new(false);
static QUEUED: AtomicU32 = AtomicU32::new(0); // frames queued at the last block
static QAVG: AtomicU32 = AtomicU32::new(0);   // its average (f32 bits; ~1 s), for the dance delay

struct Blocks(UnsafeCell<[[f32; FRAMES * 3]; 2]>); // per tick parity: L, R, mono
unsafe impl Sync for Blocks {}
static BLK: Blocks = Blocks(UnsafeCell::new([[0.0; FRAMES * 3]; 2]));
static SILENT: [f32; FRAMES * 3] = [0.0; FRAMES * 3];
static CLOCK: AtomicU32 = AtomicU32::new(u32::MAX); // tick being built / built
static READY: AtomicU32 = AtomicU32::new(u32::MAX); // tick whose block is complete

pub static CALLS: AtomicU64 = AtomicU64::new(0);
pub static HITS: AtomicU64 = AtomicU64::new(0);
pub static BLOCKS: AtomicU64 = AtomicU64::new(0);
pub static UNDERRUNS: AtomicU64 = AtomicU64::new(0);
pub static SKIPS: AtomicU64 = AtomicU64::new(0);
pub static SPINS_LOST: AtomicU64 = AtomicU64::new(0);
pub static GATED: AtomicU64 = AtomicU64::new(0);

/// Diagnostics for "louder for half a second, mid-song" (2026-12-12): more than one wave player of our station in one
/// mixer tick. Each gets the same block, so the copies add up (in step: +6 dB for two at one level); vi_radio.log had
/// 0.05-0.43 s of such ticks every minute or two. Logged per episode (a run of such ticks, see take_overlap): its length,
/// the players' song headroom (different = the carrier's song changing, the same = another radio of the station) and
/// the game's own peak in each before our block went in. Counted per tick by the tick's builder (close_tick).
/// The cause (VODKA session 2026-12-13, 10 of 11 episodes, the user heard one as it was logged): the carrier's next song
/// starts 0.09-0.18 s before the last one stops, and both got our audio. Since then the outgoing one gets silence (MUTE).
pub static OVERLAP_TICKS: AtomicU64 = AtomicU64::new(0);
/// The outgoing wave player of a carrier song change: it gets silence instead of our block until it stops. Set by the
/// tick's builder (close_tick) from the tick before: exactly two wave players of ours with different songs (headroom),
/// one of them the one that played alone before. Two of the same song (another radio of the station) both keep ours.
static MUTE_WP: AtomicUsize = AtomicUsize::new(0);
/// The wave player of the last tick that had exactly one of ours (0 after a tick with none of ours in between).
static SOLO_WP: AtomicUsize = AtomicUsize::new(0);
/// Blocks of silence given to an outgoing wave player (MUTE_WP), for the stats line.
pub static MUTED: AtomicU64 = AtomicU64::new(0);
static TICK_N: AtomicU32 = AtomicU32::new(0);   // our wave players in the tick being counted
static TICK_AT: AtomicU32 = AtomicU32::new(0);  // that tick
static TICK_WP: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2]; // its first two: wave player,
static TICK_H: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];      // headroom (f32 bits),
static TICK_PK: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];     // the game's own peak (f32 bits)
struct Episode { len: u32, max_n: u32, muted: u32, wp: [usize; 2], h: [u32; 2], pk: [f32; 2] }
struct EpCell(UnsafeCell<Episode>); // the builders' only (one per tick, ordered by CLOCK)
unsafe impl Sync for EpCell {}
static EPISODE: EpCell = EpCell(UnsafeCell::new(Episode { len: 0, max_n: 0, muted: 0, wp: [0; 2], h: [0; 2], pk: [0.0; 2] }));
static EP_LOCK: AtomicBool = AtomicBool::new(false); // close_tick: EPISODE and TICK_AT/TICK_N's reset
/// Ticks seen out of order: a builder that found EP_LOCK taken, or a wave player registering after a newer tick's builder
/// closed its tick (including a tick change during registration). Not expected: if it isn't 0, the counts can be off.
pub static OUT_OF_ORDER: AtomicU64 = AtomicU64::new(0);
/// The last finished episode, for the link thread: a seqlock (DONE_SEQ odd while finish() writes, +2 per episode).
static DONE_SEQ: AtomicU32 = AtomicU32::new(0);
static DONE_LEN: AtomicU32 = AtomicU32::new(0);
static DONE_N: AtomicU32 = AtomicU32::new(0);
static DONE_H: AtomicU64 = AtomicU64::new(0);   // h0 << 32 | h1
static DONE_PK: AtomicU64 = AtomicU64::new(0);  // pk0 << 32 | pk1
static DONE_HOW: AtomicU32 = AtomicU32::new(0); // after it: 0 none of ours, 1/2 the first/second played on, 3 another, 4 the same twice
static DONE_MUTED: AtomicU32 = AtomicU32::new(0); // its ticks with the outgoing one silenced (MUTE_WP)
static TAKEN: AtomicU32 = AtomicU32::new(0);    // link thread: the last DONE_SEQ logged

#[inline] fn f(bits: &AtomicU32) -> f32 { f32::from_bits(bits.load(Ordering::Relaxed)) }

/// The tick's builder, before its block: count the tick before (TICK_*) into the episode, and finish the episode when
/// that tick had one wave player of ours or less, or nothing of ours ran since. EP_LOCK: a builder still in here when
/// the next tick's starts (not expected: the mixer finishes a tick first) makes that one skip, its count goes on.
unsafe fn close_tick(tick: u32) {
    if EP_LOCK.swap(true, Ordering::Acquire) { OUT_OF_ORDER.fetch_add(1, Ordering::Relaxed); return; }
    close_locked(tick);
    EP_LOCK.store(false, Ordering::Release);
}
unsafe fn close_locked(tick: u32) {
    let at = TICK_AT.swap(tick, Ordering::Relaxed);
    let n = TICK_N.swap(0, Ordering::Relaxed);
    let gap = tick.wrapping_sub(at) > 1;
    let ep = &mut *EPISODE.0.get();
    let wp = [TICK_WP[0].load(Ordering::Relaxed), TICK_WP[1].load(Ordering::Relaxed)];
    let h = [TICK_H[0].load(Ordering::Relaxed), TICK_H[1].load(Ordering::Relaxed)];
    // the closed tick's outgoing wave player, if any; then the one for this tick (from the closed tick: it is the one
    // just before this one unless nothing of ours ran in between)
    let was = MUTE_WP.load(Ordering::Relaxed);
    MUTE_WP.store(outgoing(n, wp, h, SOLO_WP.load(Ordering::Relaxed), gap), Ordering::Relaxed);
    if gap { SOLO_WP.store(0, Ordering::Relaxed); } else if n == 1 { SOLO_WP.store(wp[0], Ordering::Relaxed); }
    if n >= 2 {
        OVERLAP_TICKS.fetch_add(1, Ordering::Relaxed);
        let pk = [f(&TICK_PK[0]), f(&TICK_PK[1])];
        if ep.len == 0 {
            *ep = Episode { len: 0, max_n: n, muted: 0, wp, h, pk };
        } else {
            ep.max_n = ep.max_n.max(n);
            for i in 0..2 { for j in 0..2 { if wp[i] == ep.wp[j] { ep.pk[j] = ep.pk[j].max(pk[i]); } } }
        }
        if was != 0 && (wp[0] == was || wp[1] == was) { ep.muted += 1; }
        ep.len += 1;
        if gap { finish(ep, 0); }
    } else if ep.len > 0 {
        // the tick after the episode (what came later, a gap, does not change who played on in it)
        let how = if n == 0 { 0 } else if wp[0] == ep.wp[0] { 1 } else if wp[0] == ep.wp[1] { 2 } else { 3 };
        finish(ep, how);
    }
}
/// Publish the episode: DONE_SEQ is odd while the fields are being written (a seqlock; take_overlap reads again).
fn finish(ep: &mut Episode, how: u32) {
    DONE_SEQ.fetch_add(1, Ordering::Relaxed);
    std::sync::atomic::fence(Ordering::Release);
    DONE_LEN.store(ep.len, Ordering::Relaxed);
    DONE_N.store(ep.max_n, Ordering::Relaxed);
    DONE_H.store((ep.h[0] as u64) << 32 | ep.h[1] as u64, Ordering::Relaxed);
    DONE_PK.store((ep.pk[0].to_bits() as u64) << 32 | ep.pk[1].to_bits() as u64, Ordering::Relaxed);
    DONE_HOW.store(if ep.wp[0] == ep.wp[1] { 4 } else { how }, Ordering::Relaxed);
    DONE_MUTED.store(ep.muted, Ordering::Relaxed);
    DONE_SEQ.fetch_add(1, Ordering::Release);
    ep.len = 0;
}

/// The wave player that gets silence in the next tick, from the tick before it (`gap`: nothing of ours ran in between):
/// with exactly two of ours (`wp`, their headroom `hb` as f32 bits), of different songs, the one that had been playing
/// alone (`solo`) is the carrier's outgoing song. Anything else (the same song twice = another radio of the station, a
/// headroom that is not one, more than two, or neither of them the one from before) keeps our audio in all of them.
fn outgoing(n: u32, wp: [usize; 2], hb: [u32; 2], solo: usize, gap: bool) -> usize {
    let real = |b: u32| { let h = f32::from_bits(b); h.is_finite() && h.abs() <= HEADROOM_MAX };
    if gap || n != 2 || solo == 0 || wp[0] == wp[1] || hb[0] == hb[1] || !real(hb[0]) || !real(hb[1]) { return 0; }
    if wp[0] == solo { wp[0] } else if wp[1] == solo { wp[1] } else { 0 }
}

/// Link thread: the overlap episode finished since the last call, as a log line.
pub fn take_overlap() -> Option<String> {
    let last = TAKEN.load(Ordering::Relaxed);
    let (mut seq, mut len, mut n, mut h, mut pk, mut how, mut muted) = (0, 0, 0, 0, 0, 0, 0);
    let mut read = false;
    for _ in 0..100 {
        seq = DONE_SEQ.load(Ordering::Acquire);
        if seq == last { return None; }
        if seq & 1 != 0 { std::hint::spin_loop(); continue; }
        len = DONE_LEN.load(Ordering::Relaxed);
        n = DONE_N.load(Ordering::Relaxed);
        h = DONE_H.load(Ordering::Relaxed);
        pk = DONE_PK.load(Ordering::Relaxed);
        how = DONE_HOW.load(Ordering::Relaxed);
        muted = DONE_MUTED.load(Ordering::Relaxed);
        std::sync::atomic::fence(Ordering::Acquire);
        if DONE_SEQ.load(Ordering::Relaxed) == seq { read = true; break; }
    }
    if !read { return None; } // being written all along: the next call
    TAKEN.store(seq, Ordering::Relaxed);
    let db = |b: u64| f32::from_bits(b as u32);
    let (h0, h1, p0, p1) = (db(h >> 32), db(h), db(pk >> 32), db(pk));
    let what = if h0.to_bits() == h1.to_bits() { "the same song" } else { "different songs" };
    let after = match how {
        1 => "the first played on", 2 => "the second played on", 3 => "another one played on",
        4 => "one wave player twice in a tick", _ => "none of ours after it",
    };
    let more = (seq.wrapping_sub(last) / 2).saturating_sub(1); // two steps per episode
    Some(format!("{n} wave players of the station for {len} ticks ({:.2} s): {what}, headroom {h0:+.2} / {h1:+.2} dB, the game's own peak {p0:.3} / {p1:.3}; {after}{}{}",
        len as f64 * FRAMES as f64 / SR,
        if muted > 0 { format!("; the outgoing one got silence in {muted} of them") } else { String::new() },
        if more > 0 { format!(" ({more} more not shown)") } else { String::new() }))
}

pub fn installed() -> bool { INSTALLED.load(Ordering::SeqCst) }
pub fn feeding() -> bool { FEED.load(Ordering::Relaxed) }
/// Spotify was just lowered (Some(true)) or put back (Some(false)) since the last call; for diag.rs.
pub fn take_volume_event() -> Option<bool> {
    match VOL_EVENT.swap(0, Ordering::Relaxed) { 1 => Some(true), 2 => Some(false), _ => None }
}
/// Counts Spotify's volume changes (lowered, put back); for beat.rs.
pub fn volume_gen() -> u32 { VOL_GEN.load(Ordering::Relaxed) }

/// Multiply captured samples by this (1/V_LOW while Spotify is lowered).
/// Times what the capture's own audio session takes off (the game's volume in Windows' mixer, beat::session_gain).
pub fn capture_gain() -> f32 { f(&COMP) * crate::beat::session_gain() }

/// Our station's sound id as the game has it now (0xffff = none yet; 0x10000 = hook not in).
pub fn sound_id() -> u32 {
    let clone = CLONE.load(Ordering::Relaxed);
    if clone == 0 { 0x10000 } else { unsafe { core::ptr::read_unaligned((clone + ST_SOUND_ID) as *const u16) as u32 } }
}

/// Headroom (dB) of the carrier song our audio last went out on; NaN before the first block.
pub fn carrier_db() -> f32 { f(&CARRIER_DB) }

/// Extra delay of what the player hears vs the capture clock while our audio goes through the game (s).
pub fn delay_s() -> f64 {
    if !FEED.load(Ordering::Relaxed) || !PRIMED.load(Ordering::Relaxed) { return 0.0; }
    f(&QAVG) as f64 / SR + OUT_LATENCY
}

/// Capture thread: one packet, interleaved stereo f32 as captured (None = silent packet of `frames`).
pub fn push(data: Option<&[f32]>, frames: usize, now: f64) {
    if !FEED.load(Ordering::Relaxed) || frames == 0 { return; }
    if now < f64::from_bits(HOLD_UNTIL.load(Ordering::Relaxed)) { return; }
    let comp = capture_gain();
    if let Some(d) = data {
        if too_loud(d, comp) {
            // the volume is ramping (or someone raised Spotify): this would be painfully loud; hold a bit
            GATED.fetch_add(1, Ordering::Relaxed);
            HOLD_UNTIL.store((now + 0.3).to_bits(), Ordering::Relaxed);
            return;
        }
    }
    crate::loud::measure(data, frames, comp);
    let mut w = W.load(Ordering::Relaxed);
    for i in 0..frames {
        let at = (w as usize & (NFR - 1)) * 2;
        let (l, r) = match data { Some(d) => (d[2 * i] * comp, d[2 * i + 1] * comp), None => (0.0, 0.0) };
        RING[at].store(l.to_bits(), Ordering::Relaxed);
        RING[at + 1].store(r.to_bits(), Ordering::Relaxed);
        w = w.wrapping_add(1);
    }
    W.store(w, Ordering::Release);
}

const PARTY_BOOST: f32 = 316.227_75;     // EXPERIMENTAL +50 dB in the same gain stage as Station volume
const PARTY_TRUE_PEAK_CEILING: f32 = 0.94; // Party final true-peak target, same conservative headroom as ordinary
const ORDINARY_TRUE_PEAK_CEILING: f32 = 0.94; // ordinary path final true-peak guard; still below full scale
/// The ordinary final guard should be rare: slow + fast low-band stages do the bass work before recombination.
const SAFETY_LOOKAHEAD: usize = 192;     // 4 ms at 48 kHz
const SAFETY_RELEASE: f32 = 0.001;       // 1/e recovery about 21 ms; no long hold after a transient
/// Party mode protection is intentionally left unchanged while ordinary bass is redesigned.
const PARTY_LOOKAHEAD: usize = 192;      // 4 ms at 48 kHz
const FINE_XOVER_HZ: f32 = 160.0;         // keep 150-280 Hz punch outside the sub-bass dynamics band
const FINE_XOVER_TAPS: usize = 513;       // longer symmetric filter keeps a clean low/high transition at 160 Hz
// Transparent frequency-selective dynamics. Ordinary radio and Party each own separate instances of these stages.
const NORMAL_LOW_CEILING: f32 = 0.95;
const NORMAL_HIGH_CEILING: f32 = 0.50;
const NORMAL_LOW_RELEASE: f32 = 0.0008;   // 1/e recovery about 26 ms: do not waveform-ride the bass
const NORMAL_HIGH_RELEASE: f32 = 0.0008;
// Party is currently tuned for bass balance first; these are independent of the ordinary constants above.
const PARTY_LOW_CEILING: f32 = 0.95;
const PARTY_HIGH_CEILING: f32 = 0.50;
const PARTY_LOW_RELEASE: f32 = 0.0008;
const PARTY_HIGH_RELEASE: f32 = 0.0008;
const PARTY_HIGH_MAKEUP: f32 = 1.0;       // no high-band tilt: bass fundamentals stay stronger than mids/highs
const PARTY_LOW_MIX: f32 = 1.0;           // no low-band attenuation after limiting
const PARTY_FINAL_RELEASE: f32 = 0.001;   // final guard 1/e recovery about 21 ms
/// The linear-phase split is for dynamics only. Recombining the two bands reconstructs the delayed input exactly.
const XOVER_TAPS: usize = 257;           // odd, symmetric; 5.3 ms total span, 2.67 ms group delay
const XOVER_HZ: f64 = 280.0;
/// Ordinary low-band sample allocation: 0.92 leaves margin below the 0.94 final true-peak target.
const LOW_MIX_CEILING: f32 = 0.92;
/// Slow bass-level control: acts on the smoothed rectified envelope, not individual samples.
const LOW_COMP_THRESHOLD: f32 = 0.80;
const LOW_COMP_RATIO: f32 = 8.0;
const LOW_COMP_ATTACK: f32 = 0.002600;   // 8 ms time constant at 48 kHz
const LOW_COMP_RELEASE: f32 = 0.0001736; // 120 ms time constant at 48 kHz
const LOW_COMP_AUTO_MAKEUP: f32 = 0.25;  // return 25% of the slow stage's own reduction as smooth makeup
const LOW_BASS_MAKEUP_DB_PER_DB: f32 = 0.25; // calibrated low-band makeup: +3 dB at Station +9/bass +12, +0 at bass Off
const LOW_BASS_MAKEUP_START_DB: f32 = 6.0;   // progressive gain staging: only the highest Station setting gets it
const LOW_BASS_MAKEUP_FULL_DB: f32 = 9.0;
const LOW_LOOKAHEAD: usize = 96;         // 2 ms fast peak lookahead, applied equally to low and high
const LOW_RELEASE: f32 = 0.0012;         // fast-stage 1/e recovery about 17 ms
const LIMIT_MAX_LOOKAHEAD: usize = 192;

const TP_PHASES: usize = 8;
const TP_TAPS: usize = 24;
const TP_DELAY: usize = 12; // causal interpolator group delay, in native 48 kHz samples (rounded up)

/// 8x polyphase windowed-sinc interpolator, used only for peak detection. Its causal low-pass has a linear-phase
/// delay of (TP_PHASES*TP_TAPS-1)/(2*TP_PHASES) native samples.
fn tp_coefficients() -> &'static [[f32; TP_TAPS]; TP_PHASES] {
    static COEFF: std::sync::OnceLock<[[f32; TP_TAPS]; TP_PHASES]> = std::sync::OnceLock::new();
    COEFF.get_or_init(|| {
        let length = TP_PHASES * TP_TAPS;
        let center = (length - 1) as f64 / 2.0;
        let mut h = [0.0f64; 256]; // TP_PHASES * TP_TAPS = 192; fixed-size scratch for const generic-free init
        for (n, slot) in h[..length].iter_mut().enumerate() {
            let x = (n as f64 - center) / TP_PHASES as f64;
            let sinc = if x.abs() < 1e-12 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
            let a = 2.0 * std::f64::consts::PI * n as f64 / (length - 1) as f64;
            let blackman = 0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos();
            *slot = sinc * blackman;
        }
        let sum: f64 = h[..length].iter().sum();
        let mut out = [[0.0f32; TP_TAPS]; TP_PHASES];
        for phase in 0..TP_PHASES {
            for k in 0..TP_TAPS { out[phase][k] = (h[k * TP_PHASES + phase] * TP_PHASES as f64 / sum) as f32; }
        }
        out
    })
}

/// Oversampled inter-sample peak detector. Every input sample produces eight band-limited interpolated values per
/// channel; the limiter uses the maximum, not just the magnitudes of stored samples.
struct TruePeakDetector { l: [f32; TP_TAPS], r: [f32; TP_TAPS], pos: usize }
impl TruePeakDetector {
    const fn new() -> Self { Self { l: [0.0; TP_TAPS], r: [0.0; TP_TAPS], pos: 0 } }
    fn push(&mut self, l: f32, r: f32) -> f32 {
        let c = tp_coefficients();
        let at = self.pos;
        self.l[at] = l; self.r[at] = r;
        self.pos = (at + 1) % TP_TAPS;
        let mut peak = 0.0f32;
        for weights in c {
            let (mut sl, mut sr) = (0.0f32, 0.0f32);
            let mut index = at; // newest sample first for this output phase
            for &coefficient in weights {
                sl += self.l[index] * coefficient;
                sr += self.r[index] * coefficient;
                index = if index == 0 { TP_TAPS - 1 } else { index - 1 };
            }
            peak = peak.max(sl.abs()).max(sr.abs());
        }
        peak
    }
}

/// Stereo-linked lookahead gain-riding protection driven by oversampled peaks, not individual sample magnitudes.
/// Party mode and the ordinary final guard each own an independent instance with their own tuning.
struct TruePeakLimiter {
    delay_l: [f32; LIMIT_MAX_LOOKAHEAD],
    delay_r: [f32; LIMIT_MAX_LOOKAHEAD],
    peaks: [f32; LIMIT_MAX_LOOKAHEAD], // oversampled peak estimate for each slot in the lookahead window
    pos: usize,
    gain: f32,
    primed: bool,
    window: usize,
    release: f32,
    ceiling: f32,
    detector: TruePeakDetector,
}
impl TruePeakLimiter {
    const fn tuned(window: usize, release: f32, ceiling: f32) -> Self {
        Self { delay_l: [0.0; LIMIT_MAX_LOOKAHEAD], delay_r: [0.0; LIMIT_MAX_LOOKAHEAD],
               peaks: [0.0; LIMIT_MAX_LOOKAHEAD], pos: 0, gain: 1.0, primed: false,
               window, release, ceiling, detector: TruePeakDetector::new() }
    }
    const fn safety() -> Self { Self::tuned(SAFETY_LOOKAHEAD, SAFETY_RELEASE, ORDINARY_TRUE_PEAK_CEILING) }
    const fn normal_low() -> Self { Self::tuned(PARTY_LOOKAHEAD, NORMAL_LOW_RELEASE, NORMAL_LOW_CEILING) }
    const fn normal_high() -> Self { Self::tuned(PARTY_LOOKAHEAD, NORMAL_HIGH_RELEASE, NORMAL_HIGH_CEILING) }
    const fn party() -> Self { Self::tuned(PARTY_LOOKAHEAD, PARTY_FINAL_RELEASE, PARTY_TRUE_PEAK_CEILING) }
    const fn party_low() -> Self { Self::tuned(PARTY_LOOKAHEAD, PARTY_LOW_RELEASE, PARTY_LOW_CEILING) }
    const fn party_high() -> Self { Self::tuned(PARTY_LOOKAHEAD, PARTY_HIGH_RELEASE, PARTY_HIGH_CEILING) }
    fn reset(&mut self) { *self = Self::tuned(self.window, self.release, self.ceiling); }
    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let peak = self.detector.push(l, r);
        let mut window_peak = peak;
        for &previous in &self.peaks[..self.window] {
            if previous > window_peak { window_peak = previous; }
        }
        let desired = if window_peak > self.ceiling { self.ceiling / window_peak } else { 1.0 };
        let at = self.pos;
        let (left, right) = (self.delay_l[at], self.delay_r[at]);
        // The oversampled detector has ~12 samples of causal group delay. The estimate that belongs to the delayed
        // sample being emitted is therefore TP_DELAY slots ahead of the raw delay slot at this moment.
        let aligned_peak = self.peaks[(at + TP_DELAY) % self.window];
        let safe_gain = if aligned_peak > self.ceiling { self.ceiling / aligned_peak } else { 1.0 };
        if !self.primed {
            self.gain = desired.min(safe_gain);
            self.primed = true;
        } else if desired < self.gain {
            self.gain = (self.gain - 1.0 / self.window as f32).max(desired);
        } else {
            self.gain += (desired - self.gain) * self.release;
            if self.gain > desired { self.gain = desired; }
        }
        if self.gain > safe_gain { self.gain = safe_gain; }
        self.delay_l[at] = l; self.delay_r[at] = r;
        self.peaks[at] = peak;
        self.pos = (at + 1) % self.window;
        (left * self.gain, right * self.gain)
    }
}

fn lowpass_coefficients() -> &'static [f32; XOVER_TAPS] {
    static COEFF: std::sync::OnceLock<[f32; XOVER_TAPS]> = std::sync::OnceLock::new();
    COEFF.get_or_init(|| {
        let mut h = [0.0f64; XOVER_TAPS];
        let center = (XOVER_TAPS / 2) as isize;
        for (i, slot) in h.iter_mut().enumerate() {
            let n = i as isize - center;
            let sinc = if n == 0 { 2.0 * XOVER_HZ / SR } else {
                (2.0 * std::f64::consts::PI * XOVER_HZ * n as f64 / SR).sin()
                    / (std::f64::consts::PI * n as f64)
            };
            let a = 2.0 * std::f64::consts::PI * i as f64 / (XOVER_TAPS - 1) as f64;
            let blackman = 0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos(); // low sidelobes; linear phase
            *slot = sinc * blackman;
        }
        let sum: f64 = h.iter().sum();
        let mut out = [0.0f32; XOVER_TAPS];
        for (dst, src) in out.iter_mut().zip(h) { *dst = (src / sum) as f32; }
        out
    })
}

/// Linear-phase complementary low/high splitter. High = delayed input - low, so low + high reproduces the
/// delayed input exactly. Both bands have the same 2.67 ms delay; there is no phase mismatch between them.
struct BandSplit {
    left: [f32; XOVER_TAPS],
    right: [f32; XOVER_TAPS],
    pos: usize,
}
impl BandSplit {
    const fn new() -> Self { Self { left: [0.0; XOVER_TAPS], right: [0.0; XOVER_TAPS], pos: 0 } }
    fn reset(&mut self) { *self = Self::new(); }
    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32, f32, f32) {
        let c = lowpass_coefficients();
        let pos = self.pos;
        self.left[pos] = l; self.right[pos] = r;
        let (mut low_l, mut low_r) = (0.0f32, 0.0f32);
        let mut index = pos;
        for &coefficient in c {
            low_l += self.left[index] * coefficient;
            low_r += self.right[index] * coefficient;
            index = if index == 0 { XOVER_TAPS - 1 } else { index - 1 };
        }
        // Symmetric FIR: output is aligned with input delayed by the centre tap.
        let delayed_at = (pos + XOVER_TAPS - XOVER_TAPS / 2) % XOVER_TAPS;
        let (delayed_l, delayed_r) = (self.left[delayed_at], self.right[delayed_at]);
        self.pos = (pos + 1) % XOVER_TAPS;
        (low_l, low_r, delayed_l - low_l, delayed_r - low_r)
    }
}

/// Party-only linear-phase split. It is intentionally independent of the ordinary 280 Hz crossover and its state.
fn party_lowpass_coefficients() -> &'static [f32; FINE_XOVER_TAPS] {
    static COEFF: std::sync::OnceLock<[f32; FINE_XOVER_TAPS]> = std::sync::OnceLock::new();
    COEFF.get_or_init(|| {
        let mut h = [0.0f64; FINE_XOVER_TAPS];
        let center = (FINE_XOVER_TAPS / 2) as isize;
        for (i, slot) in h.iter_mut().enumerate() {
            let n = i as isize - center;
            let sinc = if n == 0 { 2.0 * FINE_XOVER_HZ as f64 / SR } else {
                (2.0 * std::f64::consts::PI * FINE_XOVER_HZ as f64 * n as f64 / SR).sin()
                    / (std::f64::consts::PI * n as f64)
            };
            let a = 2.0 * std::f64::consts::PI * i as f64 / (FINE_XOVER_TAPS - 1) as f64;
            *slot = sinc * (0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos());
        }
        let sum: f64 = h.iter().sum();
        let mut out = [0.0f32; FINE_XOVER_TAPS];
        for (dst, src) in out.iter_mut().zip(h) { *dst = (src / sum) as f32; }
        out
    })
}

struct PartyBandSplit { left: [f32; FINE_XOVER_TAPS], right: [f32; FINE_XOVER_TAPS], pos: usize }
impl PartyBandSplit {
    const fn new() -> Self { Self { left: [0.0; FINE_XOVER_TAPS], right: [0.0; FINE_XOVER_TAPS], pos: 0 } }
    fn reset(&mut self) { *self = Self::new(); }
    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32, f32, f32) {
        let c = party_lowpass_coefficients();
        let pos = self.pos;
        self.left[pos] = l; self.right[pos] = r;
        let (mut low_l, mut low_r) = (0.0f32, 0.0f32);
        let mut index = pos;
        for &coefficient in c {
            low_l += self.left[index] * coefficient;
            low_r += self.right[index] * coefficient;
            index = if index == 0 { FINE_XOVER_TAPS - 1 } else { index - 1 };
        }
        let delayed_at = (pos + FINE_XOVER_TAPS - FINE_XOVER_TAPS / 2) % FINE_XOVER_TAPS;
        let (delayed_l, delayed_r) = (self.left[delayed_at], self.right[delayed_at]);
        self.pos = (pos + 1) % FINE_XOVER_TAPS;
        (low_l, low_r, delayed_l - low_l, delayed_r - low_r)
    }
}

/// Stage A: slow, stereo-linked bass compressor. The rectified low-band envelope smooths across waveform cycles;
/// 8 ms attack preserves the initial transient, 120 ms release recovers without pumping. It controls sustained bass
/// level before the fast peak catcher. A quarter of its own gain reduction is returned as smooth makeup: a standard
/// auto-makeup gain-staging step, so higher drive does not simply become quieter.
struct LowBandCompressor { envelope: f32, gain: f32 }
impl LowBandCompressor {
    const fn new() -> Self { Self { envelope: 0.0, gain: 1.0 } }
    fn reset(&mut self) { *self = Self::new(); }
    #[inline]
    fn process(&mut self, low_l: f32, low_r: f32, bass_makeup_gain: f32) -> (f32, f32) {
        let detector = low_l.abs().max(low_r.abs());
        let env_coeff = if detector > self.envelope { LOW_COMP_ATTACK } else { LOW_COMP_RELEASE };
        self.envelope += (detector - self.envelope) * env_coeff;
        let desired = if self.envelope > LOW_COMP_THRESHOLD {
            ((LOW_COMP_THRESHOLD + (self.envelope - LOW_COMP_THRESHOLD) / LOW_COMP_RATIO) / self.envelope).min(1.0)
        } else { 1.0 };
        let gain_coeff = if desired < self.gain { LOW_COMP_ATTACK } else { LOW_COMP_RELEASE };
        self.gain += (desired - self.gain) * gain_coeff;
        self.gain = self.gain.clamp(0.0, 1.0);
        let makeup_gain = self.gain.powf(1.0 - LOW_COMP_AUTO_MAKEUP) * bass_makeup_gain;
        (low_l * makeup_gain, low_r * makeup_gain)
    }
}

/// Stage B: fast frequency-selective lookahead limiter for genuinely excessive low-band peaks. It delays BOTH
/// low and high by the same lookahead (96 samples), so recombination is aligned and the bound belongs to the
/// exact high-band samples being emitted. The allowed gain interval is sign-aware: opposite-sign low/high samples
/// can cancel a little, allowing more bass while still proving |limited_low + high| <= ceiling.
struct LowBandPeakLimiter {
    delay_low_l: [f32; LIMIT_MAX_LOOKAHEAD],
    delay_low_r: [f32; LIMIT_MAX_LOOKAHEAD],
    delay_high_l: [f32; LIMIT_MAX_LOOKAHEAD],
    delay_high_r: [f32; LIMIT_MAX_LOOKAHEAD],
    lower: [f32; LIMIT_MAX_LOOKAHEAD],
    upper: [f32; LIMIT_MAX_LOOKAHEAD],
    pos: usize,
    gain: f32,
    primed: bool,
    window: usize,
    release: f32,
    ceiling: f32,
}
impl LowBandPeakLimiter {
    const fn new() -> Self {
        Self { delay_low_l: [0.0; LIMIT_MAX_LOOKAHEAD], delay_low_r: [0.0; LIMIT_MAX_LOOKAHEAD],
               delay_high_l: [0.0; LIMIT_MAX_LOOKAHEAD], delay_high_r: [0.0; LIMIT_MAX_LOOKAHEAD],
               lower: [0.0; LIMIT_MAX_LOOKAHEAD], upper: [1.0; LIMIT_MAX_LOOKAHEAD], pos: 0, gain: 1.0, primed: false,
               window: LOW_LOOKAHEAD, release: LOW_RELEASE, ceiling: LOW_MIX_CEILING }
    }
    fn reset(&mut self) { *self = Self::new(); }
    #[inline]
    fn process(&mut self, low_l: f32, low_r: f32, high_l: f32, high_r: f32) -> (f32, f32, f32, f32) {
        let (lower, upper) = low_gain_bounds(low_l, low_r, high_l, high_r, self.ceiling);
        let mut desired = upper;
        for &previous in &self.upper[..self.window] {
            if previous < desired { desired = previous; }
        }
        let at = self.pos;
        let (left, right) = (self.delay_low_l[at], self.delay_low_r[at]);
        let (high_left, high_right) = (self.delay_high_l[at], self.delay_high_r[at]);
        let (safe_low, safe_high) = (self.lower[at], self.upper[at]);
        if !self.primed {
            self.gain = desired.min(safe_high);
            self.primed = true;
        } else if desired < self.gain {
            self.gain = (self.gain - 1.0 / self.window as f32).max(desired);
        } else {
            self.gain += (desired - self.gain) * self.release;
            if self.gain > desired { self.gain = desired; }
        }
        if self.gain > safe_high { self.gain = safe_high; }
        if safe_low <= safe_high && self.gain < safe_low { self.gain = safe_low; }
        self.delay_low_l[at] = low_l;
        self.delay_low_r[at] = low_r;
        self.delay_high_l[at] = high_l;
        self.delay_high_r[at] = high_r;
        self.lower[at] = lower;
        self.upper[at] = upper;
        self.pos = (at + 1) % self.window;
        (left * self.gain, right * self.gain, high_left, high_right)
    }
}

/// Gain interval that keeps both channels of one aligned low/high pair inside the sample ceiling.
/// Returns (lower, upper), clamped to the possible gain range [0,1]. If a channel's high band alone is over,
/// low cannot cure it; such a pair imposes no bound and the final true-peak guard handles the residual.
fn low_gain_bounds(low_l: f32, low_r: f32, high_l: f32, high_r: f32, ceiling: f32) -> (f32, f32) {
    let (mut lower, mut upper) = (0.0f32, 1.0f32);
    for (low, high) in [(low_l, high_l), (low_r, high_r)] {
        if low.abs() <= 1e-9 { continue; }
        let a = (-ceiling - high) / low;
        let b = (ceiling - high) / low;
        lower = lower.max(a.min(b));
        upper = upper.min(a.max(b));
    }
    lower = lower.max(0.0);
    upper = upper.clamp(0.0, 1.0);
    if lower > upper { (0.0, upper) } else { (lower, upper) }
}

fn low_bass_makeup_db(station_db: f32, bass_db: f32) -> f32 {
    let station_weight = ((station_db - LOW_BASS_MAKEUP_START_DB) / (LOW_BASS_MAKEUP_FULL_DB - LOW_BASS_MAKEUP_START_DB)).clamp(0.0, 1.0);
    LOW_BASS_MAKEUP_DB_PER_DB * bass_db * station_weight
}

struct TruePeakLimiterCell(UnsafeCell<TruePeakLimiter>);
unsafe impl Sync for TruePeakLimiterCell {}
static NORMAL_SAFETY_LIMITER: TruePeakLimiterCell = TruePeakLimiterCell(UnsafeCell::new(TruePeakLimiter::safety()));
static NORMAL_LOW_LIMITER: TruePeakLimiterCell = TruePeakLimiterCell(UnsafeCell::new(TruePeakLimiter::normal_low()));
static NORMAL_HIGH_LIMITER: TruePeakLimiterCell = TruePeakLimiterCell(UnsafeCell::new(TruePeakLimiter::normal_high()));
static PARTY_LIMITER: TruePeakLimiterCell = TruePeakLimiterCell(UnsafeCell::new(TruePeakLimiter::party()));
struct BandSplitCell(UnsafeCell<BandSplit>);
unsafe impl Sync for BandSplitCell {}
static BAND_SPLIT: BandSplitCell = BandSplitCell(UnsafeCell::new(BandSplit::new()));
struct LowBandCompressorCell(UnsafeCell<LowBandCompressor>);
unsafe impl Sync for LowBandCompressorCell {}
static LOW_BAND_COMPRESSOR: LowBandCompressorCell = LowBandCompressorCell(UnsafeCell::new(LowBandCompressor::new()));
/// Party-only band dynamics and private crossover state. Never touched by ordinary/in-car playback.
static PARTY_LOW_LIMITER: TruePeakLimiterCell = TruePeakLimiterCell(UnsafeCell::new(TruePeakLimiter::party_low()));
static PARTY_HIGH_LIMITER: TruePeakLimiterCell = TruePeakLimiterCell(UnsafeCell::new(TruePeakLimiter::party_high()));
struct PartyBandSplitCell(UnsafeCell<PartyBandSplit>);
unsafe impl Sync for PartyBandSplitCell {}
static PARTY_BAND_SPLIT: PartyBandSplitCell = PartyBandSplitCell(UnsafeCell::new(PartyBandSplit::new()));
static NORMAL_BAND_SPLIT: PartyBandSplitCell = PartyBandSplitCell(UnsafeCell::new(PartyBandSplit::new()));
struct LowBandPeakLimiterCell(UnsafeCell<LowBandPeakLimiter>);
unsafe impl Sync for LowBandPeakLimiterCell {}
static LOW_BAND_LIMITER: LowBandPeakLimiterCell = LowBandPeakLimiterCell(UnsafeCell::new(LowBandPeakLimiter::new()));

/// Low shelf used for the bass boost: 120 Hz corner, Butterworth Q. Transposed direct form II keeps the state of
/// one channel between mixer blocks (each block is only 256 frames and a song can last minutes).
#[derive(Clone, Copy)]
struct LowShelf { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z1: f32, z2: f32 }
impl LowShelf {
    const BYPASS: Self = Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 };
    fn new(gain_db: f32, freq_hz: f64) -> Self {
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * freq_hz / SR;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0f64.sqrt()); // shelf slope 1.0
        let beta = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cos + beta;
        Self {
            b0: ((a * ((a + 1.0) - (a - 1.0) * cos + beta)) / a0) as f32,
            b1: ((2.0 * a * ((a - 1.0) - (a + 1.0) * cos)) / a0) as f32,
            b2: ((a * ((a + 1.0) - (a - 1.0) * cos - beta)) / a0) as f32,
            a1: ((-2.0 * ((a - 1.0) + (a + 1.0) * cos)) / a0) as f32,
            a2: (((a + 1.0) + (a - 1.0) * cos - beta) / a0) as f32,
            z1: 0.0, z2: 0.0,
        }
    }
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

struct BassEq { gain_db: f32, channels: [LowShelf; 2] }
impl BassEq {
    const fn new() -> Self { Self { gain_db: -1.0, channels: [LowShelf::BYPASS; 2] } }
    fn set(&mut self, gain_db: f32) {
        if (self.gain_db - gain_db).abs() > 0.001 {
            self.gain_db = gain_db;
            self.channels = if gain_db > 0.0 {
                let ch = LowShelf::new(gain_db, 120.0);
                [ch, ch]
            } else {
                [LowShelf::BYPASS; 2]
            };
        }
    }
}
struct EqCell(UnsafeCell<BassEq>);
unsafe impl Sync for EqCell {}
static BASS_EQ: EqCell = EqCell(UnsafeCell::new(BassEq::new()));

/// A captured packet that, given `comp`, would be far too loud to be a song (PEAK_MAX).
fn too_loud(d: &[f32], comp: f32) -> bool { d.iter().fold(0f32, |m, x| m.max(x.abs())) * comp > PEAK_MAX }

/// Build the 256-frame block for one tick from the ring (or silence).
unsafe fn build(blk: &mut [f32; FRAMES * 3]) {
    let w = W.load(Ordering::Acquire);
    let mut r = R.load(Ordering::Relaxed);
    let mut avail = w.wrapping_sub(r);
    let mut ok = false;
    if !FEED.load(Ordering::Relaxed) || avail > NFR as u32 {
        r = w; PRIMED.store(false, Ordering::Relaxed);
    } else {
        if avail > HIGH { r = w.wrapping_sub(PREROLL); avail = PREROLL; SKIPS.fetch_add(1, Ordering::Relaxed); }
        if !PRIMED.load(Ordering::Relaxed) && avail >= PREROLL { PRIMED.store(true, Ordering::Relaxed); }
        if PRIMED.load(Ordering::Relaxed) {
            if avail >= FRAMES as u32 { ok = true; } else { PRIMED.store(false, Ordering::Relaxed); UNDERRUNS.fetch_add(1, Ordering::Relaxed); }
        }
    }
    let want = crate::loud::target_db();
    if ok {
        // a local file's loudness gain (loud.rs): ramped, across the block sample by sample
        let cur = f(&NORM_DB);
        let step = crate::loud::RAMP_DB_PER_S * FRAMES as f32 / SR as f32;
        let next = if want > cur { (cur + step).min(want) } else { (cur - step).max(want) };
        NORM_DB.store(next.to_bits(), Ordering::Relaxed);
        // The existing station output selector: inside the car versus the outside-car audio path. Party mode only
        // multiplies the same gain stage used by Station volume on the outside path; it never boosts inside the car.
        let image = IMAGE.load(Ordering::Relaxed);
        let radio = if image == 0 { 0 } else { crate::game::radio_object(image) };
        let in_car = radio != 0 && unsafe { rq(radio + crate::game::O_PLAYER_VEH) } != 0;
        let party_on = party_active(in_car, PARTY_MODE.load(Ordering::Relaxed));
        let base_gain = f(&GAIN);
        let g = station_gain(base_gain, party_on);
        let g0 = g * 10f32.powf(cur / 20.0);
        let dg = (g * 10f32.powf(next / 20.0) - g0) / FRAMES as f32;
        // The existing bass selection follows that same in-car / outside-car route. At 0 dB it is a bit-exact bypass.
        let bass_setting = if in_car { &BASS_CAR_DB } else { &BASS_EARBUDS_DB };
        let bass_db = f(bass_setting);
        let eq = &mut *BASS_EQ.0.get();
        eq.set(bass_db);
        let bass_on = bass_db > 0.0;
        let party_limiter = &mut *PARTY_LIMITER.0.get();
        let party_low = &mut *PARTY_LOW_LIMITER.0.get();
        let party_high = &mut *PARTY_HIGH_LIMITER.0.get();
        let party_split = &mut *PARTY_BAND_SPLIT.0.get();
        let normal_safety = &mut *NORMAL_SAFETY_LIMITER.0.get();
        let normal_low = &mut *NORMAL_LOW_LIMITER.0.get();
        let normal_high = &mut *NORMAL_HIGH_LIMITER.0.get();
        let normal_split = &mut *NORMAL_BAND_SPLIT.0.get();
        let normal_limiting = output_limit_active(base_gain, bass_on);
        if party_on {
            normal_split.reset(); normal_low.reset(); normal_high.reset(); normal_safety.reset();
        } else if normal_limiting {
            party_limiter.reset(); party_low.reset(); party_high.reset(); party_split.reset();
        } else {
            party_limiter.reset(); party_low.reset(); party_high.reset(); party_split.reset();
            normal_split.reset(); normal_low.reset(); normal_high.reset(); normal_safety.reset();
        }
        for k in 0..FRAMES {
            let gk = g0 + dg * k as f32;
            let at = ((r as usize + k) & (NFR - 1)) * 2;
            let (mut l, mut rr) = (f32::from_bits(RING[at].load(Ordering::Relaxed)) * gk, f32::from_bits(RING[at + 1].load(Ordering::Relaxed)) * gk);
            if bass_on {
                l = eq.channels[0].process(l);
                rr = eq.channels[1].process(rr);
            }
            if party_on {
                // Party: normalize +50 dB back to the station/EQ reference, then manage bass and mid/high in
                // separate filter banks. No low-band attenuation or high tilt: bass weight comes first.
                let (low_l, low_r, high_l, high_r) = party_split.process(l / PARTY_BOOST, rr / PARTY_BOOST);
                let (low_dense_l, low_dense_r) = party_low.process(low_l, low_r);
                let (high_dense_l, high_dense_r) = party_high.process(high_l * PARTY_HIGH_MAKEUP, high_r * PARTY_HIGH_MAKEUP);
                let (pl, pr) = party_limiter.process(low_dense_l * PARTY_LOW_MIX + high_dense_l,
                                                    low_dense_r * PARTY_LOW_MIX + high_dense_r);
                l = pl; rr = pr;
            } else if normal_limiting {
                // Ordinary: independent low/high dynamics at 160 Hz. Mids/highs cannot drive bass gain reduction;
                // slow recovery preserves waveform and sustain; the final guard only catches residual peaks.
                let (low_l, low_r, high_l, high_r) = normal_split.process(l, rr);
                let (limited_low_l, limited_low_r) = normal_low.process(low_l, low_r);
                let (limited_high_l, limited_high_r) = normal_high.process(high_l, high_r);
                let (safe_l, safe_r) = normal_safety.process(limited_low_l + limited_high_l, limited_low_r + limited_high_r);
                l = safe_l; rr = safe_r;
            }
            blk[k] = l; blk[FRAMES + k] = rr; blk[2 * FRAMES + k] = (l + rr) * 0.5;
        }
        r = r.wrapping_add(FRAMES as u32);
        BLOCKS.fetch_add(1, Ordering::Relaxed);
    } else {
        blk.fill(0.0);
        (&mut *BASS_EQ.0.get()).channels = [LowShelf::BYPASS; 2];
        (&mut *PARTY_LIMITER.0.get()).reset();
        (&mut *PARTY_LOW_LIMITER.0.get()).reset();
        (&mut *PARTY_HIGH_LIMITER.0.get()).reset();
        (&mut *PARTY_BAND_SPLIT.0.get()).reset();
        (&mut *NORMAL_SAFETY_LIMITER.0.get()).reset();
        (&mut *NORMAL_LOW_LIMITER.0.get()).reset();
        (&mut *NORMAL_HIGH_LIMITER.0.get()).reset();
        (&mut *NORMAL_BAND_SPLIT.0.get()).reset();
        (&mut *BAND_SPLIT.0.get()).reset();
        (&mut *LOW_BAND_COMPRESSOR.0.get()).reset();
        (&mut *LOW_BAND_LIMITER.0.get()).reset();
        NORM_DB.store(want.to_bits(), Ordering::Relaxed); // nothing playing: no ramp to hear
    }
    R.store(r, Ordering::Relaxed);
    let q = w.wrapping_sub(r).min(NFR as u32);
    QUEUED.store(q, Ordering::Relaxed);
    let a = f(&QAVG);
    QAVG.store((a + (q as f32 - a) * 0.005).to_bits(), Ordering::Relaxed);
}

unsafe fn replace(wp: usize) {
    let clone = CLONE.load(Ordering::Relaxed);
    if clone == 0 { return; }
    let target = core::ptr::read_unaligned((clone + ST_SOUND_ID) as *const u16);
    if target == 0xffff || core::ptr::read_unaligned((wp + WP_SOUND_ID) as *const u16) != target { return; }
    let image = IMAGE.load(Ordering::Relaxed);
    let g = rq(image + G_OUT); if g == 0 { return; }
    let ob = rq(g + OUT_BUFS); if ob == 0 { return; }
    let a = rq(image + G_AUDIO); if a == 0 { return; }
    let tick = rd(a + AUDIO_TICK);
    HITS.fetch_add(1, Ordering::Relaxed);
    let cell = BLK.0.get();
    let par = (tick & 1) as usize;
    let old = CLOCK.load(Ordering::Acquire);
    let mut lost = false;
    if old != tick && CLOCK.compare_exchange(old, tick, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
        close_tick(tick);
        build(&mut (*cell)[par]);
        READY.store(tick, Ordering::Release);
    } else {
        // another wave player of the station builds this tick's block: wait for it (microseconds); if that takes too
        // long this wave player gets silence (the shared block is the builder's: never written here)
        let mut n = 0;
        while READY.load(Ordering::Acquire) != tick {
            n += 1;
            if n > 20000 { SPINS_LOST.fetch_add(1, Ordering::Relaxed); lost = true; break; }
            std::hint::spin_loop();
        }
    }
    // the carrier's outgoing song (MUTE_WP, set by this tick's builder before READY): silence, so our audio is not
    // heard twice while the next song starts
    let muted = !lost && wp == MUTE_WP.load(Ordering::Relaxed);
    if muted { MUTED.fetch_add(1, Ordering::Relaxed); }
    let blk: &[f32; FRAMES * 3] = if lost || muted { &SILENT } else { &(*cell)[par] };
    // the game will play this wave player at -headroom: raise our block by it (per wave player: two of the station's
    // can overlap at a song change, each with its own song's headroom)
    let h = core::ptr::read_unaligned((wp + WP_HEADROOM) as *const f32);
    let hg = if h.is_finite() && h.abs() <= HEADROOM_MAX {
        if !muted { CARRIER_DB.store(h.to_bits(), Ordering::Relaxed); }
        10f32.powf(h / 20.0)
    } else { 1.0 };
    let ch = (core::ptr::read_unaligned((wp + WP_CHANNELS) as *const u16) as usize).min(8);
    // diagnostics (OVERLAP_TICKS): this wave player in this tick, and the game's own peak in its first channel
    let mut pk = 0f32;
    if let Some(slot) = (0..ch).map(|i| core::ptr::read_unaligned((wp + WP_SLOTS + 2 * i) as *const u16)).find(|&s| s != 0xffff) {
        let src = (ob + slot as usize * 0x400) as *const f32;
        for k in 0..FRAMES { pk = pk.max((*src.add(k)).abs()); }
    }
    // not a wave player that gave up waiting (lost): its builder may not have closed the tick before yet; nor one whose
    // tick a newer tick's builder already closed (counted, see OUT_OF_ORDER)
    let late = !lost && TICK_AT.load(Ordering::Relaxed) != tick;
    if late { OUT_OF_ORDER.fetch_add(1, Ordering::Relaxed); }
    let i = if lost || late { usize::MAX } else { TICK_N.fetch_add(1, Ordering::Relaxed) as usize };
    if i < 2 {
        TICK_WP[i].store(wp, Ordering::Relaxed);
        TICK_H[i].store(h.to_bits(), Ordering::Relaxed);
        TICK_PK[i].store(pk.to_bits(), Ordering::Relaxed);
    }
    // A newer builder can close the tick between the check above and these stores. We cannot retract the
    // registration after its reset, but must flag the session even when the builders never held EP_LOCK together.
    // CLOCK also catches an older builder resuming close_tick after a newer builder already finished it.
    if !lost && !late && (TICK_AT.load(Ordering::Relaxed) != tick || CLOCK.load(Ordering::Relaxed) != tick) {
        OUT_OF_ORDER.fetch_add(1, Ordering::Relaxed);
    }
    for i in 0..ch {
        let slot = core::ptr::read_unaligned((wp + WP_SLOTS + 2 * i) as *const u16);
        if slot == 0xffff { continue; }
        let src = if ch == 1 { &blk[2 * FRAMES..3 * FRAMES] } else { &blk[(i & 1) * FRAMES..(i & 1) * FRAMES + FRAMES] };
        let dst = (ob + slot as usize * 0x400) as *mut f32;
        for (k, v) in src.iter().enumerate() { *dst.add(k) = v * hg; }
    }
}

/// Slot 0 of the wave player vtable. rax of the game's function is passed through as it is.
unsafe extern "system" fn generate_hook(wp: usize) -> usize {
    INFLIGHT.fetch_add(1, Ordering::SeqCst);
    let orig: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(IMAGE.load(Ordering::Relaxed) + FN_GENERATE);
    let r = orig(wp);
    CALLS.fetch_add(1, Ordering::Relaxed);
    if r & 0xff != 0 {
        replace(wp);
        #[cfg(feature = "dev")] crate::rec::on_block(IMAGE.load(Ordering::Relaxed), wp);
    }
    INFLIGHT.fetch_sub(1, Ordering::SeqCst);
    r
}

unsafe fn write_slot(slot: usize, v: usize) -> bool {
    let mut old = 0u32;
    if VirtualProtect(slot as *const _, 8, PAGE_READWRITE, &mut old) == 0 { return false; }
    core::ptr::write_volatile(slot as *mut usize, v);
    let mut tmp = 0u32;
    VirtualProtect(slot as *const _, 8, old, &mut tmp);
    true
}

pub unsafe fn install(image: usize, clone: usize) -> Result<(), String> {
    if INSTALLED.load(Ordering::SeqCst) { return Ok(()); }
    if clone == 0 { return Err("no clone".into()); }
    let slot = image + VT_WAVE_PLAYER;
    let cur = rq(slot);
    if cur != image + FN_GENERATE {
        return Err(format!("wave player vtable slot 0 reads image+{:#x} (want image+{FN_GENERATE:#x}): other game build or another hook; not installed",
            cur.wrapping_sub(image)));
    }
    let sid = rd(clone + ST_SOUND_ID) & 0xffff;
    // the clone's asset must name no submix effect (VI-Patch: the known effect plays the left channel on both sides);
    // setup.rs zeroes the asset's +0x18..+0x40, and 0 is not "none"
    let asset = rq(clone + ST_ASSET);
    if asset != 0 && rd(asset + AS_EFFECT) != 0xffff_ffff {
        log(&format!("inject: clone asset effect {:#x} -> none", rd(asset + AS_EFFECT)));
        core::ptr::write_unaligned((asset + AS_EFFECT) as *mut u32, 0xffff_ffff);
    }
    IMAGE.store(image, Ordering::SeqCst);
    SLOT.store(slot, Ordering::SeqCst);
    CLONE.store(clone, Ordering::SeqCst);
    if !write_slot(slot, generate_hook as *const () as usize) { return Err("VirtualProtect on the vtable failed".into()); }
    INSTALLED.store(true, Ordering::SeqCst);
    // the carrier: let our station's music stream be created (we overwrite everything it plays)
    crate::silence::set_pass(true);
    let when = if sid == 0xffff { " (none yet: the game gives one when the station first plays)" } else { "" };
    log(&format!("inject: wave player hook in (vtable image+{VT_WAVE_PLAYER:#x}), station sound id {sid:#x}{when}, guard passes the clone's streams"));
    Ok(())
}

/// DLL detach: guard blocks again, vtable slot back, wait for calls still in our code.
pub unsafe fn teardown() {
    if !INSTALLED.swap(false, Ordering::SeqCst) { return; }
    FEED.store(false, Ordering::SeqCst);
    crate::silence::set_pass(false);
    let image = IMAGE.load(Ordering::SeqCst);
    write_slot(SLOT.load(Ordering::SeqCst), image + FN_GENERATE);
    CLONE.store(0, Ordering::SeqCst);
    let t0 = Instant::now();
    while INFLIGHT.load(Ordering::SeqCst) != 0 && t0.elapsed() < Duration::from_millis(500) { std::thread::sleep(Duration::from_millis(1)); }
    std::thread::sleep(Duration::from_millis(20)); // a call that read the slot just before the write
    log(&format!("inject: hook removed (calls {}, hits {}, blocks {}, underruns {}, skips {})", CALLS.load(Ordering::Relaxed),
        HITS.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed), UNDERRUNS.load(Ordering::Relaxed), SKIPS.load(Ordering::Relaxed)));
}

/// inject.py call vi_inject_gain <hex>: output gain in 1/1000 (0x3e8 = 1.0).
#[no_mangle]
pub unsafe extern "system" fn vi_inject_gain(p: *const u64) -> u32 {
    if p.is_null() { return 1; }
    let g = (*p as f32 / 1000.0).clamp(0.0, 8.0);
    GAIN.store(g.to_bits(), Ordering::SeqCst);
    log(&format!("inject: gain {g:.3}"));
    0
}

/// Bass boost in tenths of a dB, for the car speakers (vi_inject_bass_car). 0 = bypass, maximum +12 dB.
#[no_mangle]
pub unsafe extern "system" fn vi_inject_bass_car(p: *const u64) -> u32 {
    if p.is_null() { return 1; }
    let db = (*p as f32 / 10.0).clamp(0.0, 12.0);
    BASS_CAR_DB.store(db.to_bits(), Ordering::SeqCst);
    log(&format!("inject: car bass +{db:.1} dB"));
    0
}

/// Bass boost in tenths of a dB for headphones / earbuds (vi_inject_bass_earbuds). 0 = bypass, maximum +12 dB.
#[no_mangle]
pub unsafe extern "system" fn vi_inject_bass_earbuds(p: *const u64) -> u32 {
    if p.is_null() { return 1; }
    let db = (*p as f32 / 10.0).clamp(0.0, 12.0);
    BASS_EARBUDS_DB.store(db.to_bits(), Ordering::SeqCst);
    log(&format!("inject: headphones / earbuds bass +{db:.1} dB"));
    0
}

fn party_active(in_car: bool, enabled: bool) -> bool { enabled && !in_car }
fn station_gain(g: f32, party_on: bool) -> f32 { if party_on { g * PARTY_BOOST } else { g } }
fn output_limit_active(g: f32, bass_on: bool) -> bool { g > 1.0 || bass_on }

/// Party mode toggle: 0 = off, any other value = on. It adds an experimental +50 dB to the existing outside-car path.
#[no_mangle]
pub unsafe extern "system" fn vi_inject_party_mode(p: *const u64) -> u32 {
    if p.is_null() { return 1; }
    let on = *p != 0;
    PARTY_MODE.store(on, Ordering::SeqCst);
    log(&format!("inject: party mode {}", if on { "on (EXPERIMENTAL +50 dB outside-car boost, lookahead limited)" } else { "off" }));
    0
}

pub fn stats() -> String {
    format!("calls {} hits {} blocks {} underruns {} skips {} lost {} gated {} queued {:.0} ms local-file gain {:+.1} dB overlap {} ticks ({} out of order) muted {}",
        CALLS.load(Ordering::Relaxed), HITS.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed), UNDERRUNS.load(Ordering::Relaxed),
        SKIPS.load(Ordering::Relaxed), SPINS_LOST.load(Ordering::Relaxed), GATED.load(Ordering::Relaxed),
        QUEUED.load(Ordering::Relaxed) as f64 * 1000.0 / SR, f(&NORM_DB), OVERLAP_TICKS.load(Ordering::Relaxed),
        OUT_OF_ORDER.load(Ordering::Relaxed), MUTED.load(Ordering::Relaxed))
}

// ---- Spotify's own output (runs on the link thread; COM initialized there) ----

fn vol_file() -> std::path::PathBuf { crate::our_dir().join("vi_radio_spotify_volume.txt") }

pub(crate) fn spotify_pids() -> Vec<u32> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap as isize == -1 { return out; }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case("Spotify.exe") { out.push(e.th32ProcessID); }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Every audio session of a Spotify process on every active output device.
unsafe fn spotify_sessions() -> Vec<ISimpleAudioVolume> {
    let pids = spotify_pids();
    let mut out = Vec::new();
    if pids.is_empty() { return out; }
    let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return out };
    let Ok(col) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return out };
    for i in 0..col.GetCount().unwrap_or(0) {
        let Ok(dev) = col.Item(i) else { continue };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
        let Ok(se) = mgr.GetSessionEnumerator() else { continue };
        for j in 0..se.GetCount().unwrap_or(0) {
            let Ok(c) = se.GetSession(j) else { continue };
            let Ok(c2) = c.cast::<IAudioSessionControl2>() else { continue };
            if !pids.contains(&c2.GetProcessId().unwrap_or(0)) { continue; }
            if let Ok(v) = c.cast::<ISimpleAudioVolume>() { out.push(v); }
        }
    }
    out
}

/// Spotify's volume while it plays through the game. Owned by the link thread.
pub struct SpotifyVolume {
    /// the volume (and Spotify's own mute) to put back, saved when we first lowered it; None = we have not lowered it
    saved: Option<(f32, bool)>,
    restore_due: Option<Instant>,
    last_check: Option<Instant>,
}

impl SpotifyVolume {
    /// Start of the link thread: a volume left low by a crash is put back.
    pub fn new() -> Self {
        let mut s = SpotifyVolume { saved: None, restore_due: None, last_check: None };
        let lock = FileLock::take();
        // no lock: an older guard is restoring right now; the file stays its job
        if let (Some(_), Ok(t)) = (&lock, std::fs::read_to_string(vol_file())) {
            let (v, m) = parse_saved(&t);
            s.saved = Some((v, m));
            log(&format!("inject: Spotify volume was left lowered (crash?); putting back {v:.2}"));
            // take the file over: an older guard still waiting for Spotify then leaves it alone. Our guard first, so
            // a crash in between still has one (the old guard until the write, ours after it)
            spawn_guard();
            let _ = std::fs::write(vol_file(), saved_line(v, m));
        }
        drop(lock);
        if s.saved.is_some() { s.restore_now(); }
        s
    }

    /// Called every link tick: `on` = our station plays and the hook is in; `grace` = the player just left it and
    /// Spotify keeps playing (link.rs GRACE): stay lowered and keep the ring filled, so coming back is instant;
    /// `playing` = Spotify was playing at the last look (decides how long the volume ramp is waited out).
    pub fn tick(&mut self, on: bool, grace: bool, playing: bool) {
        if on {
            self.restore_due = None;
            // (re)lower every 2 s at most: Spotify makes its session when it starts playing, and a user may raise it
            if self.last_check.map(|t| t.elapsed() < Duration::from_secs(2)).unwrap_or(false) && FEED.load(Ordering::Relaxed) { return; }
            self.last_check = Some(Instant::now());
            unsafe { self.lower(playing); }
        } else if grace && self.saved.is_some() {
            self.restore_due = None; // nothing to do: no wave player of ours runs, the ring just keeps the latest audio
        } else {
            if FEED.swap(false, Ordering::SeqCst) { log("inject: feeding off"); }
            if self.saved.is_some() {
                // after the link paused Spotify, so its full-volume tail is not heard
                let due = *self.restore_due.get_or_insert_with(|| Instant::now() + Duration::from_millis(600));
                if Instant::now() >= due { self.restore_now(); }
            }
        }
    }

    unsafe fn lower(&mut self, playing: bool) {
        let sess = spotify_sessions();
        if sess.is_empty() { return; }
        let mut changed = false;
        for v in &sess {
            let Ok(cur) = v.GetMasterVolume() else { continue };
            // muted (in the volume mixer) silences the capture too: unmute while we play, mute again after
            let Ok(muted) = v.GetMute().map(|b| b.as_bool()) else { continue };
            if cur > V_LOW * 1.5 || muted {
                if self.saved.is_none() {
                    // never lower without the recovery file: no lock now, try again at the next tick
                    let Some(_lock) = FileLock::take() else { return };
                    let keep = cur;
                    // no file = nothing could put the volume back after the game exits: then do not lower at all
                    if let Err(e) = std::fs::write(vol_file(), saved_line(keep, muted)) {
                        if !WRITE_WARNED.swap(true, Ordering::Relaxed) { log(&format!("inject: cannot write the volume file ({e}); Spotify is not lowered")); }
                        return;
                    }
                    self.saved = Some((keep, muted));
                    spawn_guard();
                }
            }
            if cur > V_LOW * 1.5 || muted {
                if v.SetMasterVolume(V_LOW, std::ptr::null()).is_err() { continue; }
                changed = true;
            }
            if muted && v.SetMute(false, std::ptr::null()).is_ok() { changed = true; }
        }
        if changed {
            let hold = if playing { HOLD } else { HOLD_PAUSED };
            HOLD_UNTIL.store((crate::beat::now_s() + hold.as_secs_f64()).to_bits(), Ordering::SeqCst);
            log(&format!("inject: Spotify lowered to {V_LOW} (was {:.2}); its audio goes through the game", self.saved.map_or(1.0, |s| s.0)));
            VOL_EVENT.store(1, Ordering::Relaxed);
            VOL_GEN.fetch_add(1, Ordering::Relaxed);
        }
        COMP.store((1.0 / V_LOW).to_bits(), Ordering::SeqCst);
        if !FEED.swap(true, Ordering::SeqCst) { log("inject: feeding on"); }
    }

    fn restore_now(&mut self) {
        FEED.store(false, Ordering::SeqCst);
        COMP.store(1f32.to_bits(), Ordering::SeqCst);
        let (v, muted) = self.saved.unwrap_or((1.0, false));
        let sess = unsafe { spotify_sessions() };
        let lock = FileLock::take();
        // Spotify closed (or no session yet): Windows keeps the low volume for it. Or a call failed, or no lock. Either
        // way: keep the file and try again in 5 s
        if lock.is_none() || sess.is_empty() || !unsafe { put_back(&sess, v, muted) } {
            self.restore_due = Some(Instant::now() + Duration::from_secs(5));
            return;
        }
        self.saved = None;
        let _ = std::fs::remove_file(vol_file());
        drop(lock);
        self.restore_due = None;
        log(&format!("inject: Spotify volume back to {v:.2}{} ({} sessions)", if muted { ", muted" } else { "" }, sess.len()));
        VOL_EVENT.store(2, Ordering::Relaxed);
        VOL_GEN.fetch_add(1, Ordering::Relaxed);
    }

    /// Link thread exit (unload): put the volume back now.
    pub fn shutdown(&mut self) {
        FEED.store(false, Ordering::SeqCst);
        if self.saved.is_some() { self.restore_now(); }
    }
}

impl Drop for SpotifyVolume {
    /// A panic in the link thread (lib.rs log_panics) unwinds past link.rs's shutdown(): put the volume back here, or
    /// Spotify stays at -80 dB until the game exits and the exit guard does it. COM is still up on the thread then.
    /// A failed put-back (Spotify between sessions, an audio device change, the file lock busy) is normally tried
    /// again by the next link tick; none comes now, so it is tried here a few more times first.
    fn drop(&mut self) {
        if !std::thread::panicking() { return; }
        self.shutdown();
        for _ in 0..4 {
            if self.saved.is_none() { return; }
            std::thread::sleep(Duration::from_secs(1));
            self.restore_now();
        }
        if self.saved.is_some() { log("inject: Spotify volume not put back; the exit guard does it when the game exits"); }
    }
}

/// A named mutex shared by the game and every guard, held around each read, write and delete of the volume file
/// (and a guard's restore), so no one sees a half-written file or restores between another's check and write.
/// None after 3 s or on an error: the caller skips the file step and tries again later (a timeout is no ownership).
struct FileLock(windows_sys::Win32::Foundation::HANDLE);
impl FileLock {
    fn take() -> Option<FileLock> {
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        let name: Vec<u16> = "Local\\vi_radio_volume_file".encode_utf16().chain(Some(0)).collect();
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if h.is_null() { return None; }
            match WaitForSingleObject(h, 3000) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Some(FileLock(h)),
                _ => { CloseHandle(h); None }
            }
        }
    }
}
impl Drop for FileLock {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::System::Threading::ReleaseMutex(self.0); windows_sys::Win32::Foundation::CloseHandle(self.0); }
    }
}

/// The volume file: "<volume>[ muted] pid=<game pid>" ("muted": Spotify was muted in the volume mixer before we
/// unmuted it; pid: the game that owns the file, so the guard of an older game leaves a newer game's file alone).
/// Files without a pid (older builds) are read too.
fn saved_line(v: f32, muted: bool) -> String {
    format!("{v}{} pid={}", if muted { " muted" } else { "" }, std::process::id())
}
fn saved_owner(t: &str) -> Option<u32> {
    t.split_whitespace().find_map(|x| x.strip_prefix("pid=")).and_then(|x| x.parse().ok())
}
fn parse_saved(t: &str) -> (f32, bool) {
    let mut it = t.split_whitespace();
    let v = it.next().and_then(|x| x.parse::<f32>().ok()).filter(|v| *v >= 0.0 && *v <= 1.0).unwrap_or(1.0);
    (v, it.next() == Some("muted"))
}

#[cfg(test)]
mod tests {
    use super::{parse_saved, saved_owner};

    fn shelf_gain(db: f32, hz: f64) -> f32 {
        let mut f = super::LowShelf::new(db, 120.0);
        let mut input = 0.0f64;
        let mut output = 0.0f64;
        for n in 0..12000 {
            let x = (2.0 * std::f64::consts::PI * hz * n as f64 / super::SR).sin() as f32;
            let y = f.process(x);
            if n >= 4000 { input += (x as f64).powi(2); output += (y as f64).powi(2); }
        }
        (output / input).sqrt() as f32
    }

    #[test]
    fn bass_shelf_boosts_lows_without_boosting_highs() {
        let low = shelf_gain(12.0, 50.0);
        let mid = shelf_gain(12.0, 1000.0);
        assert!(low > 3.0, "50 Hz +12 dB shelf gain was only {low:.3}x");
        assert!((mid - 1.0).abs() < 0.08, "1 kHz should stay near unity at +12 dB, got {mid:.3}x");
        assert!(shelf_gain(0.0, 50.0).abs() < 1.001);
        let mut bypass = super::LowShelf::BYPASS;
        assert_eq!((bypass.process(0.25), bypass.process(-1.5)), (0.25, -1.5));
    }

    #[test]
    fn bass_routes_and_limits_are_independent() {
        use std::sync::atomic::Ordering;
        unsafe {
            assert_eq!(super::vi_inject_bass_car(&100), 0);
            assert_eq!(super::f(&super::BASS_CAR_DB), 10.0);
            assert_eq!(super::f(&super::BASS_EARBUDS_DB), 0.0);
            assert_eq!(super::vi_inject_bass_earbuds(&60), 0);
            assert_eq!(super::f(&super::BASS_EARBUDS_DB), 6.0);
            assert_eq!(super::vi_inject_bass_car(&999), 0);
            assert_eq!(super::f(&super::BASS_CAR_DB), 12.0, "maximum +12 dB");
            assert_eq!(super::vi_inject_bass_earbuds(&0), 0);
            assert_eq!(super::BASS_EARBUDS_DB.load(Ordering::SeqCst), 0);
            assert_eq!(super::vi_inject_bass_car(std::ptr::null()), 1);
        }
        let mut eq = super::BassEq::new();
        eq.set(0.0);
        assert_eq!(eq.gain_db, 0.0);
        assert_eq!(eq.channels[0].process(0.3), 0.3);
    }

    fn measured_true_peak(samples: &[f32]) -> f32 {
        let mut detector = super::TruePeakDetector::new();
        let mut peak = 0.0f32;
        for &x in samples { peak = peak.max(detector.push(x, x)); }
        for _ in 0..super::TP_TAPS + 8 { peak = peak.max(detector.push(0.0, 0.0)); } // flush detector history
        peak
    }
    fn party_safe_peak_bound() -> f32 { super::PARTY_TRUE_PEAK_CEILING + 0.02 } // 0.89 measured, below full scale
    fn ordinary_safe_peak_bound() -> f32 { super::ORDINARY_TRUE_PEAK_CEILING + 0.02 } // 0.96 measured, below full scale

    #[test]
    fn crossover_is_linear_phase_complementary_and_band_limited() {
        let c = super::lowpass_coefficients();
        for i in 0..super::XOVER_TAPS { assert!((c[i] - c[super::XOVER_TAPS - 1 - i]).abs() < 1e-7); }
        let sum: f32 = c.iter().sum();
        assert!((sum - 1.0).abs() < 1e-5);
        let mut split = super::BandSplit::new();
        let input: Vec<f32> = (0..4096).map(|i| {
            let t = i as f32 / super::SR as f32;
            0.5 * (2.0 * std::f32::consts::PI * 70.0 * t).sin()
                + 0.25 * (2.0 * std::f32::consts::PI * 5200.0 * t).sin()
        }).collect();
        let (mut low_hz100, mut high_hz100, mut low_hz5000, mut high_hz5000) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for (i, &x) in input.iter().enumerate() {
            let (low_l, _, high_l, _) = split.process(x, -x);
            if i >= super::XOVER_TAPS {
                let expected = input[i - super::XOVER_TAPS / 2];
                assert!((low_l + high_l - expected).abs() < 2e-5, "split+high must reproduce delayed input at {i}");
            }
        }
        for hz in [100.0f32, 5000.0] {
            let mut test_split = super::BandSplit::new();
            for i in 0..4096 {
                let x = (2.0 * std::f32::consts::PI * hz * i as f32 / super::SR as f32).sin();
                let (low, _, high, _) = test_split.process(x, x);
                if i >= 1024 {
                    if hz < 200.0 { low_hz100 += (low as f64).powi(2); high_hz100 += (high as f64).powi(2); }
                    else { low_hz5000 += (low as f64).powi(2); high_hz5000 += (high as f64).powi(2); }
                }
            }
        }
        assert!(low_hz100 > high_hz100 * 100.0, "100 Hz belongs to the low band");
        assert!(high_hz5000 > low_hz5000 * 100.0, "5 kHz belongs to the unchanged high band");
    }

    #[test]
    fn fast_low_band_limiter_delays_high_equally_and_recovers_quickly() {
        let mut limiter = super::LowBandPeakLimiter::new();
        let mut low_after_transient = 0.0f32;
        let mut minimum_gain = 1.0f32;
        let high_values: Vec<f32> = (0..48_000).map(|i| {
            0.3f32 * (2.0 * std::f32::consts::PI * 3200.0 * i as f32 / super::SR as f32).sin()
        }).collect();
        for i in 0..48_000 {
            let t = i as f32 / super::SR as f32;
            let low = if i < 4_800 { 2.0 * (2.0 * std::f32::consts::PI * 70.0 * t).sin() } else { 0.0 };
            let high = high_values[i];
            let (limited, limited_r, delayed_high, delayed_high_r) = limiter.process(low, -low, high, high * 0.5);
            minimum_gain = minimum_gain.min(limiter.gain);
            let expected_high = if i >= super::LOW_LOOKAHEAD { high_values[i - super::LOW_LOOKAHEAD] } else { 0.0 };
            assert!((delayed_high - expected_high).abs() < 1e-6, "high path has exactly the same 96-sample delay");
            assert_eq!(delayed_high_r, delayed_high * 0.5);
            // The signed bound is for the ACTUAL aligned pair emitted now, not the undelayed input pair.
            assert!((limited + delayed_high).abs() <= super::LOW_MIX_CEILING + 0.00002);
            assert!((limited_r + delayed_high_r).abs() <= super::LOW_MIX_CEILING + 0.00002);
            if i > 4_900 { low_after_transient = low_after_transient.max(limited.abs()); }
        }
        assert!(low_after_transient < 1e-4, "low gain recovers after the transient");
        assert!(limiter.gain > 0.99, "gain must not stay held down: {}", limiter.gain);
        eprintln!("audio-test fast low band: min gain {minimum_gain:.4}, gain after transient {:.4}", limiter.gain);
    }

    #[test]
    fn signed_headroom_bounds_allow_only_mathematically_safe_gains() {
        let c = 0.92f32;
        // Opposite signs may cancel: +1 low and -0.3 high allow full low gain; the old |high| rule allowed only 0.62.
        let (lo, hi) = super::low_gain_bounds(1.0, 0.0, -0.3, 0.0, c);
        assert!(lo <= 1.0 && hi >= 0.999, "opposite-sign cancellation must be credited, got [{lo}, {hi}]");
        // Same sign: reducing gain must be sufficient. Verify both channels over a grid, including negative lows.
        for &low_l in &[-1.5f32, -0.8, -0.1, 0.0, 0.1, 0.8, 1.5] {
            for &low_r in &[-1.0f32, 0.0, 1.0] {
                for &high_l in &[-0.8f32, -0.2, 0.0, 0.2, 0.8] {
                    for &high_r in &[-0.5f32, 0.0, 0.5] {
                        let (lo, hi) = super::low_gain_bounds(low_l, low_r, high_l, high_r, c);
                        assert!((0.0..=1.0).contains(&lo) && (0.0..=1.0).contains(&hi) && lo <= hi);
                        for g in [lo, hi, (lo + hi) * 0.5] {
                            if low_l.abs() > 1e-9 || low_r.abs() > 1e-9 {
                                // If either channel cannot fit at this gain, high alone is over: final guard owns that.
                                let fits_l = low_l.abs() < 1e-9 || (g * low_l + high_l).abs() <= c + 1e-5 || high_l.abs() > c;
                                let fits_r = low_r.abs() < 1e-9 || (g * low_r + high_r).abs() <= c + 1e-5 || high_r.abs() > c;
                                assert!(fits_l && fits_r, "bounds [{lo},{hi}] g={g} channels ({low_l},{high_l}) ({low_r},{high_r})");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn slow_bass_compressor_has_musical_envelope_and_auto_makeup() {
        let mut comp = super::LowBandCompressor::new();
        let mut raw_min = 1.0f32;
        let mut effective_at_min = 1.0f32;
        let mut final_power = 0.0f64;
        let mut input_power = 0.0f64;
        for i in 0..48_000 {
            let t = i as f32 / super::SR as f32;
            let low = if i < 9_600 { 2.0 * (2.0 * std::f32::consts::PI * 70.0 * t).sin() } else { 0.0 };
            let (out, _) = comp.process(low, -low, 1.0);
            if i > 4 && i < 9_600 { final_power += (out as f64).powi(2); input_power += (low as f64).powi(2); }
            if i > 200 && i < 9_600 && comp.gain < raw_min {
                    raw_min = comp.gain;
                    effective_at_min = comp.gain.powf(1.0 - super::LOW_COMP_AUTO_MAKEUP);
            }
        }
        assert!(raw_min < 0.8, "slow compressor must reduce sustained drive: min raw gain {raw_min}");
        assert!(effective_at_min > raw_min, "auto makeup must return part of its own reduction at the same sample");
        assert!(final_power < input_power * 0.75, "sustain is managed, transient is not simply amplified forever");
        assert!(comp.gain > 0.99, "slow gain recovers in silence: {}", comp.gain);
        eprintln!("audio-test slow compressor: min raw gain {raw_min:.4}, effective gain {effective_at_min:.4}, recovered {:.4}", comp.gain);
    }

    #[test]
    fn ordinary_bass_hits_are_handled_in_the_low_band_not_by_the_final_guard() {
        let mut eq = super::BassEq::new();
        eq.set(12.0);
        let mut split = super::BandSplit::new();
        let mut slow = super::LowBandCompressor::new();
        let mut low = super::LowBandPeakLimiter::new();
        let mut safety = super::TruePeakLimiter::safety();
        let (mut min_slow_gain, mut min_low_gain, mut min_safety_gain) = (1.0f32, 1.0f32, 1.0f32);
        let mut max_product_error = 0.0f32;
        for i in 0..112_000 { // ends 280 ms after the last 250 ms hit, in a quiet gap
            let t = i as f32 / super::SR as f32;
            let hit = (t % 0.6) < 0.25; // two 250 ms bass hits and their decay/recovery over two seconds
            let bass = if hit { 0.55 } else { 0.06 } * (2.0 * std::f32::consts::PI * 65.0 * t).sin();
            let highs = 0.11 * (2.0 * std::f32::consts::PI * 2200.0 * t).sin()
                + 0.05 * (2.0 * std::f32::consts::PI * 6100.0 * t + 0.4).sin();
            let (mut left, mut right) = (bass + highs, -bass + highs * 0.7);
            left = eq.channels[0].process(left);
            right = eq.channels[1].process(right);
            let (low_l, low_r, high_l, high_r) = split.process(left, right);
            let (slow_l, slow_r) = slow.process(low_l, low_r, 1.0);
            let (limited_l, limited_r, high_l, high_r) = low.process(slow_l, slow_r, high_l, high_r);
            let bound_error = ((limited_l + high_l).abs() - super::LOW_MIX_CEILING).max(0.0)
                .max((limited_r + high_r).abs() - super::LOW_MIX_CEILING);
            max_product_error = max_product_error.max(bound_error);
            let _ = safety.process(limited_l + high_l, limited_r + high_r);
            if i > 1_024 { // ignore filter start-up and detector warm-up
                min_slow_gain = min_slow_gain.min(slow.gain);
                min_low_gain = min_low_gain.min(low.gain);
                min_safety_gain = min_safety_gain.min(safety.gain);
            }
        }
        assert!(min_slow_gain < 0.8, "slow bass level control should engage: minimum gain {min_slow_gain}");
        assert!(min_low_gain < 0.95, "fast peak stage should also catch at least the largest transient: {min_low_gain}");
        assert!(min_safety_gain > 0.95, "final broadband guard must not heavily duck for ordinary bass hits: minimum gain {min_safety_gain}");
        assert!(max_product_error <= 0.00003, "aligned limited low + delayed high exceeded its sample bound by {max_product_error}");
        assert!(slow.gain > 0.90, "slow gain should recover after hits: {}", slow.gain);
        assert!(low.gain > 0.999, "low-band gain should recover after the hits: {}", low.gain);
        assert!(safety.gain > 0.999, "final guard should remain untouched after recovery: {}", safety.gain);
        eprintln!("audio-test ordinary bass hits: slow min {min_slow_gain:.4}, fast min {min_low_gain:.4}, final safety min {min_safety_gain:.4}, bound error {max_product_error:.6}");
    }

    fn deterministic_bass_mix() -> Vec<f32> {
        let n = super::SR as usize * 8;
        let mut x = vec![0.0f32; n];
        let notes = [(0.25f32, 82.4f32), (0.75, 73.4), (1.25, 82.4), (1.75, 110.0), (2.75, 73.4), (3.25, 82.4),
                     (3.75, 110.0), (4.25, 82.4), (4.75, 73.4), (5.25, 110.0), (5.75, 82.4), (6.75, 73.4), (7.25, 82.4)];
        for (i, sample_slot) in x.iter_mut().enumerate() {
            let t = i as f32 / super::SR as f32;
            let mut sample = 0.15 * (2.0 * std::f32::consts::PI * 55.0 * t).sin()
                + 0.075 * (2.0 * std::f32::consts::PI * 110.0 * t + 0.3).sin();
            for &(start, hz) in &notes {
                let u = t - start;
                if (0.0..0.36).contains(&u) {
                    let env = (1.0 - (-u / 0.008).exp()) * (-u / 0.16).exp();
                    sample += 0.18 * env * (2.0 * std::f32::consts::PI * hz * u).sin();
                }
            }
            let mut beat = 0;
            while beat < 16 {
                let u = t - beat as f32 * 0.5;
                if (0.0..0.4).contains(&u) {
                    let phase = 48.0 * u + (55.0 / 30.0) * (1.0 - (-30.0 * u).exp());
                    sample += 0.58 * (-u * 10.0).exp() * (2.0 * std::f32::consts::PI * phase).sin();
                }
                beat += 1;
            }
            let shape = 0.7 + 0.3 * (2.0 * std::f32::consts::PI * 0.5 * t).sin().powi(2);
            sample += shape * (0.035 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
                + 0.03 * (2.0 * std::f32::consts::PI * 880.0 * t + 0.4).sin()
                + 0.022 * (2.0 * std::f32::consts::PI * 1760.0 * t + 0.7).sin()
                + 0.012 * (2.0 * std::f32::consts::PI * 4200.0 * t).sin());
            *sample_slot = sample;
        }
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        for v in &mut x { *v *= 0.89 / peak; }
        x
    }

    fn median_db(mut values: Vec<f32>) -> f32 {
        values.sort_by(|a, b| a.partial_cmp(b).unwrap());
        values[values.len() / 2]
    }

    #[test]
    fn production_bass_balance_measurements_across_station_and_bass_settings() {
        let materials = party_materials();
        let raw = &materials.iter().find(|(name, _)| *name == "bass-heavy").unwrap().1;
        let cases = [(0u32, 12.0f32), (3, 12.0), (6, 12.0), (9, 12.0), (9, 0.0)];
        let mut flat = None; let mut boosted = None;
        for (station_db, bass_db) in cases {
            let stats = measure_ordinary(raw, station_db as f32, bass_db);
            print_loudness_row(&format!("ordinary st+{station_db} bass+{bass_db:.0}"), stats);
            assert!(stats.true_peak <= ordinary_safe_peak_bound());
            if station_db == 9 && bass_db == 12.0 { boosted = Some(stats); }
            if station_db == 9 && bass_db == 0.0 { flat = Some(stats); }
        }
        let flat = flat.unwrap(); let boosted = boosted.unwrap();
        assert!(boosted.sub_db > flat.sub_db + 1.0, "bass boost must raise sub-bass: {:.2} -> {:.2}", flat.sub_db, boosted.sub_db);
        assert!(boosted.bass_db > flat.bass_db + 1.0, "bass boost must raise 60-150 Hz: {:.2} -> {:.2}", flat.bass_db, boosted.bass_db);
        assert!(boosted.low_rms_db > flat.low_rms_db + 1.0, "bass boost must raise measured low-band energy: {:.2} -> {:.2}", flat.low_rms_db, boosted.low_rms_db);
    }

    #[test]
    fn oversampled_detection_sees_peaks_between_stored_samples() {
        // fs/4 sine at 45 degrees: every stored sample is +/-0.7071, but it peaks at 1.0 between samples.
        let signal: Vec<f32> = (0..64).map(|i| ((i as f32 + 0.5) * std::f32::consts::FRAC_PI_2).sin()).collect();
        let sample_peak = signal.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let detected = measured_true_peak(&signal);
        assert!((sample_peak - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.001);
        assert!(detected > 0.98 && detected <= 1.02, "oversampling found peak {detected} above sample peak {sample_peak}");
    }

    fn run_party_chain(raw: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let mut split = super::PartyBandSplit::new();
        let mut low = super::TruePeakLimiter::party_low();
        let mut high = super::TruePeakLimiter::party_high();
        let mut guard = super::TruePeakLimiter::party();
        raw.iter().map(|&(l0, r0)| {
            let l = super::station_gain(l0, true); let r = super::station_gain(r0, true);
            let (low_l, low_r, high_l, high_r) = split.process(l / super::PARTY_BOOST, r / super::PARTY_BOOST);
            let (ll, lr) = low.process(low_l, low_r);
            let (hl, hr) = high.process(high_l * super::PARTY_HIGH_MAKEUP, high_r * super::PARTY_HIGH_MAKEUP);
            guard.process(ll * super::PARTY_LOW_MIX + hl, lr * super::PARTY_LOW_MIX + hr)
        }).collect()
    }

    #[test]
    fn party_mode_is_outside_car_only_and_true_peak_limited() {
        use std::sync::atomic::Ordering;
        unsafe {
            assert_eq!(super::vi_inject_party_mode(std::ptr::null()), 1);
            let off = 0u64;
            assert_eq!(super::vi_inject_party_mode(&off), 0);
            assert!(!super::PARTY_MODE.load(Ordering::SeqCst));
            let on = 1u64;
            assert_eq!(super::vi_inject_party_mode(&on), 0);
            assert!(super::PARTY_MODE.load(Ordering::SeqCst));
            assert_eq!(super::vi_inject_party_mode(&on), 0, "repeating the setting is harmless");
            assert_eq!(super::vi_inject_party_mode(&off), 0);
            assert!(!super::PARTY_MODE.load(Ordering::SeqCst));
        }
        assert!(super::party_active(false, true), "the outside-car audio path gets Party mode");
        assert!(!super::party_active(true, true), "inside-car audio is unchanged by Party mode");
        assert!(!super::party_active(false, false), "Party mode off is bypassed");
        assert_eq!(super::station_gain(1.0, false), 1.0);
        assert!((20.0 * super::station_gain(1.0, true).log10() - 50.0).abs() < 0.001, "experimental +50 dB input drive");
        assert!(!super::output_limit_active(1.0, false), "Normal + Off keeps its original bypass");
        assert!(super::output_limit_active(1.001, false));
        assert!(super::output_limit_active(1.0, true));

        // Inter-sample stress: samples are only 0.64, but the constructed waveform peaks near 0.905. Party drive is huge.
        let mut stress = Vec::new();
        for i in 0..48_000 {
            let x = 0.64f32 * (std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin();
            stress.push((x, -x));
        }
        let out = run_party_chain(&stress);
        for &(l, r) in &out { assert!(l.abs() <= super::PARTY_TRUE_PEAK_CEILING + 0.001 && r.abs() <= super::PARTY_TRUE_PEAK_CEILING + 0.001); }
        let tp = measured_true_peak_stereo(&out);
        eprintln!("audio-test party intersample: measured output true peak {tp:.4}, target ceiling {:.2}", super::PARTY_TRUE_PEAK_CEILING);
        assert!(tp <= party_safe_peak_bound(), "Party output true peak {tp} exceeded safe bound");
        // Party remains louder on dense material, but with restrained time constants rather than waveform-rate gain riding.
        let freqs = [73.4f32, 110.0, 146.8, 220.0, 293.7, 440.0, 587.3, 880.0, 1318.5, 1760.0, 3520.0, 7040.0];
        let mut dense = Vec::with_capacity(48_000);
        for i in 0..48_000 {
            let t = i as f32 / super::SR as f32;
            let mut x = 0.0f32;
            for (j, f) in freqs.iter().enumerate() { x += (2.0 * std::f32::consts::PI * (*f) * t + j as f32 * 1.3).sin(); }
            dense.push(2.0 * x / freqs.len() as f32);
        }
        let peak = dense.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        for x in &mut dense { *x *= super::PARTY_TRUE_PEAK_CEILING / peak; }
        let dense_antiphase: Vec<(f32, f32)> = dense.iter().map(|&x| (x, -x)).collect();
        let output = run_party_chain(&dense_antiphase);
        for &(l, r) in &output { assert!(l.abs() <= super::PARTY_TRUE_PEAK_CEILING + 0.001 && r.abs() <= super::PARTY_TRUE_PEAK_CEILING + 0.001); }
        let input_power: f64 = dense.iter().map(|x| (*x as f64).powi(2)).sum();
        let output_power: f64 = output.iter().map(|&(l, r)| ((l as f64).powi(2) + (r as f64).powi(2)) * 0.5).sum();
        let gain_db = 10.0 * (output_power / input_power).log10();
        assert!(gain_db > -2.0, "Party mode must not collapse the signal: got {gain_db:+.2} dB");
        let out_tp = measured_true_peak_stereo(&output);
        assert!(out_tp <= party_safe_peak_bound(), "dense Party output true peak {out_tp} exceeded safe bound");
        eprintln!("audio-test party dense: loudness gain {gain_db:+.2} dB, measured output true peak {out_tp:.4}");
    }

    fn measured_true_peak_stereo(samples: &[(f32, f32)]) -> f32 {
        let mut detector = super::TruePeakDetector::new();
        let mut peak = 0.0f32;
        for &(l, r) in samples { peak = peak.max(detector.push(l, r)); }
        for _ in 0..super::TP_TAPS + 8 { peak = peak.max(detector.push(0.0, 0.0)); }
        peak
    }

    fn normalized_stereo(mut samples: Vec<(f32, f32)>, ceiling: f32) -> Vec<(f32, f32)> {
        let peak = samples.iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()));
        for (l, r) in &mut samples { *l *= ceiling / peak; *r *= ceiling / peak; }
        samples
    }

    fn party_materials() -> Vec<(&'static str, Vec<(f32, f32)>)> {
        let n = super::SR as usize * 8;
        let bass = deterministic_bass_mix();
        let bass_stereo = bass.iter().map(|&v| (v, v)).collect();
        let mut transients = Vec::with_capacity(n);
        let mut dense = Vec::with_capacity(n);
        let mut dynamic = Vec::with_capacity(n);
        let mut quiet_spikes = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f32 / super::SR as f32;
            // Strong isolated clicks/kicks over a quiet tonal bed.
            let mut tl = 0.018 * (2.0 * std::f32::consts::PI * 220.0 * t).sin()
                + 0.012 * (2.0 * std::f32::consts::PI * 550.0 * t).sin();
            let mut tr = 0.018 * (2.0 * std::f32::consts::PI * 220.0 * t + 0.4).sin()
                + 0.012 * (2.0 * std::f32::consts::PI * 660.0 * t).sin();
            let phase_hit = t % 0.5;
            if phase_hit < 0.16 {
                let env = (-phase_hit * 38.0).exp();
                tl += env * (0.58 * (2.0 * std::f32::consts::PI * 72.0 * phase_hit).sin()
                    + 0.22 * (2.0 * std::f32::consts::PI * 2400.0 * phase_hit).sin()
                    + 0.12 * (2.0 * std::f32::consts::PI * 6200.0 * phase_hit + 0.6).sin());
                tr += env * (0.56 * (2.0 * std::f32::consts::PI * 69.0 * phase_hit).sin()
                    + 0.21 * (2.0 * std::f32::consts::PI * 2700.0 * phase_hit).sin()
                    + 0.12 * (2.0 * std::f32::consts::PI * 5900.0 * phase_hit + 0.2).sin());
            }
            transients.push((tl, tr));
            // Dense multisine: low crest, sustained bass, mids and highs.
            let freqs = [55.0f32, 82.4, 110.0, 164.8, 220.0, 330.0, 440.0, 660.0, 880.0, 1760.0, 3520.0, 7040.0, 10560.0];
            let mut dl = 0.0f32; let mut dr = 0.0f32;
            for (j, f) in freqs.iter().enumerate() {
                let phase = 2.0 * std::f32::consts::PI * (*f) * t + j as f32 * 1.37;
                let amp = if *f <= 110.0 { 1.25 } else if *f <= 660.0 { 0.9 } else { 0.62 };
                dl += amp * phase.sin();
                dr += amp * (phase + 0.08 * (j as f32 + 1.0)).sin();
            }
            dense.push((dl, dr));
            // Deliberately changing musical intensity: loud passages, a quiet bridge, then loud again.
            let envelope = if t < 1.0 { 1.0 } else if t < 1.18 { 1.0 - 0.88 * ((t - 1.0) / 0.18) } else if t < 2.8 { 0.12 }
                else if t < 2.98 { 0.12 + 0.76 * ((t - 2.8) / 0.18) } else if t < 4.0 { 0.88 } else if t < 4.18 { 0.88 - 0.80 * ((t - 4.0) / 0.18) }
                else if t < 5.8 { 0.08 } else if t < 5.98 { 0.08 + 0.74 * ((t - 5.8) / 0.18) } else { 0.82 };
            let mut vl = 0.0f32; let mut vr = 0.0f32;
            for (j, f) in [65.0f32, 130.0, 196.0, 392.0, 784.0, 1568.0, 3136.0].iter().enumerate() {
                let ph = 2.0 * std::f32::consts::PI * (*f) * t + j as f32 * 0.91;
                vl += ph.sin(); vr += (ph + 0.17 * (j as f32 + 1.0)).sin();
            }
            dynamic.push((vl * envelope, vr * envelope));
            // Quiet sustained music with loud, brief peaks once a second.
            let mut ql = 0.04 * (2.0 * std::f32::consts::PI * 110.0 * t).sin()
                + 0.024 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
                + 0.012 * (2.0 * std::f32::consts::PI * 1760.0 * t).sin();
            let mut qr = 0.04 * (2.0 * std::f32::consts::PI * 110.0 * t + 0.25).sin()
                + 0.024 * (2.0 * std::f32::consts::PI * 466.0 * t).sin()
                + 0.012 * (2.0 * std::f32::consts::PI * 1860.0 * t).sin();
            let u = (t - 0.55) % 1.0;
            if t >= 0.55 && u < 0.12 {
                let env = (-u * 45.0).exp();
                ql += env * (0.65 * (2.0 * std::f32::consts::PI * 250.0 * u).sin()
                    + 0.28 * (2.0 * std::f32::consts::PI * 3000.0 * u).sin());
                qr += env * (0.63 * (2.0 * std::f32::consts::PI * 255.0 * u).sin()
                    + 0.27 * (2.0 * std::f32::consts::PI * 3400.0 * u).sin());
            }
            quiet_spikes.push((ql, qr));
        }
        vec![("bass-heavy", normalized_stereo(bass_stereo, 0.86)), ("transient-peaks", normalized_stereo(transients, 0.86)),
             ("dense", normalized_stereo(dense, 0.86)), ("dynamic-variation", normalized_stereo(dynamic, 0.86)),
             ("quiet-with-spikes", normalized_stereo(quiet_spikes, 0.86))]
    }

    #[derive(Clone, Copy)]
    struct LoudnessStats {
        lufs: f64, rms_db: f64, peak: f32, true_peak: f32, mean_reduction_db: f64, max_reduction_db: f64,
        active_pct: f64, window_range_db: f64, crest_db: f64, sub_db: f64, bass_db: f64, upper_bass_db: f64,
        low_rms_db: f64, low_crest_db: f64, low_window_range_db: f64, short_lufs_mean: f64, short_lufs_range: f64,
    }

    #[derive(Clone, Copy)]
    struct AnalysisBiquad { b0: f64, b1: f64, b2: f64, a1: f64, a2: f64, z1: f64, z2: f64 }
    impl AnalysisBiquad {
        // RBJ constant-peak bandpass, second order. Used only for offline measurement, never for audio playback.
        fn bandpass(center_hz: f64, bandwidth_hz: f64) -> Self {
            let w0 = 2.0 * std::f64::consts::PI * center_hz / super::SR;
            let alpha = w0.sin() / (2.0 * center_hz / bandwidth_hz);
            let a0 = 1.0 + alpha;
            Self { b0: alpha / a0, b1: 0.0, b2: -alpha / a0, a1: -2.0 * w0.cos() / a0,
                   a2: (1.0 - alpha) / a0, z1: 0.0, z2: 0.0 }
        }
        #[inline]
        fn run(&mut self, x: f64) -> f64 {
            let y = self.b0 * x + self.z1;
            self.z1 = self.b1 * x - self.a1 * y + self.z2;
            self.z2 = self.b2 * x - self.a2 * y;
            y
        }
    }

    #[derive(Clone)]
    struct EnergyMeter {
        bands: [(AnalysisBiquad, AnalysisBiquad); 3],
        band_power: [f64; 3],
        total_power: f64,
        frames: usize,
    }
    impl EnergyMeter {
        fn new() -> Self {
            Self { bands: [
                (AnalysisBiquad::bandpass(34.641, 40.0), AnalysisBiquad::bandpass(34.641, 40.0)),
                (AnalysisBiquad::bandpass(94.868, 90.0), AnalysisBiquad::bandpass(94.868, 90.0)),
                (AnalysisBiquad::bandpass(204.939, 130.0), AnalysisBiquad::bandpass(204.939, 130.0)),
            ], band_power: [0.0; 3], total_power: 0.0, frames: 0 }
        }
        fn push(&mut self, l: f32, r: f32) {
            for (i, (fl, fr)) in self.bands.iter_mut().enumerate() {
                let a = fl.run(l as f64); let b = fr.run(r as f64);
                self.band_power[i] += a * a + b * b;
            }
            self.total_power += 0.5 * ((l as f64).powi(2) + (r as f64).powi(2));
            self.frames += 1;
        }
        fn rms_db(&self) -> f64 { 10.0 * (self.total_power / self.frames as f64).log10() }
        fn band_db(&self) -> [f64; 3] {
            let n = 2.0 * self.frames as f64;
            [10.0 * (self.band_power[0] / n).log10(), 10.0 * (self.band_power[1] / n).log10(), 10.0 * (self.band_power[2] / n).log10()]
        }
        fn print(&self, label: &str) {
            let b = self.band_db();
            let low_power: f64 = self.band_power.iter().sum::<f64>() / (2.0 * self.frames as f64);
            let full = 10.0 * (self.total_power / self.frames as f64).log10();
            eprintln!("audio-stage {label}: full {full:+.2} dBFS | sub {:.2} bass {:.2} upper {:.2} | lowRMS {:+.2} | low-full {:+.2} dB",
                b[0], b[1], b[2], 10.0 * low_power.log10(), 10.0 * low_power.log10() - full);
        }
    }

    fn loudness_stats(output: &[(f32, f32)], start: usize, reductions_db: &[f32]) -> LoudnessStats {
        let used = &output[start..];
        let mut meter = crate::loud::Meter::for_rate(super::SR as u32);
        let interleaved: Vec<f32> = used.iter().flat_map(|&(l, r)| [l, r]).collect();
        meter.push(&interleaved, 1.0);
        let lufs = meter.integrated().expect("test material must exceed the absolute LUFS gate").0;
        let power = used.iter().map(|&(l, r)| (l as f64).powi(2) + (r as f64).powi(2)).sum::<f64>() / (2.0 * used.len() as f64);
        let rms = power.sqrt();
        let peak = used.iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()));
        let reductions = &reductions_db[start..];
        let mean_reduction_db = reductions.iter().map(|&x| x as f64).sum::<f64>() / reductions.len() as f64;
        let max_reduction_db = reductions.iter().fold(0.0f32, |m, &x| m.max(x)) as f64;
        let active_pct = 100.0 * reductions.iter().filter(|&&x| x > 0.1).count() as f64 / reductions.len() as f64;
        // Descriptive 400 ms RMS range, p90-p10. This is not a standardized EBU LRA implementation.
        let win = (0.4 * super::SR) as usize; let hop = (0.1 * super::SR) as usize;
        let mut levels = Vec::new();
        for w in used.windows(win).step_by(hop) {
            let p = w.iter().map(|&(l, r)| (l as f64).powi(2) + (r as f64).powi(2)).sum::<f64>() / (2.0 * win as f64);
            if p > 1e-12 { levels.push(10.0 * p.log10()); }
        }
        levels.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let percentile = |p: f64| levels[((levels.len() - 1) as f64 * p).round() as usize];
        // Dedicated bass analysis: three fixed RBJ bandpasses, identical for every playback chain.
        let mut bands = [
            (AnalysisBiquad::bandpass(34.641, 40.0), AnalysisBiquad::bandpass(34.641, 40.0)),
            (AnalysisBiquad::bandpass(94.868, 90.0), AnalysisBiquad::bandpass(94.868, 90.0)),
            (AnalysisBiquad::bandpass(204.939, 130.0), AnalysisBiquad::bandpass(204.939, 130.0)),
        ];
        let mut band_power = [0.0f64; 3];
        let mut low_power_samples = Vec::with_capacity(used.len());
        let (mut low_power, mut low_peak) = (0.0f64, 0.0f32);
        for &(l, r) in used {
            let (mut ll, mut rr) = (0.0f64, 0.0f64);
            for (i, (fl, fr)) in bands.iter_mut().enumerate() {
                let ol = fl.run(l as f64); let or = fr.run(r as f64);
                band_power[i] += ol * ol + or * or; ll += ol; rr += or;
            }
            let p = 0.5 * (ll * ll + rr * rr);
            low_power += p; low_power_samples.push(p);
            low_peak = low_peak.max(ll.abs() as f32).max(rr.abs() as f32);
        }
        let band_db = |p: f64| 10.0 * (p / (2.0 * used.len() as f64)).log10();
        let low_energy_power = band_power.iter().sum::<f64>() / (2.0 * used.len() as f64);
        let low_rms = low_energy_power.sqrt();
        let low_crest_db = 20.0 * (low_peak as f64 / low_rms).log10();
        let mut low_levels = Vec::new();
        for w in low_power_samples.windows(win).step_by(hop) { low_levels.push(10.0 * (w.iter().sum::<f64>() / win as f64).log10()); }
        low_levels.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let low_percentile = |p: f64| low_levels[((low_levels.len() - 1) as f64 * p).round() as usize];
        // 3-second loudness windows (one-second hop), gated by the same BS.1770 meter as integrated loudness.
        let mut short_lufs = Vec::new();
        for chunk in used.windows((3.0 * super::SR) as usize).step_by(super::SR as usize) {
            let flat: Vec<f32> = chunk.iter().flat_map(|&(l, r)| [l, r]).collect();
            let mut m = crate::loud::Meter::for_rate(super::SR as u32); m.push(&flat, 1.0);
            if let Some((l, _)) = m.integrated() { short_lufs.push(l); }
        }
        let short_mean = short_lufs.iter().sum::<f64>() / short_lufs.len().max(1) as f64;
        let short_range = short_lufs.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            - short_lufs.iter().cloned().fold(f64::INFINITY, f64::min);
        LoudnessStats { lufs, rms_db: 20.0 * rms.log10(), peak, true_peak: measured_true_peak_stereo(used),
            mean_reduction_db, max_reduction_db, active_pct, window_range_db: percentile(0.9) - percentile(0.1),
            crest_db: -(20.0 * rms.log10()) + 20.0 * (peak.max(1e-9) as f64).log10(),
            sub_db: band_db(band_power[0]), bass_db: band_db(band_power[1]), upper_bass_db: band_db(band_power[2]),
            low_rms_db: 20.0 * low_rms.log10(),
            low_crest_db, low_window_range_db: low_percentile(0.9) - low_percentile(0.1), short_lufs_mean: short_mean, short_lufs_range: short_range }
    }

    fn print_loudness_row(label: &str, stats: LoudnessStats) {
        eprintln!("audio-test party-loudness {label}: LUFS {:.2}, RMS {:.2} dBFS, peak {:.3}, TP {:.3}, reduction mean {:.2}/max {:.2} dB active {:.1}%, 400ms RMS range {:.2} dB, peak-to-RMS {:.2} dB",
            stats.lufs, stats.rms_db, stats.peak, stats.true_peak, stats.mean_reduction_db, stats.max_reduction_db, stats.active_pct,
            stats.window_range_db, stats.crest_db);
        eprintln!("audio-test party-bass {label}: sub20-60 {:.2}, bass60-150 {:.2}, upper150-280 {:.2}, low-band RMS {:.2} dBFS, low crest {:.2} dB, low 400ms range {:.2} dB; 3s LUFS windows mean {:.2}, range {:.2} LU",
            stats.sub_db, stats.bass_db, stats.upper_bass_db, stats.low_rms_db, stats.low_crest_db, stats.low_window_range_db,
            stats.short_lufs_mean, stats.short_lufs_range);
    }

    fn measure_ordinary(raw: &[(f32, f32)], station_db: f32, bass_db: f32) -> LoudnessStats {
        let gain = 10f32.powf(station_db / 20.0);
        let mut eq = super::BassEq::new(); eq.set(bass_db);
        let mut split = super::PartyBandSplit::new();
        let mut low = super::TruePeakLimiter::normal_low();
        let mut high = super::TruePeakLimiter::normal_high();
        let mut safety = super::TruePeakLimiter::safety();
        let mut out = Vec::with_capacity(raw.len()); let mut reductions = Vec::with_capacity(raw.len());
        for &(l0, r0) in raw {
            let l = eq.channels[0].process(l0 * gain); let r = eq.channels[1].process(r0 * gain);
            let (low_l, low_r, high_l, high_r) = split.process(l, r);
            let (ll, lr) = low.process(low_l, low_r);
            let (hl, hr) = high.process(high_l, high_r);
            let (out_l, out_r) = safety.process(ll + hl, lr + hr);
            out.push((out_l, out_r));
            reductions.push(-20.0 * safety.gain.max(1e-9).log10());
        }
        loudness_stats(&out, (0.5 * super::SR) as usize, &reductions)
    }

    fn measure_party_existing(raw: &[(f32, f32)], station_db: f32, bass_db: f32) -> LoudnessStats {
        let base_gain = 10f32.powf(station_db / 20.0);
        let gain = super::station_gain(base_gain, true);
        let mut eq = super::BassEq::new(); eq.set(bass_db);
        // The investigation baseline is the installed old Party tuning, kept here for direct comparison.
        let mut limiter = super::TruePeakLimiter::tuned(super::PARTY_LOOKAHEAD, 0.0008, 0.87);
        let mut out = Vec::with_capacity(raw.len()); let mut reductions = Vec::with_capacity(raw.len());
        for &(l0, r0) in raw {
            let mut l = l0 * gain; let mut r = r0 * gain;
            if bass_db > 0.0 { l = eq.channels[0].process(l); r = eq.channels[1].process(r); }
            let (out_l, out_r) = limiter.process(l, r);
            out.push((out_l, out_r)); reductions.push(-20.0 * limiter.gain.max(1e-9).log10());
        }
        loudness_stats(&out, (0.5 * super::SR) as usize, &reductions)
    }

    #[derive(Clone, Copy)]
    struct PartyDynamics { low_mean_db: f64, low_max_db: f64, high_mean_db: f64, high_max_db: f64, guard_mean_db: f64, guard_max_db: f64 }

    fn measure_party_current(raw: &[(f32, f32)], station_db: f32, bass_db: f32) -> (LoudnessStats, PartyDynamics) {
        let base_gain = 10f32.powf(station_db / 20.0);
        let gain = super::station_gain(base_gain, true);
        let mut eq = super::BassEq::new(); eq.set(bass_db);
        let mut split = super::PartyBandSplit::new();
        let mut low_limiter = super::TruePeakLimiter::party_low();
        let mut high_limiter = super::TruePeakLimiter::party_high();
        let mut guard = super::TruePeakLimiter::party();
        let mut out = Vec::with_capacity(raw.len());
        let (mut guard_reductions, mut low_reductions, mut high_reductions) =
            (Vec::with_capacity(raw.len()), Vec::with_capacity(raw.len()), Vec::with_capacity(raw.len()));
        for &(l0, r0) in raw {
            let mut l = l0 * gain; let mut r = r0 * gain;
            if bass_db > 0.0 { l = eq.channels[0].process(l); r = eq.channels[1].process(r); }
            let (low_l, low_r, high_l, high_r) = split.process(l / super::PARTY_BOOST, r / super::PARTY_BOOST);
            let (ll, lr) = low_limiter.process(low_l, low_r);
            let (hl, hr) = high_limiter.process(high_l * super::PARTY_HIGH_MAKEUP, high_r * super::PARTY_HIGH_MAKEUP);
            let (out_l, out_r) = guard.process(ll * super::PARTY_LOW_MIX + hl, lr * super::PARTY_LOW_MIX + hr);
            out.push((out_l, out_r));
            low_reductions.push(-20.0 * low_limiter.gain.max(1e-9).log10());
            high_reductions.push(-20.0 * high_limiter.gain.max(1e-9).log10());
            guard_reductions.push(-20.0 * guard.gain.max(1e-9).log10());
        }
        let start = (0.5 * super::SR) as usize;
        let mean_max = |v: &[f32]| { let v = &v[start..]; (v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64,
            v.iter().fold(0.0f32, |m, &x| m.max(x)) as f64) };
        let (low_mean_db, low_max_db) = mean_max(&low_reductions);
        let (high_mean_db, high_max_db) = mean_max(&high_reductions);
        let (guard_mean_db, guard_max_db) = mean_max(&guard_reductions);
        (loudness_stats(&out, start, &guard_reductions), PartyDynamics { low_mean_db, low_max_db, high_mean_db, high_max_db, guard_mean_db, guard_max_db })
    }

    #[test]
    fn party_loudness_investigation_on_diverse_materials() {
        for (name, raw) in party_materials() {
            let input_power = raw.iter().map(|&(l, r)| (l as f64).powi(2) + (r as f64).powi(2)).sum::<f64>() / (2.0 * raw.len() as f64);
            eprintln!("audio-test party-loudness {name} input: RMS {:.2} dBFS, sample peak {:.3}", 10.0 * input_power.log10(),
                raw.iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs())));
            let ordinary = measure_ordinary(&raw, 9.0, 12.0);
            print_loudness_row(&format!("{name} ordinary-st9-bass12"), ordinary);
            let old = measure_party_existing(&raw, 9.0, 12.0);
            print_loudness_row(&format!("{name} party-old-st9-bass12"), old);
            let (current, dynamics) = measure_party_current(&raw, 9.0, 12.0);
            print_loudness_row(&format!("{name} party-new-st9-bass12"), current);
            eprintln!("audio-test party-loudness {name} dynamics: low mean {:.2}, max {:.2} dB; high mean {:.2}, max {:.2} dB; final guard mean {:.2}, max {:.2} dB",
                dynamics.low_mean_db, dynamics.low_max_db, dynamics.high_mean_db, dynamics.high_max_db, dynamics.guard_mean_db, dynamics.guard_max_db);
            eprintln!("audio-test party-loudness {name} new over old: LUFS {:+.2} LU, RMS {:+.2} dB; over ordinary: LUFS {:+.2} LU, RMS {:+.2} dB",
                current.lufs - old.lufs, current.rms_db - old.rms_db, current.lufs - ordinary.lufs, current.rms_db - ordinary.rms_db);
            assert!(current.true_peak <= old.true_peak.max(super::PARTY_TRUE_PEAK_CEILING + 0.02), "Party output true peak {} exceeded tested bound", current.true_peak);
        }
    }

    fn stage_gain_stats(values: &[f64]) -> (f64, f64) {
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let max = values.iter().cloned().fold(0.0f64, f64::max);
        (mean, max)
    }

    fn trace_normal_bass_stages(raw: &[(f32, f32)], station_db: f32, bass_db: f32, label: &str) {
        let gain = 10f32.powf(station_db / 20.0);
        let mut eq = super::BassEq::new(); eq.set(bass_db);
        let mut split = super::PartyBandSplit::new();
        let mut low = super::TruePeakLimiter::normal_low(); let mut high = super::TruePeakLimiter::normal_high();
        let mut safety = super::TruePeakLimiter::safety();
        let mut m_input = EnergyMeter::new(); let mut m_station = EnergyMeter::new(); let mut m_eq = EnergyMeter::new();
        let mut m_low = EnergyMeter::new(); let mut m_high = EnergyMeter::new(); let mut m_limited_low = EnergyMeter::new();
        let mut m_limited_high = EnergyMeter::new(); let mut m_sum = EnergyMeter::new(); let mut m_safety = EnergyMeter::new();
        let (mut low_red, mut high_red, mut safety_red) = (Vec::new(), Vec::new(), Vec::new());
        let warm = (0.5 * super::SR) as usize;
        for (i, &(l0, r0)) in raw.iter().enumerate() {
            let mut l = l0 * gain; let mut r = r0 * gain;
            if i >= warm { m_input.push(l0, r0); m_station.push(l, r); }
            if bass_db > 0.0 { l = eq.channels[0].process(l); r = eq.channels[1].process(r); }
            if i >= warm { m_eq.push(l, r); }
            let (low_l, low_r, high_l, high_r) = split.process(l, r);
            if i >= warm { m_low.push(low_l, low_r); m_high.push(high_l, high_r); }
            let (ll, lr) = low.process(low_l, low_r);
            let (hl, hr) = high.process(high_l, high_r);
            if i >= warm { m_limited_low.push(ll, lr); m_limited_high.push(hl, hr); m_sum.push(ll + hl, lr + hr); }
            let (ol, or) = safety.process(ll + hl, lr + hr);
            if i >= warm { m_safety.push(ol, or); }
            if i >= warm {
                low_red.push(-20.0 * low.gain.max(1e-9).log10() as f64);
                high_red.push(-20.0 * high.gain.max(1e-9).log10() as f64);
                safety_red.push(-20.0 * safety.gain.max(1e-9).log10() as f64);
            }
        }
        eprintln!("audio-stage === normal in-car: {label}, station +{station_db} dB, bass +{bass_db} dB ===");
        m_input.print("normal input"); m_station.print("after station gain"); m_eq.print("after bass EQ");
        m_low.print("split low band"); m_high.print("split high band"); m_limited_low.print("after low limiter");
        m_limited_high.print("after high limiter"); m_sum.print("after aligned band sum"); m_safety.print("after final safety");
        let (a, b) = stage_gain_stats(&low_red); eprintln!("audio-stage normal low reduction mean {a:.2} max {b:.2} dB");
        let (a, b) = stage_gain_stats(&high_red); eprintln!("audio-stage normal high reduction mean {a:.2} max {b:.2} dB");
        let (a, b) = stage_gain_stats(&safety_red); eprintln!("audio-stage normal final safety reduction mean {a:.2} max {b:.2} dB");
    }

    fn trace_party_bass_stages(raw: &[(f32, f32)], station_db: f32, bass_db: f32, label: &str) {
        let base_gain = 10f32.powf(station_db / 20.0);
        let gain = super::station_gain(base_gain, true);
        let mut eq = super::BassEq::new(); eq.set(bass_db);
        let mut split = super::PartyBandSplit::new();
        let mut low = super::TruePeakLimiter::party_low(); let mut high = super::TruePeakLimiter::party_high();
        let mut guard = super::TruePeakLimiter::party();
        let names = ["party input", "after station gain incl +50 dB", "after bass EQ", "after normalization to station reference",
            "built-in split check: low+high normalized", "split low band normalized", "split high band normalized", "high band after 16x makeup",
            "after low limiter before -8 dB mix", "after high limiter", "after low -8 dB mix plus high limiter", "after final Party guard"];
        let mut meters: Vec<EnergyMeter> = (0..names.len()).map(|_| EnergyMeter::new()).collect();
        let (mut low_red, mut high_red, mut guard_red) = (Vec::new(), Vec::new(), Vec::new());
        let warm = (0.5 * super::SR) as usize;
        for (i, &(l0, r0)) in raw.iter().enumerate() {
            let mut l = l0 * gain; let mut r = r0 * gain;
            let mut push = |idx: usize, a: f32, b: f32| { if i >= warm { meters[idx].push(a, b); } };
            push(0, l0, r0); push(1, l, r);
            if bass_db > 0.0 { l = eq.channels[0].process(l); r = eq.channels[1].process(r); }
            push(2, l, r);
            let (nl, nr) = (l / super::PARTY_BOOST, r / super::PARTY_BOOST); push(3, nl, nr);
            let (low_l, low_r, high_l, high_r) = split.process(nl, nr);
            push(4, low_l + high_l, low_r + high_r); push(5, low_l, low_r); push(6, high_l, high_r);
            let hg = super::PARTY_HIGH_MAKEUP;
            push(7, high_l * hg, high_r * hg);
            let (ll, lr) = low.process(low_l, low_r); push(8, ll, lr);
            let (hl, hr) = high.process(high_l * hg, high_r * hg); push(9, hl, hr);
            let (sl, sr) = (ll * super::PARTY_LOW_MIX + hl, lr * super::PARTY_LOW_MIX + hr); push(10, sl, sr);
            let (ol, or) = guard.process(sl, sr); push(11, ol, or);
            if i >= warm {
                low_red.push(-20.0 * low.gain.max(1e-9).log10() as f64);
                high_red.push(-20.0 * high.gain.max(1e-9).log10() as f64);
                guard_red.push(-20.0 * guard.gain.max(1e-9).log10() as f64);
            }
        }
        eprintln!("audio-stage === Party outside-car: {label}, station +{station_db} dB, bass +{bass_db} dB; low mix {}x ({:+.2} dB), high makeup {}x ({:+.2} dB) ===",
            super::PARTY_LOW_MIX, 20.0 * super::PARTY_LOW_MIX.log10(), super::PARTY_HIGH_MAKEUP, 20.0 * super::PARTY_HIGH_MAKEUP.log10());
        for (m, name) in meters.iter().zip(names) { m.print(name); }
        let (a, b) = stage_gain_stats(&low_red); eprintln!("audio-stage party low reduction mean {a:.2} max {b:.2} dB");
        let (a, b) = stage_gain_stats(&high_red); eprintln!("audio-stage party high reduction mean {a:.2} max {b:.2} dB");
        let (a, b) = stage_gain_stats(&guard_red); eprintln!("audio-stage party final guard reduction mean {a:.2} max {b:.2} dB");
    }

    #[test]
    fn bass_stage_trace_synthetic() {
        let materials = party_materials();
        let raw = &materials.iter().find(|(name, _)| *name == "bass-heavy").unwrap().1;
        trace_normal_bass_stages(raw, 9.0, 12.0, "synthetic bass-heavy");
        trace_party_bass_stages(raw, 9.0, 12.0, "synthetic bass-heavy");
    }

    #[cfg(test)]
    fn read_party_pcm16_wav(path: &std::path::Path) -> Vec<(f32, f32)> {
        let bytes = std::fs::read(path).expect("read PCM WAV");
        assert_eq!(&bytes[0..4], b"RIFF"); assert_eq!(&bytes[8..12], b"WAVE");
        let (mut channels, mut rate, mut bits, mut data) = (0u16, 0u32, 0u16, None);
        let mut at = 12usize;
        while at + 8 <= bytes.len() {
            let id = &bytes[at..at + 4]; let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            let body = &bytes[at + 8..bytes.len().min(at + 8 + size)];
            if id == b"fmt " { channels = u16::from_le_bytes(body[2..4].try_into().unwrap()); rate = u32::from_le_bytes(body[4..8].try_into().unwrap()); bits = u16::from_le_bytes(body[14..16].try_into().unwrap()); }
            if id == b"data" { data = Some(body); }
            at += 8 + size + (size & 1);
        }
        assert_eq!((channels, rate, bits), (2, super::SR as u32, 16), "measurement reader expects stereo 48 kHz PCM16");
        let data = data.expect("WAV data chunk");
        data.as_chunks::<4>().0.iter().map(|b| (i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0, i16::from_le_bytes([b[2], b[3]]) as f32 / 32768.0)).collect()
    }

    #[test]
    #[ignore = "set DSH_PARTY_WAV to a local stereo 48 kHz PCM16 WAV for real-recording measurements"]
    fn party_real_recording_measurement() {
        let path = std::env::var("DSH_PARTY_WAV").expect("DSH_PARTY_WAV path");
        let start_s: usize = std::env::var("DSH_PARTY_WAV_START_S").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
        let seconds: usize = std::env::var("DSH_PARTY_WAV_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        let all = read_party_pcm16_wav(std::path::Path::new(&path));
        let first = (start_s * super::SR as usize).min(all.len());
        let raw = &all[first..(first + seconds * super::SR as usize).min(all.len())];
        let input_power = raw.iter().map(|&(l, r)| (l as f64).powi(2) + (r as f64).powi(2)).sum::<f64>() / (2.0 * raw.len() as f64);
        eprintln!("audio-test real-recording {}..{}s: input RMS {:.2} dBFS, sample peak {:.3}", start_s, start_s + raw.len() / super::SR as usize,
            10.0 * input_power.log10(), raw.iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs())));
        let station_db: f32 = std::env::var("DSH_PARTY_STATION_DB").ok().and_then(|s| s.parse().ok()).unwrap_or(9.0);
        let bass_db: f32 = std::env::var("DSH_PARTY_BASS_DB").ok().and_then(|s| s.parse().ok()).unwrap_or(12.0);
        eprintln!("audio-test real-recording configured station +{station_db} dB bass +{bass_db} dB");
        let ordinary = measure_ordinary(raw, station_db, bass_db); print_loudness_row("real ordinary", ordinary);
        let old = measure_party_existing(raw, station_db, bass_db); print_loudness_row("real party-old", old);
        let (current, dynamics) = measure_party_current(raw, station_db, bass_db); print_loudness_row("real party-new", current);
        eprintln!("audio-test real-recording dynamics low mean/max {:.2}/{:.2}, high mean/max {:.2}/{:.2}, guard mean/max {:.2}/{:.2} dB",
            dynamics.low_mean_db, dynamics.low_max_db, dynamics.high_mean_db, dynamics.high_max_db, dynamics.guard_mean_db, dynamics.guard_max_db);
        eprintln!("audio-test real-recording new over old LUFS {:+.2}, RMS {:+.2}; over ordinary LUFS {:+.2}, RMS {:+.2}",
            current.lufs - old.lufs, current.rms_db - old.rms_db, current.lufs - ordinary.lufs, current.rms_db - ordinary.rms_db);
        trace_normal_bass_stages(raw, station_db, bass_db, "real recording");
        trace_party_bass_stages(raw, station_db, bass_db, "real recording");
    }

    #[test]
    fn ordinary_safety_guard_is_gentle_and_true_peak_bounded() {
        let mut safety = super::TruePeakLimiter::safety();
        let mut output = Vec::new();
        for i in 0..48_000 {
            let x = 0.94 * ((i as f32 + 0.5) * std::f32::consts::FRAC_PI_2).sin();
            let (l, r) = safety.process(x, -x);
            assert!(l.abs() <= super::ORDINARY_TRUE_PEAK_CEILING + 0.001 && r.abs() <= super::ORDINARY_TRUE_PEAK_CEILING + 0.001);
            output.push(l);
        }
        let tp = measured_true_peak(&output[super::SAFETY_LOOKAHEAD..]);
        assert!(tp <= ordinary_safe_peak_bound(), "safety output true peak {tp} exceeded safe bound");
        assert!(safety.gain > 0.5, "the final guard should not sit at heavy gain reduction on an ordinary signal");
        eprintln!("audio-test ordinary safety: measured output true peak {tp:.4}, gain {:.4}", safety.gain);
    }

    #[test]
    fn loud_songs_pass_and_a_wrong_volume_is_held() {
        let comp = 1.0 / super::V_LOW;
        let packet = |peak: f32, vol: f32| [0.1 * vol, -peak * vol];
        assert!(!super::too_loud(&packet(1.0, super::V_LOW), comp));
        assert!(!super::too_loud(&packet(5.0, super::V_LOW), comp), "a hot song (equalizer, normalization off)");
        assert!(super::too_loud(&packet(0.5, 0.01), comp), "Spotify raised to 1% in the mixer");
    }

    #[test]
    fn overlap_episodes_are_logged() {
        use super::*;
        let reg = |wp: usize, h: f32, pk: f32| {
            let i = TICK_N.fetch_add(1, Ordering::Relaxed) as usize;
            if i < 2 { TICK_WP[i].store(wp, Ordering::Relaxed); TICK_H[i].store(h.to_bits(), Ordering::Relaxed); TICK_PK[i].store(pk.to_bits(), Ordering::Relaxed); }
        };
        unsafe {
            close_tick(100); reg(1, 2.67, 0.5);                    // one wave player
            close_tick(101); reg(1, 2.67, 0.01); reg(2, 2.16, 0.6); // the carrier's next song starts
            close_tick(102); reg(1, 2.67, 0.0); reg(2, 2.16, 0.7);
            close_tick(103); reg(2, 2.16, 0.7);                    // the new song alone
            close_tick(104); reg(2, 2.16, 0.7);
            let s = take_overlap().unwrap();
            assert!(s.starts_with("2 wave players of the station for 2 ticks (0.01 s): different songs, headroom +2.67 / +2.16 dB, the game's own peak 0.010 / 0.700; the second played on"), "{s}");
            // the outgoing song (1) got silence from the episode's second tick on (the first is only known after it)
            assert!(s.ends_with("; the outgoing one got silence in 1 of them"), "{s}");
            assert_eq!(MUTE_WP.load(Ordering::Relaxed), 0, "the new song alone: nobody silenced");
            assert_eq!(SOLO_WP.load(Ordering::Relaxed), 2);
            assert!(take_overlap().is_none());
            // the same song twice (another radio), then nothing of ours for a while
            close_tick(105); reg(2, 2.16, 0.7); reg(3, 2.16, 0.2);
            close_tick(106);
            close_tick(300);
            let s = take_overlap().unwrap();
            assert!(s.contains("for 1 ticks") && s.contains("the same song") && s.ends_with("none of ours after it"), "{s}");
            assert_eq!(SOLO_WP.load(Ordering::Relaxed), 0, "nothing of ours in between: no wave player from before");
            // the new song alone for one tick, then nothing of ours for a while: it still played on
            close_tick(400); reg(4, 1.0, 0.1); reg(5, -1.0, 0.3);
            close_tick(401); reg(5, -1.0, 0.3);
            close_tick(600);
            let s = take_overlap().unwrap();
            assert!(s.ends_with("the second played on"), "{s}");
            assert!(take_overlap().is_none());
        }
    }

    #[test]
    fn only_the_carriers_outgoing_song_is_silenced() {
        use super::outgoing;
        let (a, b) = (2.67f32.to_bits(), 2.16f32.to_bits());
        assert_eq!(outgoing(2, [1, 2], [a, b], 1, false), 1, "the next song started: the one from before goes quiet");
        assert_eq!(outgoing(2, [2, 1], [b, a], 1, false), 1, "whatever order they ran in");
        assert_eq!(outgoing(2, [1, 2], [a, a], 1, false), 0, "the same song: another radio of the station keeps ours");
        assert_eq!(outgoing(2, [1, 2], [a, b], 3, false), 0, "neither was playing before (tuned in to two at once)");
        assert_eq!(outgoing(2, [1, 2], [a, b], 0, false), 0, "nothing known from before");
        assert_eq!(outgoing(2, [1, 2], [a, b], 1, true), 0, "nothing of ours in between: not the tick before");
        assert_eq!(outgoing(3, [1, 2], [a, b], 1, false), 0, "three of ours: keep all");
        assert_eq!(outgoing(1, [1, 0], [a, 0], 1, false), 0, "one alone");
        assert_eq!(outgoing(2, [1, 1], [a, b], 1, false), 0, "one wave player twice");
        assert_eq!(outgoing(2, [1, 2], [f32::NAN.to_bits(), b], 1, false), 0, "not a headroom");
        assert_eq!(outgoing(2, [1, 2], [a, 99f32.to_bits()], 1, false), 0, "not a headroom");
    }

    #[test]
    fn saved_volume_legacy_and_muted() {
        assert_eq!(parse_saved("0.42\r\n"), (0.42, false));
        assert_eq!(parse_saved("0.00016"), (0.00016, false));
        assert_eq!(parse_saved("0 muted"), (0.0, true));
        assert_eq!(parse_saved("0.0001 muted"), (0.0001, true));
        assert_eq!(parse_saved("0.42 muted"), (0.42, true));
        for invalid in ["NaN", "inf", "-0.1", "1.1", ""] {
            assert_eq!(parse_saved(invalid), (1.0, false));
        }
        assert_eq!(parse_saved("0.42 pid=1234"), (0.42, false));
        assert_eq!(parse_saved("0 muted pid=1234\r\n"), (0.0, true));
        assert_eq!(saved_owner("0 muted pid=1234\r\n"), Some(1234));
        assert_eq!(saved_owner("0.42 pid=77"), Some(77));
        assert_eq!(saved_owner("0.42 muted"), None);
        assert_eq!(saved_owner("0.42 pid=x"), None);
    }
}

/// Put Spotify's sessions back: volume `v` on those still at our low level, and the mute it had. False if a call
/// failed (then the caller keeps the volume file and tries again).
unsafe fn put_back(sess: &[ISimpleAudioVolume], v: f32, muted: bool) -> bool {
    let mut ok = true;
    for s in sess {
        if muted && s.SetMute(true, std::ptr::null()).is_err() { ok = false; continue; }
        match s.GetMasterVolume() {
            Ok(cur) => { if cur <= V_LOW * 1.5 && s.SetMasterVolume(v, std::ptr::null()).is_err() { ok = false; } }
            Err(_) => { ok = false; }
        }
    }
    ok
}

// ---- the exit guard: Spotify's volume back after the game exits ----
//
// A normal game exit ends our threads without running any of our code (ExitProcess), and Windows keeps the per-app
// volume, so Spotify would stay at -80 dB until the next game start. The first time we lower it we start
// `rundll32 <this dll>,vi_guard <game pid>`: it waits for the game process to end and, if the volume file is still
// there (we never put it back), restores it. One guard per game process (named mutex).

static WRITE_WARNED: AtomicBool = AtomicBool::new(false);
static GUARD_SPAWNED: AtomicBool = AtomicBool::new(false);

fn spawn_guard() {
    if GUARD_SPAWNED.swap(true, Ordering::SeqCst) { return; }
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let dll = crate::our_path();
    let rundll = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join("System32").join("rundll32.exe");
    let args = format!("\"{}\",vi_guard {}", dll.display(), std::process::id());
    let spawn = |flags: u32| std::process::Command::new(&rundll).raw_arg(&args).creation_flags(flags)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    // First ask Windows to break the guard out of the game's job object. LMB's job refuses breakaway, and its
    // kill-on-close then kills a normal child together with the game before it can restore Spotify. In that case
    // ask the WMI service to create the guard: its process does not inherit the game's job.
    match spawn(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB) {
        Ok(c) => log(&format!("inject: exit guard started out-of-job (pid {})", c.id())),
        Err(e) => {
            let ps = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()))
                .join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
            // Let WMI create rundll32 directly: it is a GUI-subsystem process waiting quietly for the game and does
            // not flash a console. (The helper PowerShell above is itself CREATE_NO_WINDOW, so it cannot show one.)
            let guard_cmd = format!("rundll32.exe \"{}\",vi_guard {}", dll.display(), std::process::id()).replace('\'', "''");
            let script = format!("$r=Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{{CommandLine='{guard_cmd}'}}; exit $r.ReturnValue");
            let wmi = std::process::Command::new(&ps).args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
                .creation_flags(CREATE_NO_WINDOW).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            match wmi {
                Ok(mut helper) => {
                    // The WMI request is quick; wait for it here so the helper is not cut short by the job before creating the guard.
                    let _ = helper.wait();
                    log(&format!("inject: exit guard submitted out-of-job through WMI (breakaway error: {e})"));
                }
                Err(e2) => match spawn(CREATE_NO_WINDOW) {
                    Ok(c) => log(&format!("inject: exit guard started only inside the game job (pid {}; WMI error: {e2})", c.id())),
                    Err(e3) => { log(&format!("inject: exit guard could not start: breakaway {e}; WMI {e2}; direct {e3}")); GUARD_SPAWNED.store(false, Ordering::SeqCst); }
                }
            }
        }
    }
}

/// rundll32 entry (runs in the guard process, not in the game): wait for the game, then put Spotify's volume back.
#[no_mangle]
pub unsafe extern "system" fn vi_guard(_hwnd: usize, _hinst: usize, cmd: *const u8, _show: i32) {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_INVALID_PARAMETER};
    use windows_sys::Win32::System::Threading::{CreateMutexW, OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
    if cmd.is_null() { return; }
    let line = std::ffi::CStr::from_ptr(cmd as *const std::ffi::c_char).to_string_lossy().into_owned();
    let Ok(pid) = line.trim().parse::<u32>() else { return };
    let name: Vec<u16> = format!("Local\\vi_radio_guard_{pid}").encode_utf16().chain(Some(0)).collect();
    let m = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    if m.is_null() || GetLastError() == ERROR_ALREADY_EXISTS { return; }
    let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
    if h.is_null() {
        // the game already ended before we got here (it crashed right after starting us): restore now
        if GetLastError() != ERROR_INVALID_PARAMETER { CloseHandle(m); return; }
    } else {
        WaitForSingleObject(h, INFINITE);
        CloseHandle(h);
    }
    let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    // Spotify may be closed right now: keep trying for a while (it gets its session back when it plays again)
    for _ in 0..2400 {
        let done = match FileLock::take() {
            None => false, // busy: try again after the sleep
            Some(_lock) => match std::fs::read_to_string(vol_file()) {
                Err(_) => true,
                // a newer game took the file over (it lowered Spotify itself, or adopted this one): its guard handles it
                Ok(t) if saved_owner(&t).is_some_and(|o| o != pid) => {
                    log(&format!("guard: game {pid} exited; the volume file belongs to another game now"));
                    true
                }
                Ok(t) => {
                    let (v, muted) = parse_saved(&t);
                    let sess = spotify_sessions();
                    let ok = !sess.is_empty() && put_back(&sess, v, muted);
                    if ok {
                        let _ = std::fs::remove_file(vol_file());
                        log(&format!("guard: game {pid} exited with Spotify lowered; volume back to {v:.2}"));
                    }
                    ok
                }
            }
        };
        if done { break; }
        std::thread::sleep(Duration::from_secs(3));
    }
    CloseHandle(m);
}
