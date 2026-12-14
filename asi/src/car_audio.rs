//! The game's car-radio path is not flat. Measured against a raw Spotify capture of the same 8 s of one song
//! (`Two Twelve Subwoofer`, Spotify 0:19), the game output was about 6 dB lower in the midrange and rolled off
//! towards the low end like a first-order high-pass around 250 Hz: about -10 dB at 100 Hz and -20 dB at 40 Hz;
//! above 5 kHz it fell off too.
//!
//! What we feed the game has a fixed amount of headroom. A broadband limiter placed after a large bass shelf will
//! therefore reduce the gain of *everything* whenever the bass peaks, which is what made the station quiet and made
//! the midrange duck under bass-heavy moments. This module keeps the tonal correction and the level control separate:
//!
//! * The low and high bands are split with a Linkwitz-Riley (LR4) crossover at 200 Hz.
//! * The low shelf (default +6 dB at 100 Hz) is applied only to the low band; the high shelf (+2 dB at 8 kHz) only to
//!   the high band. The overall gain (default +4 dB, measured against the available headroom) is applied to both.
//! * A **bass-only** peak limiter caps the low band (ceiling 0.45) before the two bands are summed. The mid/high path
//!   never sees that gain reduction, and a broadband safety limiter in inject.rs remains idle for this reference
//!   material.
//!
//! The constants below are deliberately different from the earlier version: the +18 dB shelf and broadband limiter
//! used about 13 dB more low-band headroom than the source has, and the limiter then ran continuously. +6 dB and the
//! low-band limiter keep the bass controlled without touching the rest of the music. The values are configurable
//! (vi_radio.toml: car_compensation, car_gain_db, car_bass_db, car_treble_db).
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};

pub const BASS_HZ: f64 = 100.0;
pub const TREBLE_HZ: f64 = 8000.0;
/// Split point for the bass limiter. The game's own car path rolls off well below this.
pub const CROSSOVER_HZ: f64 = 200.0;
/// After the low-band limiter, the low band is bounded by this value (full scale = 1.0). This leaves room for the
/// high band (+4 dB gain) and the game's headroom; the reference signal summed to about -1 dBFS.
pub const BASS_LIMIT_CEILING: f32 = 0.45;
const CROSSOVER_Q: f64 = 0.7071067811865476; // two cascaded 2nd-order Butterworth sections = LR4
const SLOPE: f64 = 0.85;
const SR: f64 = 48000.0;
const BASS_LIMIT_RELEASE: f32 = 0.000_083_3; // ~250 ms, the same recovery time as the auto-level limiter

static GAIN_DB: AtomicU32 = AtomicU32::new(0x0000_0000);
static BASS_DB: AtomicU32 = AtomicU32::new(0x0000_0000);
static TREBLE_DB: AtomicU32 = AtomicU32::new(0x0000_0000);
static GENERATION: AtomicU32 = AtomicU32::new(0);

/// Set by link.rs from vi_radio.toml before the station is tuned in.
pub fn set(gain_db: f32, bass_db: f32, treble_db: f32) {
    GAIN_DB.store(gain_db.to_bits(), Ordering::Relaxed);
    BASS_DB.store(bass_db.to_bits(), Ordering::Relaxed);
    TREBLE_DB.store(treble_db.to_bits(), Ordering::Relaxed);
    GENERATION.fetch_add(1, Ordering::Release);
}

pub fn current() -> (f32, f32, f32, u32) {
    (f32::from_bits(GAIN_DB.load(Ordering::Relaxed)), f32::from_bits(BASS_DB.load(Ordering::Relaxed)),
     f32::from_bits(TREBLE_DB.load(Ordering::Relaxed)), GENERATION.load(Ordering::Acquire))
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f64, b1: f64, b2: f64, a1: f64, a2: f64, z1: f64, z2: f64, bypass: bool,
}

