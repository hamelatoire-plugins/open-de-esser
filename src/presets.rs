//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, Filter and
//! Mode by their index). Any parameter a preset leaves out goes back to its default, so applying
//! a preset always lands on the same sound. The editor applies them through the host like any
//! other knob move, so they're undoable and automatable, and it shows a preset's name for as
//! long as every parameter still matches it.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

// Filter: 0 = Band, 1 = High-pass. Mode: 0 = Split-band, 1 = Wideband.
pub const PRESETS: [Preset; 7] = [
    Preset {
        name: "Male Vocal",
        description: "Split-band around 5.5 kHz, where a lower voice's esses sit, with a relative threshold so it catches them at any level",
        values: &[
            ("freq", 5_500.0), ("q", 1.5), ("filter", 0.0), ("mode", 0.0),
            ("relative", 1.0), ("rel_threshold", -8.0),
            ("ratio", 5.0), ("depth", 10.0), ("attack", 0.5), ("release", 60.0),
        ],
    },
    Preset {
        name: "Female Vocal",
        description: "Split-band around 7.5 kHz for a higher voice's esses, with a slightly faster release so the consonants stay crisp",
        values: &[
            ("freq", 7_500.0), ("q", 1.5), ("filter", 0.0), ("mode", 0.0),
            ("relative", 1.0), ("rel_threshold", -8.0),
            ("ratio", 5.0), ("depth", 10.0), ("attack", 0.5), ("release", 50.0),
        ],
    },
    Preset {
        name: "Gentle Dialogue",
        description: "A light touch for speech and podcasts: everything above 5 kHz, a low ratio and a few dB at most, so the voice never lisps",
        values: &[
            ("freq", 5_000.0), ("filter", 1.0), ("mode", 0.0),
            ("relative", 1.0), ("rel_threshold", -4.0),
            ("ratio", 2.5), ("depth", 6.0), ("attack", 1.0), ("release", 80.0),
        ],
    },
    Preset {
        name: "Harsh Sibilance",
        description: "For bright, spitty recordings: a narrower band, a low threshold, a high ratio and up to 18 dB off the esses, fast",
        values: &[
            ("freq", 6_500.0), ("q", 2.5), ("filter", 0.0), ("mode", 0.0),
            ("relative", 1.0), ("rel_threshold", -12.0),
            ("ratio", 10.0), ("depth", 18.0), ("attack", 0.2), ("release", 40.0),
        ],
    },
    Preset {
        name: "Wideband Vocal",
        description: "Turns the whole voice down for a moment on each ess, which keeps its tone the same; a smaller depth stops it ducking",
        values: &[
            ("freq", 6_000.0), ("q", 1.2), ("filter", 0.0), ("mode", 1.0),
            ("relative", 1.0), ("rel_threshold", -6.0),
            ("ratio", 4.0), ("depth", 6.0), ("attack", 0.5), ("release", 70.0),
        ],
    },
    Preset {
        name: "Cymbal Tamer",
        description: "Softens splashy cymbals and hi-hats on overheads or a mix: everything above 8 kHz, a slower attack to keep the stick, a longer release",
        values: &[
            ("freq", 8_000.0), ("filter", 1.0), ("mode", 0.0),
            ("threshold", -30.0),
            ("ratio", 3.0), ("depth", 8.0), ("attack", 2.0), ("release", 120.0),
        ],
    },
    Preset {
        name: "Fret Squeak",
        description: "Catches string squeaks on acoustic guitar as fingers slide: a band around 3 kHz, cut only while a squeak pokes out",
        values: &[
            ("freq", 3_200.0), ("q", 2.0), ("filter", 0.0), ("mode", 0.0),
            ("relative", 1.0), ("rel_threshold", -10.0),
            ("ratio", 6.0), ("depth", 12.0), ("attack", 1.0), ("release", 80.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: Listen, which is for finding the sibilance,
/// not part of the sound.
pub const KEPT: [&str; 1] = ["listen"];

impl Preset {
    /// The normalized value this preset gives the parameter, or `None` for one it keeps.
    ///
    /// # Safety
    ///
    /// `param` must point into parameters that are still alive.
    pub unsafe fn target(&self, id: &str, param: ParamPtr) -> Option<f32> {
        if KEPT.contains(&id) {
            return None;
        }
        unsafe {
            Some(match self.values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => param.preview_normalized(plain),
                None => param.default_normalized_value(),
            })
        }
    }

    /// Whether every parameter matches this preset.
    pub fn matches(&self, params: &dyn Params) -> bool {
        params.param_map().into_iter().all(|(id, ptr, _)| unsafe {
            self.target(&id, ptr).is_none_or(|t| (ptr.unmodulated_normalized_value() - t).abs() < 1e-4)
        })
    }

    /// Sets every parameter through the host, as one gesture per parameter.
    pub fn apply(&self, params: &dyn Params, gui: &GuiContext) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = self.target(&id, ptr) {
                    gui.raw_begin_set_parameter(ptr);
                    gui.raw_set_parameter_normalized(ptr, t);
                    gui.raw_end_set_parameter(ptr);
                }
            }
        }
    }
}

/// The preset the parameters match, if any.
pub fn current(params: &dyn Params) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.matches(params))
}
