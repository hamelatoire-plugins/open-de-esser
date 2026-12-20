//! The de-esser itself: band filters, level detection and the gain computer. Pure DSP with no
//! plugin types, so the tests can drive it directly.
//!
//! The sibilant band is split off with a complementary pair: `band(x)` and `x - band(x)`. In
//! split-band mode the output is `x - (1 - g) * band(x)`, so when the gain `g` is 1 the output
//! is the input sample for sample, and when it drops only the band is turned down. The
//! detector listens to the band in band mode, and to a 4th-order Butterworth high-pass in
//! high-pass mode (ADR 0003).

use realfft::num_complex::Complex;
use std::f32::consts::TAU;

/// The lowest and highest detection frequency, in Hz.
pub const MIN_FREQ: f32 = 2_000.0;
pub const MAX_FREQ: f32 = 16_000.0;
/// No filter is tuned closer to Nyquist than this fraction of the sample rate.
const MAX_FREQ_FRACTION: f32 = 0.45;
/// Levels below this, in dBFS, count as silence.
pub const FLOOR_DB: f32 = -120.0;
/// The relative threshold never drops below this, so quiet passages and noise are left alone.
pub const RELATIVE_FLOOR_DB: f32 = -60.0;
/// How long the full-band level that the relative threshold follows is averaged over.
const REFERENCE_SECONDS: f32 = 0.3;

/// What the detector listens to and what split-band mode turns down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    /// A band-pass around the frequency, as wide as the Q says.
    Band,
    /// Everything above the frequency.
    HighPass,
}

/// What the gain reduction is applied to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessMode {
    /// Only the sibilant band is turned down.
    Split,
    /// The whole signal is turned down.
    Wide,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub filter: FilterMode,
    pub mode: ProcessMode,
    /// Detection frequency in Hz.
    pub freq: f32,
    /// The band's Q, used in [`FilterMode::Band`] only.
    pub q: f32,
    /// Threshold in dBFS (peak), or in dB relative to the full-band level when `relative`.
    pub threshold: f32,
    pub relative: bool,
    pub ratio: f32,
    /// The most the gain is ever reduced, in dB.
    pub depth: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    /// How much the channels share their detection, from 0 (independent) to 1 (fully linked).
    pub link: f32,
    /// Outputs the detection signal instead of the processed audio.
    pub listen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            filter: FilterMode::Band,
            mode: ProcessMode::Split,
            freq: 6_500.0,
            q: 1.5,
            threshold: -24.0,
            relative: false,
            ratio: 4.0,
            depth: 12.0,
            attack_ms: 0.5,
            release_ms: 60.0,
            link: 1.0,
            listen: false,
        }
    }
}

/// The reduction in dB that a level `over` dB above the threshold gets.
pub fn reduction_db(over: f32, ratio: f32, depth: f32) -> f32 {
    if over <= 0.0 {
        return 0.0;
    }
    (over * (1.0 - 1.0 / ratio.max(1.0))).min(depth.max(0.0))
}

/// Anything quieter than this (-400 dB) is silence. Filter and envelope tails that decay below
/// it are set to zero, so they never reach the subnormal range, where the FPU is slow and a
/// host's validator rejects the output (ADR 0020).
const SILENCE: f32 = 1e-20;

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < SILENCE {
        0.0
    } else {
        x
    }
}