impl Biquad {
    const fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0, bypass: true }
    }

    /// RBJ Audio EQ Cookbook low-shelf filter, f64 for low-frequency coefficient precision.
    fn low_shelf(f0: f64, gain_db: f64) -> Self {
        if gain_db.abs() < 0.01 { return Self::identity(); }
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / SR;
        let (cos_w0, sin_w0) = (w0.cos(), w0.sin());
        let alpha = (sin_w0 * 0.5) * ((a + 1.0 / a) * (1.0 / SLOPE - 1.0) + 2.0).max(0.0).sqrt();
        let t = 2.0 * a.sqrt() * alpha;
        let (b0, b1, b2) = (a * ((a + 1.0) - (a - 1.0) * cos_w0 + t),
                            2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                            a * ((a + 1.0) - (a - 1.0) * cos_w0 - t));
        let (a0, a1, a2) = ((a + 1.0) + (a - 1.0) * cos_w0 + t,
                            -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                            (a + 1.0) + (a - 1.0) * cos_w0 - t);
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0, bypass: false }
    }

    fn high_shelf(f0: f64, gain_db: f64) -> Self {
        if gain_db.abs() < 0.01 { return Self::identity(); }
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / SR;
        let (cos_w0, sin_w0) = (w0.cos(), w0.sin());
        let alpha = (sin_w0 * 0.5) * ((a + 1.0 / a) * (1.0 / SLOPE - 1.0) + 2.0).max(0.0).sqrt();
        let t = 2.0 * a.sqrt() * alpha;
        let (b0, b1, b2) = (a * ((a + 1.0) + (a - 1.0) * cos_w0 + t),
                            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                            a * ((a + 1.0) + (a - 1.0) * cos_w0 - t));
        let (a0, a1, a2) = ((a + 1.0) - (a - 1.0) * cos_w0 + t,
                            2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                            (a + 1.0) - (a - 1.0) * cos_w0 - t);
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0, bypass: false }
    }

    fn low_pass(f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / SR;
        let (cos_w0, sin_w0) = (w0.cos(), w0.sin());
        let alpha = sin_w0 / (2.0 * q);
        let b0 = (1.0 - cos_w0) / 2.0;
        let b1 = 1.0 - cos_w0;
        let b2 = (1.0 - cos_w0) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0, bypass: false }
    }

    fn high_pass(f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / SR;
        let (cos_w0, sin_w0) = (w0.cos(), w0.sin());
        let alpha = sin_w0 / (2.0 * q);
        let b0 = (1.0 + cos_w0) / 2.0;
        let b1 = -(1.0 + cos_w0);
        let b2 = (1.0 + cos_w0) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0, bypass: false }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        if self.bypass { return x; }
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// The two channels' band-split EQ and bass limiter state. Owned by inject.rs's mixer-tick builder (one tick at a
/// time). `low`/`high` are [channel][second-order stage]; two cascaded sections give LR4.
pub struct CarEq {
    bass: [Biquad; 2],
    treble: [Biquad; 2],
    low: [[Biquad; 2]; 2],
    high: [[Biquad; 2]; 2],
    gain: f32,
    low_gain: f32,
    active: bool,
    generation: u32,
}

impl CarEq {
    pub const fn new() -> Self {
        Self {
            bass: [Biquad::identity(); 2], treble: [Biquad::identity(); 2],
            low: [[Biquad::identity(); 2]; 2], high: [[Biquad::identity(); 2]; 2],
            gain: 1.0, low_gain: 1.0, active: false, generation: 0,
        }
    }

    pub fn update(&mut self, gain_db: f32, bass_db: f32, treble_db: f32, generation: u32) {
        if generation == self.generation { return; }
        self.generation = generation;
        self.gain = if gain_db.abs() < 0.001 { 1.0 } else { 10f32.powf(gain_db / 20.0) };
        self.bass = [Biquad::low_shelf(BASS_HZ, bass_db as f64); 2];
        self.treble = [Biquad::high_shelf(TREBLE_HZ, treble_db as f64); 2];
        let lp = Biquad::low_pass(CROSSOVER_HZ, CROSSOVER_Q);
        let hp = Biquad::high_pass(CROSSOVER_HZ, CROSSOVER_Q);
        self.low = [[lp; 2]; 2];
        self.high = [[hp; 2]; 2];
        self.low_gain = 1.0;
        self.active = gain_db.abs() >= 0.01 || bass_db.abs() >= 0.01 || treble_db.abs() >= 0.01;
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.active { return (l, r); }
        let l64 = l as f64;
        let r64 = r as f64;
        // LR4 split.
        let lo_l0 = self.low[0][0].process(l64);
        let lo_l = self.low[0][1].process(lo_l0);
        let lo_r0 = self.low[1][0].process(r64);
        let lo_r = self.low[1][1].process(lo_r0);
        let hi_l0 = self.high[0][0].process(l64);
        let hi_l = self.high[0][1].process(hi_l0);
        let hi_r0 = self.high[1][0].process(r64);
        let hi_r = self.high[1][1].process(hi_r0);
        // Tone changes stay in their own band, so the bass limiter below cannot reduce the high band.
        let lo_l = self.bass[0].process(lo_l);
        let lo_r = self.bass[1].process(lo_r);
        let hi_l = self.treble[0].process(hi_l);
        let hi_r = self.treble[1].process(hi_r);
        let g = self.gain as f64;
        let (mut lo_l, mut lo_r) = (lo_l * g, lo_r * g);
        let (hi_l, hi_r) = (hi_l * g, hi_r * g);
        // Bass-only peak limiter. The mid/high path never passes through this gain.
        let peak = lo_l.abs().max(lo_r.abs()) as f32;
        let want = if peak > BASS_LIMIT_CEILING { BASS_LIMIT_CEILING / peak } else { 1.0 };
        self.low_gain = if want < self.low_gain { want } else { self.low_gain + (want - self.low_gain) * BASS_LIMIT_RELEASE };
        let lg = self.low_gain as f64;
        lo_l *= lg;
        lo_r *= lg;
        ((lo_l + hi_l) as f32, (lo_r + hi_r) as f32)
    }

