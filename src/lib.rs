use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub mod accessibility;
pub mod deesser;
pub mod display;
mod editor;
pub mod presets;
pub mod spectrum;
pub mod update_check;
pub mod user_presets;

use deesser::{DeEsser, FilterMode, ProcessMode, Settings, FLOOR_DB};
use spectrum::SpectrumAnalyzer;

/// The latest spectra before and after the de-esser, copied out of the audio thread for the
/// editor.
#[derive(Default)]
pub struct SpectrumFrame {
    /// Averaged power per bin of the input, where 1.0 is a full-scale sine.
    pub input: Vec<f32>,
    /// The same for the output.
    pub output: Vec<f32>,
    pub bins: usize,
    pub bin_hz: f32,
    /// Counts up with each new frame, so the editor knows when one arrives.
    pub generation: u64,
}

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The audio thread only ever `try_lock`s this and skips a frame if the editor holds it.
    pub spectrum: Mutex<SpectrumFrame>,
    /// The most gain reduction since the editor last took it, in dB.
    pub reduction: AtomicF32,
    /// The loudest detection level since the editor last took it, in dBFS.
    pub level: AtomicF32,
    /// The threshold in force, in dBFS, which moves with the signal in relative mode.
    pub threshold: AtomicF32,
    pub sample_rate: AtomicF32,
    pub generation: AtomicU64,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    #[id = "band"]
    #[name = "Band"]
    Band,
    #[id = "highpass"]
    #[name = "High-pass"]
    HighPass,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[id = "split"]
    #[name = "Split-band"]
    Split,
    #[id = "wide"]
    #[name = "Wideband"]
    Wide,
}

#[derive(Params)]
pub struct DeEsserParams {
    /// Whether the editor shows every control or only the main ones (ADR 0012). Saved with
    /// the session but not a parameter: it changes nothing in the sound.
    #[persist = "advanced_view"]
    pub advanced_view: Arc<AtomicBool>,

    /// The detection frequency.
    #[id = "freq"]
    pub freq: FloatParam,

    /// The band's width, in band mode.
    #[id = "q"]
    pub q: FloatParam,

    #[id = "filter"]
    pub filter: EnumParam<Filter>,

    #[id = "mode"]
    pub mode: EnumParam<Mode>,

    /// The absolute threshold in dBFS.
    #[id = "threshold"]
    pub threshold: FloatParam,

    /// Follow the overall level instead of a fixed threshold.
    #[id = "relative"]
    pub relative: BoolParam,

    /// The threshold relative to the full-band level, used when `relative` is on.
    #[id = "rel_threshold"]
    pub relative_threshold: FloatParam,

    #[id = "ratio"]
    pub ratio: FloatParam,

    /// The most the de-esser ever takes off.
    #[id = "depth"]
    pub depth: FloatParam,

    #[id = "attack"]
    pub attack: FloatParam,

    #[id = "release"]
    pub release: FloatParam,

    /// How much the channels share their detection.
    #[id = "link"]
    pub link: FloatParam,