/// A biquad in transposed direct form II.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    b: [f32; 3],
    /// `a1` and `a2`, with `a0` normalised to 1.
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn from_rbj(b: [f32; 3], a: [f32; 3]) -> Self {
        Self {
            b: [b[0] / a[0], b[1] / a[0], b[2] / a[0]],
            a: [a[1] / a[0], a[2] / a[0]],
            z: [0.0; 2],
        }
    }

    fn parts(freq: f32, q: f32, sample_rate: f32) -> (f32, f32) {
        let w0 = TAU * freq / sample_rate;
        (w0.cos(), w0.sin() / (2.0 * q))
    }

    /// A band-pass whose peak gain is 0 dB at `freq`.
    pub fn band_pass(freq: f32, q: f32, sample_rate: f32) -> Self {
        let (cos, alpha) = Self::parts(freq, q, sample_rate);
        Self::from_rbj([alpha, 0.0, -alpha], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    pub fn low_pass(freq: f32, q: f32, sample_rate: f32) -> Self {
        let (cos, alpha) = Self::parts(freq, q, sample_rate);
        let b = (1.0 - cos) / 2.0;
        Self::from_rbj([b, 2.0 * b, b], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    pub fn high_pass(freq: f32, q: f32, sample_rate: f32) -> Self {
        let (cos, alpha) = Self::parts(freq, q, sample_rate);
        let b = (1.0 + cos) / 2.0;
        Self::from_rbj([b, -2.0 * b, b], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// Takes the coefficients of `other` and keeps this filter's state, so retuning doesn't click.
    fn retune(&mut self, other: &Self) {
        self.b = other.b;
        self.a = other.a;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = flush(self.b[1] * x - self.a[0] * y + self.z[1]);
        self.z[1] = flush(self.b[2] * x - self.a[1] * y);
        y
    }

    pub fn reset(&mut self) {
        self.z = [0.0; 2];
    }

    /// The complex response at `freq`.
    pub fn response(&self, freq: f32, sample_rate: f32) -> Complex<f32> {
        let w = TAU * freq / sample_rate;
        let z1 = Complex::from_polar(1.0, -w);
        let z2 = z1 * z1;
        let num = self.b[0] + z1 * self.b[1] + z2 * self.b[2];
        let den = Complex::new(1.0, 0.0) + z1 * self.a[0] + z2 * self.a[1];
        num / den
    }
}

/// The filters one channel needs: the processing band and the detection filter.
#[derive(Debug, Clone, Copy)]
pub struct BandFilters {
    filter: FilterMode,
    /// In band mode, the band-pass itself in the first section. In high-pass mode, a 4th-order
    /// Butterworth low-pass whose complement `x - lp(x)` is the band.
    band: [Biquad; 2],
    /// The detector's filter: the same band-pass in the first section, or a 4th-order
    /// Butterworth high-pass.
    detect: [Biquad; 2],
}

/// The Q of the two sections of a 4th-order Butterworth filter.
const BUTTERWORTH_4: [f32; 2] = [0.541_196_1, 1.306_563];

impl BandFilters {
    pub fn new(filter: FilterMode, freq: f32, q: f32, sample_rate: f32) -> Self {
        let freq = freq.clamp(20.0, sample_rate * MAX_FREQ_FRACTION);
        let q = q.max(0.1);
        match filter {
            FilterMode::Band => {
                let band = Biquad::band_pass(freq, q, sample_rate);
                Self { filter, band: [band, Biquad::default()], detect: [band, Biquad::default()] }
            }
            FilterMode::HighPass => Self {
                filter,
                band: BUTTERWORTH_4.map(|q| Biquad::low_pass(freq, q, sample_rate)),
                detect: BUTTERWORTH_4.map(|q| Biquad::high_pass(freq, q, sample_rate)),
            },
        }
    }

    fn retune(&mut self, other: &Self) {
        if self.filter != other.filter {
            *self = *other;
            return;
        }
        for (f, o) in self.band.iter_mut().zip(&other.band).chain(self.detect.iter_mut().zip(&other.detect)) {
            f.retune(o);
        }
    }

    fn reset(&mut self) {
        self.band.iter_mut().for_each(Biquad::reset);
        self.detect.iter_mut().for_each(Biquad::reset);
    }

    /// Returns the band and the detection signal for one sample.
    #[inline]
    fn process(&mut self, x: f32) -> (f32, f32) {
        match self.filter {
            FilterMode::Band => {
                let band = self.band[0].process(x);
                (band, band)
            }
            FilterMode::HighPass => {
                let low = self.band[0].process(x);
                let band = x - self.band[1].process(low);
                let first = self.detect[0].process(x);
                let detect = self.detect[1].process(first);
                (band, detect)
            }
        }
    }

    /// The complex response of the processing band at `freq`.
    pub fn band_response(&self, freq: f32, sample_rate: f32) -> Complex<f32> {
        match self.filter {
            FilterMode::Band => self.band[0].response(freq, sample_rate),
            FilterMode::HighPass => {
                let low = self.band[0].response(freq, sample_rate) * self.band[1].response(freq, sample_rate);
                Complex::new(1.0, 0.0) - low
            }
        }
    }

    /// The detection filter's gain at `freq`, as a linear magnitude.
    pub fn detect_gain(&self, freq: f32, sample_rate: f32) -> f32 {
        match self.filter {
            FilterMode::Band => self.band[0].response(freq, sample_rate).norm(),
            FilterMode::HighPass => self
                .detect
                .iter()
                .map(|f| f.response(freq, sample_rate).norm())
                .product(),
        }
    }

    /// How much split-band mode passes at `freq` when the band's gain is `gain`.
    pub fn split_gain(&self, freq: f32, sample_rate: f32, gain: f32) -> f32 {
        (Complex::new(1.0, 0.0) - self.band_response(freq, sample_rate) * (1.0 - gain)).norm()
    }
}

/// One channel's running state.
#[derive(Debug, Clone, Copy)]
struct ChannelState {
    filters: BandFilters,
    /// Peak envelope of the detection signal.
    envelope: f32,
    /// Mean square of the full-band signal, for the relative threshold.
    mean_square: f32,
}

/// What one call to [`DeEsser::process`] measured.
#[derive(Debug, Clone, Copy, Default)]
pub struct Meter {
    /// The highest gain reduction across the channels, in dB (positive).
    pub reduction: f32,
    /// The loudest detection level across the channels, in dBFS.
    pub level: f32,
    /// The threshold in force, in dBFS: the relative threshold resolved against the level.
    pub threshold: f32,
}

/// A stereo (or mono) de-esser. Allocates nothing, so it's safe on the audio thread.
pub struct DeEsser {
    sample_rate: f32,
    settings: Settings,
    channels: [ChannelState; 2],
    attack: f32,
    release: f32,
    reference: f32,
}

/// The one-pole coefficient that settles in `seconds`.
fn coefficient(seconds: f32, sample_rate: f32) -> f32 {
    if seconds <= 0.0 {
        1.0
    } else {
        1.0 - (-1.0 / (seconds * sample_rate)).exp()
    }
}

#[inline]
fn to_db(gain: f32) -> f32 {
    if gain > 1e-6 {
        20.0 * gain.log10()
    } else {
        FLOOR_DB
    }
}

impl DeEsser {
    pub fn new(sample_rate: f32, settings: Settings) -> Self {
        let filters = BandFilters::new(settings.filter, settings.freq, settings.q, sample_rate);
        let channel = ChannelState { filters, envelope: 0.0, mean_square: 0.0 };
        let mut this = Self {
            sample_rate,
            settings,
            channels: [channel; 2],
            attack: 0.0,
            release: 0.0,
            reference: coefficient(REFERENCE_SECONDS, sample_rate),
        };
        this.set_times();
        this
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    fn set_times(&mut self) {
        self.attack = coefficient(self.settings.attack_ms / 1000.0, self.sample_rate);
        self.release = coefficient(self.settings.release_ms / 1000.0, self.sample_rate);
    }

    /// Takes new settings. Retunes the filters only when the band changed.
    pub fn set(&mut self, settings: Settings) {
        let old = self.settings;
        self.settings = settings;
        if (old.filter, old.freq, old.q) != (settings.filter, settings.freq, settings.q) {
            let filters = BandFilters::new(settings.filter, settings.freq, settings.q, self.sample_rate);
            for channel in &mut self.channels {
                channel.filters.retune(&filters);
            }
        }
        if (old.attack_ms, old.release_ms) != (settings.attack_ms, settings.release_ms) {
            self.set_times();
        }
    }

    pub fn reset(&mut self) {
        for channel in &mut self.channels {
            channel.filters.reset();
            channel.envelope = 0.0;
            channel.mean_square = 0.0;
        }
    }

    /// Processes one frame of `samples` (one or two channels) in place, and returns what it
    /// measured.
    #[inline]
    pub fn process(&mut self, samples: &mut [f32]) -> Meter {
        let n = samples.len().min(2);
        let s = self.settings;
        let mut band = [0.0; 2];
        let mut detect = [0.0; 2];
        let mut over = [f32::NEG_INFINITY; 2];
        let mut meter = Meter { reduction: 0.0, level: FLOOR_DB, threshold: s.threshold };
        let mut threshold = f32::NEG_INFINITY;

        for ch in 0..n {
            let x = samples[ch];
            let state = &mut self.channels[ch];
            let (b, d) = state.filters.process(x);
            band[ch] = b;
            detect[ch] = d;

            let rectified = d.abs();
            let k = if rectified > state.envelope { self.attack } else { self.release };
            state.envelope = flush(state.envelope + k * (rectified - state.envelope));
            let level = to_db(state.envelope);

            let channel_threshold = if s.relative {
                state.mean_square = flush(state.mean_square + self.reference * (x * x - state.mean_square));
                // +3 dB so a sine's reference reads its peak, like the detector.
                let reference = 10.0 * state.mean_square.max(1e-15).log10() + 3.0103;
                (reference + s.threshold).max(RELATIVE_FLOOR_DB)
            } else {
                s.threshold
            };
            over[ch] = level - channel_threshold;
            meter.level = meter.level.max(level);
            threshold = threshold.max(channel_threshold);
        }
        meter.threshold = threshold;

        let loudest = over[..n].iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for ch in 0..n {
            let linked = over[ch] + s.link.clamp(0.0, 1.0) * (loudest - over[ch]);
            let reduction = reduction_db(linked, s.ratio, s.depth);
            meter.reduction = meter.reduction.max(reduction);
            let gain = 10f32.powf(-reduction / 20.0);
            samples[ch] = if s.listen {
                detect[ch]
            } else {
                match s.mode {
                    // The correction is flushed too: a tiny reduction times a tiny band is subnormal.
                    ProcessMode::Split => samples[ch] - flush((1.0 - gain) * band[ch]),
                    ProcessMode::Wide => samples[ch] * gain,
                }
            };
        }
        meter
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, amplitude: f32, i: usize) -> f32 {
        amplitude * (TAU * freq * i as f32 / SR).sin()
    }

    /// The amplitude of `freq` in `signal`, from a single-bin DFT over whole periods.
    fn amplitude_at(signal: &[f32], freq: f32) -> f32 {
        let period = SR / freq;
        let len = ((signal.len() as f32 / period).floor() * period) as usize;
        let tail = &signal[signal.len() - len..];
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, &x) in tail.iter().enumerate() {
            let phase = (TAU * freq * i as f32 / SR) as f64;
            re += x as f64 * phase.cos();
            im += x as f64 * phase.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / len as f64) as f32
    }

    fn db(gain: f32) -> f32 {
        20.0 * gain.log10()
    }

    /// Runs one channel of `input` through and returns the output and the last meter reading.
    fn run_mono(settings: Settings, input: &[f32]) -> (Vec<f32>, Meter) {
        let mut de_esser = DeEsser::new(SR, settings);
        let mut meter = Meter::default();
        let output = input
            .iter()
            .map(|&x| {
                let mut frame = [x];
                meter = de_esser.process(&mut frame);
                frame[0]
            })
            .collect();
        (output, meter)
    }

    fn tones(parts: &[(f32, f32)], seconds: f32) -> Vec<f32> {
        (0..(seconds * SR) as usize)
            .map(|i| parts.iter().map(|&(f, a)| sine(f, a, i)).sum())
            .collect()
    }

    /// A deterministic white noise.
    fn noise(len: usize, amplitude: f32) -> Vec<f32> {
        let mut state = 0x1234_5678u32;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                amplitude * (state as f32 / u32::MAX as f32 * 2.0 - 1.0)
            })
            .collect()
    }

    #[test]
    fn the_gain_computer_follows_threshold_ratio_and_depth() {
        assert_eq!(reduction_db(-3.0, 4.0, 12.0), 0.0);
        assert!((reduction_db(8.0, 4.0, 12.0) - 6.0).abs() < 1e-5);
        assert!((reduction_db(8.0, 2.0, 12.0) - 4.0).abs() < 1e-5);
        assert_eq!(reduction_db(40.0, 4.0, 12.0), 12.0);
        assert_eq!(reduction_db(40.0, 1.0, 12.0), 0.0);
    }

    #[test]
    fn reduction_tracks_the_threshold_and_ratio_in_the_audio() {
        // A sine at the band's centre, 18 dB over the threshold: at 4:1 that's 13.5 dB off.
        let settings = Settings { freq: 7_000.0, threshold: -24.0, ratio: 4.0, depth: 30.0, ..Settings::default() };
        let input = tones(&[(7_000.0, 0.5)], 0.5);
        let (output, meter) = run_mono(settings, &input);
        let expected = (-6.02 + 24.0) * 0.75;
        assert!((meter.reduction - expected).abs() < 0.3, "metered {} dB", meter.reduction);
        let measured = db(amplitude_at(&output, 7_000.0) / 0.5);
        assert!((measured + expected).abs() < 0.3, "output down {measured} dB");

        // Halving the ratio's slope halves the reduction.
        let (_, meter) = run_mono(Settings { ratio: 2.0, ..settings }, &input);
        assert!((meter.reduction - expected * 2.0 / 3.0).abs() < 0.3, "metered {} dB", meter.reduction);
    }

    #[test]
    fn depth_limits_the_reduction() {
        let settings = Settings { freq: 7_000.0, threshold: -40.0, ratio: 20.0, depth: 6.0, ..Settings::default() };
        let (output, meter) = run_mono(settings, &tones(&[(7_000.0, 0.5)], 0.5));
        assert!((meter.reduction - 6.0).abs() < 1e-3);
        assert!((db(amplitude_at(&output, 7_000.0) / 0.5) + 6.0).abs() < 0.2);
    }

    #[test]
    fn below_the_threshold_nothing_changes() {
        let settings = Settings { threshold: -10.0, ..Settings::default() };
        let input = tones(&[(6_500.0, 0.1), (300.0, 0.5)], 0.3);
        let (output, meter) = run_mono(settings, &input);
        assert_eq!(meter.reduction, 0.0);
        for (a, b) in input.iter().zip(&output) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn split_band_leaves_content_outside_the_band_alone() {
        for filter in [FilterMode::Band, FilterMode::HighPass] {
            let settings = Settings {
                filter,
                freq: 6_000.0,
                q: 2.0,
                threshold: -40.0,
                depth: 24.0,
                ..Settings::default()
            };
            let input = tones(&[(250.0, 0.5), (1_000.0, 0.3), (9_000.0, 0.5)], 1.0);
            let (output, meter) = run_mono(settings, &input);
            assert!(meter.reduction > 20.0, "{filter:?}: reduced {}", meter.reduction);
            for (freq, amplitude) in [(250.0, 0.5), (1_000.0, 0.3)] {
                let change = db(amplitude_at(&output, freq) / amplitude);
                assert!(change.abs() < 0.25, "{filter:?}: {freq} Hz moved {change} dB");
            }
            if filter == FilterMode::HighPass {
                // Everything well above the frequency is in the band, so it comes down.
                assert!(db(amplitude_at(&output, 9_000.0) / 0.5) < -15.0);
            }
        }
    }

    #[test]
    fn wideband_turns_everything_down_together() {
        let settings = Settings { mode: ProcessMode::Wide, threshold: -40.0, depth: 10.0, ..Settings::default() };
        let input = tones(&[(250.0, 0.3), (6_500.0, 0.5)], 0.5);
        let (output, meter) = run_mono(settings, &input);
        assert!((meter.reduction - 10.0).abs() < 1e-3);
        assert!((db(amplitude_at(&output, 250.0) / 0.3) + 10.0).abs() < 0.2);
    }

    #[test]
    fn the_band_and_its_complement_sum_flat_with_no_reduction() {
        // Depth 0 means no reduction at all, however loud.
        for filter in [FilterMode::Band, FilterMode::HighPass] {
            for mode in [ProcessMode::Split, ProcessMode::Wide] {
                let settings = Settings { filter, mode, threshold: -60.0, depth: 0.0, ..Settings::default() };
                let input = noise(20_000, 0.8);
                let (output, _) = run_mono(settings, &input);
                for (a, b) in input.iter().zip(&output) {
                    assert!((a - b).abs() < 1e-6, "{filter:?} {mode:?}");
                }
            }
        }
    }

    #[test]
    fn split_band_never_boosts_any_frequency() {
        for filter in [FilterMode::Band, FilterMode::HighPass] {
            for q in [0.5, 1.5, 8.0] {
                let filters = BandFilters::new(filter, 5_000.0, q, SR);
                for gain in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    for i in 0..200 {
                        let freq = 20.0 * 1000f32.powf(i as f32 / 199.0);
                        let g = filters.split_gain(freq, SR, gain);
                        assert!(g <= 1.0 + 1e-4, "{filter:?} q {q}: {g} at {freq} Hz, gain {gain}");
                    }
                    let g0 = filters.split_gain(5_000.0, SR, 1.0);
                    assert!((g0 - 1.0).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn the_detection_band_peaks_at_its_frequency() {
        let band = BandFilters::new(FilterMode::Band, 8_000.0, 2.0, SR);
        assert!((band.detect_gain(8_000.0, SR) - 1.0).abs() < 1e-4);
        assert!(band.detect_gain(2_000.0, SR) < 0.2);
        let high = BandFilters::new(FilterMode::HighPass, 4_000.0, 1.0, SR);
        assert!((db(high.detect_gain(4_000.0, SR)) + 3.01).abs() < 0.05);
        assert!(db(high.detect_gain(1_000.0, SR)) < -45.0);
        assert!(db(high.detect_gain(12_000.0, SR)).abs() < 0.2);
    }

    #[test]
    fn the_relative_threshold_ignores_the_overall_level() {
        let settings = Settings { relative: true, threshold: -12.0, depth: 30.0, ..Settings::default() };
        let mut readings = Vec::new();
        for scale in [1.0, 0.1] {
            // A vowel-like low tone with sibilance riding 6 dB below it.
            let input = tones(&[(200.0, 0.8 * scale), (6_500.0, 0.4 * scale)], 1.0);
            let (_, meter) = run_mono(settings, &input);
            readings.push(meter.reduction);
        }
        assert!(readings[0] > 1.0, "reduced {}", readings[0]);
        assert!((readings[0] - readings[1]).abs() < 0.3, "{readings:?}");
    }

    #[test]
    fn listen_outputs_the_detection_signal() {
        let settings = Settings { listen: true, threshold: 0.0, ..Settings::default() };
        let input = tones(&[(200.0, 0.5), (6_500.0, 0.5)], 0.5);
        let (output, _) = run_mono(settings, &input);
        assert!(db(amplitude_at(&output, 200.0) / 0.5) < -25.0);
        assert!(db(amplitude_at(&output, 6_500.0) / 0.5).abs() < 0.1);
    }

    #[test]
    fn stereo_link_shares_the_reduction() {
        for (link, right_down) in [(1.0, true), (0.0, false)] {
            let settings = Settings { threshold: -30.0, depth: 20.0, link, ..Settings::default() };
            let mut de_esser = DeEsser::new(SR, settings);
            let mut right = Vec::new();
            for i in 0..(0.5 * SR) as usize {
                // Sibilance in the left channel only, and a low tone in the right.
                let mut frame = [sine(6_500.0, 0.5, i), sine(6_500.0, 0.001, i) + sine(300.0, 0.5, i)];
                de_esser.process(&mut frame);
                right.push(frame[1]);
            }
            let change = db(amplitude_at(&right, 6_500.0) / 0.001);
            if right_down {
                assert!(change < -15.0, "link {link}: {change} dB");
            } else {
                assert!(change.abs() < 0.1, "link {link}: {change} dB");
            }
        }
    }

    #[test]
    fn retuning_keeps_running_without_a_jump() {
        let mut de_esser = DeEsser::new(SR, Settings::default());
        let mut last = 0.0f32;
        for i in 0..20_000 {
            if i == 10_000 {
                de_esser.set(Settings { freq: 9_000.0, ..Settings::default() });
            }
            let mut frame = [sine(440.0, 0.5, i)];
            de_esser.process(&mut frame);
            if i > 10 {
                assert!((frame[0] - last).abs() < 0.1, "jump at {i}");
            }
            last = frame[0];
        }
    }
}