    /// Most recent gain the bass-only limiter applied. Diagnostics/tests only.
    pub fn low_gain(&self) -> f32 { self.low_gain }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feed the same mono sine to both channels through the real stereo chain and return its steady-state peak.
    /// The input amplitude is small so the bass limiter is not involved in the response tests.
    fn gain_at(eq: &mut CarEq, hz: f64) -> f64 {
        let n = (SR * 2.0) as usize;
        let tail = n / 8;
        let mut peak = 0.0f64;
        for i in 0..n {
            let x = 0.01 * (2.0 * PI * hz * i as f64 / SR).sin();
            let (l, r) = eq.process(x as f32, x as f32);
            if i >= n - tail { peak = peak.max((l as f64).abs().max((r as f64).abs())); }
        }
        peak
    }

    #[test]
    fn the_bass_shelf_lifts_the_low_end_but_not_the_midrange() {
        let mut eq = CarEq::new();
        eq.update(0.0, 18.0, 0.0, 1);
        let low = gain_at(&mut eq, 20.0);
        let mut eq2 = CarEq::new();
        eq2.update(0.0, 18.0, 0.0, 1);
        let mid = gain_at(&mut eq2, 1000.0);
        // gain_at returns absolute amplitude; the test input is 0.01.
        let low_db = 20.0 * (low / 0.01).log10();
        let mid_db = 20.0 * (mid / 0.01).log10();
        assert!(low_db - mid_db > 10.0, "20 Hz {low_db:.1} dB, 1 kHz {mid_db:.1} dB");
        assert!(mid_db.abs() < 0.5, "the shelf leaves 1 kHz alone: {mid_db:.1} dB");
    }

    #[test]
    fn overall_gain_applies_to_the_compensated_signal() {
        let mut eq = CarEq::new();
        eq.update(6.0, 0.0, 0.0, 1);
        let y = gain_at(&mut eq, 1000.0);
        assert!((20.0 * (y / 0.01).log10() - 6.0).abs() < 0.5);
    }

    #[test]
    fn the_bass_limiter_reduces_only_the_low_band() {
        // A full-scale 50 Hz tone is capped by the low-band limiter...
        let mut low_eq = CarEq::new();
        low_eq.update(0.0, 6.0, 0.0, 1);
        let mut low_peak: f32 = 0.0;
        for i in 0..(SR as usize) {
            let x = (2.0 * PI * 50.0 * i as f64 / SR).sin() as f32;
            let (l, r) = low_eq.process(x, x);
            low_peak = low_peak.max(l.abs()).max(r.abs());
        }
        assert!(low_peak < 0.60, "the low band was not limited: {low_peak}");
        assert!(low_eq.low_gain() < 0.9, "the bass limiter should have applied gain reduction");
        // ...while a high-frequency tone is not touched by that gain.
        let mut high_eq = CarEq::new();
        high_eq.update(0.0, 6.0, 0.0, 1);
        let mut high_peak: f32 = 0.0;
        for i in 0..(SR as usize) {
            let x = 0.5 * (2.0 * PI * 2000.0 * i as f64 / SR).sin() as f32;
            let (l, r) = high_eq.process(x, x);
            high_peak = high_peak.max(l.abs()).max(r.abs());
        }
        assert!(high_peak > 0.40, "the high band was reduced by the bass limiter: {high_peak}");
    }
}