    /// Outputs the detection signal, to hear what the de-esser reacts to.
    #[id = "listen"]
    pub listen: BoolParam,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

fn format_hz(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

fn parse_hz(text: &str) -> Option<f32> {
    let text = text.trim().to_lowercase();
    let (number, scale) = if let Some(k) = text.strip_suffix("khz").or_else(|| text.strip_suffix('k')) {
        (k, 1000.0)
    } else {
        (text.strip_suffix("hz").unwrap_or(&text), 1.0)
    };
    number.trim().parse::<f32>().ok().map(|v| v * scale)
}

/// Reads a ratio as written (`4:1`) or as a bare number.
fn parse_ratio(text: &str) -> Option<f32> {
    let text = text.trim();
    text.strip_suffix(":1").unwrap_or(text).trim().parse().ok()
}

/// Reads milliseconds as written (`0.50 ms`), or seconds (`0.5 s`), or a bare number of ms.
fn parse_ms(text: &str) -> Option<f32> {
    let text = text.trim().to_lowercase();
    if let Some(ms) = text.strip_suffix("ms") {
        ms.trim().parse().ok()
    } else if let Some(s) = text.strip_suffix('s') {
        s.trim().parse::<f32>().ok().map(|v| v * 1000.0)
    } else {
        text.parse().ok()
    }
}

fn format_ms(ms: f32) -> String {
    if ms < 10.0 {
        format!("{ms:.2} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

impl Default for DeEsserParams {
    fn default() -> Self {
        let defaults = Settings::default();
        Self {
            advanced_view: Arc::new(AtomicBool::new(false)),
            freq: FloatParam::new(
                "Frequency",
                defaults.freq,
                FloatRange::Skewed {
                    min: deesser::MIN_FREQ,
                    max: deesser::MAX_FREQ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_step_size(10.0)
            .with_value_to_string(Arc::new(format_hz))
            .with_string_to_value(Arc::new(parse_hz)),
            q: FloatParam::new(
                "Q",
                defaults.q,
                FloatRange::Skewed { min: 0.5, max: 8.0, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_step_size(0.01),
            filter: EnumParam::new("Filter", Filter::Band),
            mode: EnumParam::new("Mode", Mode::Split),
            threshold: FloatParam::new("Threshold", defaults.threshold, FloatRange::Linear { min: -60.0, max: 0.0 })
                .with_step_size(0.1)
                .with_unit(" dB"),
            relative: BoolParam::new("Relative Threshold", false),
            relative_threshold: FloatParam::new(
                "Relative Threshold Level",
                -6.0,
                FloatRange::Linear { min: -30.0, max: 12.0 },
            )
            .with_step_size(0.1)
            .with_unit(" dB rel"),
            ratio: FloatParam::new(
                "Ratio",
                defaults.ratio,
                FloatRange::Skewed { min: 1.0, max: 20.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_step_size(0.1)
            .with_value_to_string(Arc::new(|r| format!("{r:.1}:1")))
            .with_string_to_value(Arc::new(parse_ratio)),
            depth: FloatParam::new("Depth", defaults.depth, FloatRange::Linear { min: 0.0, max: 30.0 })
                .with_step_size(0.1)
                .with_unit(" dB"),
            attack: FloatParam::new(
                "Attack",
                defaults.attack_ms,
                FloatRange::Skewed { min: 0.05, max: 20.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_step_size(0.01)
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_ms)),
            release: FloatParam::new(
                "Release",
                defaults.release_ms,
                FloatRange::Skewed { min: 5.0, max: 500.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_step_size(1.0)
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_ms)),
            link: FloatParam::new("Stereo Link", defaults.link * 100.0, FloatRange::Linear { min: 0.0, max: 100.0 })
                .with_step_size(1.0)
                .with_unit(" %"),
            listen: BoolParam::new("Listen", false),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl DeEsserParams {
    /// The names of the controls only the advanced view shows that are away from their
    /// defaults, so the simple view can say that something it hides is shaping the sound.
    /// Q only counts in band mode, since the high-pass filter doesn't use it.
    pub fn hidden_changes(&self) -> Vec<&'static str> {
        fn changed<P: Param>(param: &P) -> bool {
            param.unmodulated_normalized_value() != param.default_normalized_value()
        }
        [
            ("Mode", changed(&self.mode)),
            ("Filter", changed(&self.filter)),
            ("Q", self.filter.value() == Filter::Band && changed(&self.q)),
            ("Ratio", changed(&self.ratio)),
            ("Attack", changed(&self.attack)),
            ("Release", changed(&self.release)),
            ("Stereo link", changed(&self.link)),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect()
    }

    /// The settings the DSP runs with now.
    pub fn settings(&self) -> Settings {
        let relative = self.relative.value();
        Settings {
            filter: match self.filter.value() {
                Filter::Band => FilterMode::Band,
                Filter::HighPass => FilterMode::HighPass,
            },
            mode: match self.mode.value() {
                Mode::Split => ProcessMode::Split,
                Mode::Wide => ProcessMode::Wide,
            },
            freq: self.freq.value(),
            q: self.q.value(),
            threshold: if relative { self.relative_threshold.value() } else { self.threshold.value() },
            relative,
            ratio: self.ratio.value(),
            depth: self.depth.value(),
            attack_ms: self.attack.value(),
            release_ms: self.release.value(),
            link: self.link.value() / 100.0,
            listen: self.listen.value(),
        }
    }
}

pub struct DeEsserPlugin {
    params: Arc<DeEsserParams>,
    shared: Arc<Shared>,
    editor_state: Arc<EguiEditorState>,

    /// Created in `activate()`, once the sample rate is known.
    de_esser: Option<DeEsser>,
    input_analyzer: Option<SpectrumAnalyzer>,
    output_analyzer: Option<SpectrumAnalyzer>,
}

/// The averaging time of the spectra, in seconds.
const SPECTRUM_AVERAGING: f32 = 0.25;

impl Default for DeEsserPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(DeEsserParams::default()),
            shared: Arc::new(Shared {
                spectrum: Mutex::new(SpectrumFrame::default()),
                reduction: AtomicF32::new(0.0),
                level: AtomicF32::new(FLOOR_DB),
                threshold: AtomicF32::new(Settings::default().threshold),
                sample_rate: AtomicF32::new(48_000.0),
                generation: AtomicU64::new(0),
            }),
            editor_state: editor::default_state(),
            de_esser: None,
            input_analyzer: None,
            output_analyzer: None,
        }
    }
}

impl DeEsserPlugin {
    fn publish_spectrum(&self) {
        let (Some(input), Some(output)) = (self.input_analyzer.as_ref(), self.output_analyzer.as_ref()) else {
            return;
        };
        // Never wait for the editor here: it's fine to skip a frame.
        if let Ok(mut frame) = self.shared.spectrum.try_lock() {
            let bins = input.bins();
            if frame.input.len() >= bins && frame.output.len() >= bins {
                frame.input[..bins].copy_from_slice(input.averaged());
                frame.output[..bins].copy_from_slice(output.averaged());
                frame.bins = bins;
                frame.bin_hz = input.bin_hz();
                frame.generation = self.shared.generation.fetch_add(1, Ordering::Relaxed) + 1;
            }
        }
    }
}

/// Raises `atomic` to `value` if it's higher. Only the audio thread raises it and only the
/// editor lowers it, so a load and a store are enough.
fn raise(atomic: &AtomicF32, value: f32) {
    if value > atomic.load(Ordering::Relaxed) {
        atomic.store(value, Ordering::Relaxed);
    }
}

impl Plugin for DeEsserPlugin {
    const NAME: &'static str = "Open De-Esser";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let sample_rate = buffer_config.sample_rate;
        let input = SpectrumAnalyzer::new(sample_rate);
        {
            let mut frame = self.shared.spectrum.lock().unwrap_or_else(|e| e.into_inner());
            frame.input = vec![spectrum::POWER_FLOOR; input.max_bins()];
            frame.output = frame.input.clone();
            frame.bins = input.bins();
            frame.bin_hz = input.bin_hz();
        }
        self.input_analyzer = Some(input);
        self.output_analyzer = Some(SpectrumAnalyzer::new(sample_rate));
        self.de_esser = Some(DeEsser::new(sample_rate, self.params.settings()));
        self.shared.sample_rate.store(sample_rate, Ordering::Relaxed);
        true
    }

    fn reset(&mut self) {
        if let Some(de_esser) = self.de_esser.as_mut() {
            de_esser.reset();
        }
        for analyzer in [&mut self.input_analyzer, &mut self.output_analyzer].into_iter().flatten() {
            analyzer.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(de_esser) = self.de_esser.as_mut() else {
            return ProcessStatus::Normal;
        };
        de_esser.set(self.params.settings());
        // Measuring the spectra only matters while someone can see them.
        let analyze = self.editor_state.is_open();

        let mut reduction = 0.0f32;
        let mut level = FLOOR_DB;
        let mut threshold = f32::NEG_INFINITY;
        let mut publish = false;
        for mut samples in buffer.iter_samples() {
            let n = samples.len().min(2);
            let mut frame = [0.0f32; 2];
            for (ch, value) in frame.iter_mut().enumerate().take(n) {
                *value = samples.get_mut(ch).map_or(0.0, |s| *s);
            }
            let input_mid = if n == 2 { 0.5 * (frame[0] + frame[1]) } else { frame[0] };
            let meter = de_esser.process(&mut frame[..n]);
            for (ch, value) in frame.iter().enumerate().take(n) {
                if let Some(s) = samples.get_mut(ch) {
                    *s = *value;
                }
            }
            reduction = reduction.max(meter.reduction);
            level = level.max(meter.level);
            threshold = meter.threshold;

            if analyze {
                let output_mid = if n == 2 { 0.5 * (frame[0] + frame[1]) } else { frame[0] };
                if let (Some(input), Some(output)) = (self.input_analyzer.as_mut(), self.output_analyzer.as_mut()) {
                    output.push(output_mid, SPECTRUM_AVERAGING);
                    publish |= input.push(input_mid, SPECTRUM_AVERAGING);
                }
            }
        }
        if publish {
            self.publish_spectrum();
        }
        raise(&self.shared.reduction, reduction);
        raise(&self.shared.level, level);
        if threshold.is_finite() {
            self.shared.threshold.store(threshold, Ordering::Relaxed);
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for DeEsserPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.de-esser";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A de-esser with split-band and wideband modes");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Deesser,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for DeEsserPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireDeEss";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod tests;

nice_export_clap!(DeEsserPlugin);
nice_export_vst3!(DeEsserPlugin);
