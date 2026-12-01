//! Tests of the plugin's parameters and factory presets. The DSP's own tests are in
//! `deesser.rs`.

use crate::deesser::DeEsser;
use crate::presets::{self, Preset};
use crate::{DeEsserParams, Filter};
use nice_plug::prelude::*;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;

/// Sets every parameter a preset sets, the way a host does.
fn load(params: &DeEsserParams, preset: &Preset) {
    for (id, ptr, _) in params.param_map() {
        // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
        unsafe {
            if let Some(t) = preset.target(&id, ptr) {
                ptr._internal_set_normalized_value(t);
            }
        }
    }
}

fn set_plain<P: Param>(param: &P, value: P::Plain) {
    let ptr = param.as_ptr();
    // SAFETY: as in `load`.
    unsafe { ptr._internal_set_normalized_value(param.preview_normalized(value)) };
}

#[test]
fn nan_free_through_every_preset() {
    for preset in &presets::PRESETS {
        let params = DeEsserParams::default();
        load(&params, preset);
        let settings = params.settings();
        // A tone the detector hears, in bursts with quiet gaps, so every preset cuts and
        // recovers.
        let freq = match params.filter.value() {
            Filter::Band => settings.freq,
            Filter::HighPass => settings.freq * 1.5,
        };
        let mut de_esser = DeEsser::new(SR, settings);
        let mut deepest = 0.0f32;
        for i in 0..96_000 {
            let burst = if (i / 6_000) % 2 == 0 { 0.7 } else { 0.01 };
            let x = burst * (TAU * freq * i as f32 / SR).sin();
            let mut frame = [x, -0.5 * x];
            let meter = de_esser.process(&mut frame);
            assert!(frame.iter().all(|v| v.is_finite()), "{}: {frame:?} at {i}", preset.name);
            deepest = deepest.max(meter.reduction);
        }
        assert!(deepest > 1.0, "{} never cuts: {deepest} dB", preset.name);
    }
}

#[test]
fn presets_name_real_parameters_in_range() {
    let params = DeEsserParams::default();
    let map = params.param_map();
    let names: Vec<_> = presets::PRESETS.iter().map(|p| p.name).collect();
    let unique: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(names.len(), unique.len(), "{names:?}");
    for preset in &presets::PRESETS {
        for &(id, plain) in preset.values {
            assert!(!presets::KEPT.contains(&id), "{}: sets kept {id}", preset.name);
            let (_, ptr, _) = map
                .iter()
                .find(|(i, _, _)| i == id)
                .unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
            let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
            assert!(
                (back - plain).abs() <= plain.abs() * 1e-3 + 1e-3,
                "{}: {id} = {plain} comes back as {back}",
                preset.name
            );
        }
    }
}

#[test]
fn an_applied_preset_is_recognised_until_a_knob_moves() {
    let params = DeEsserParams::default();
    assert!(presets::current(&params).is_none());
    for preset in &presets::PRESETS {
        load(&params, preset);
        assert_eq!(presets::current(&params).map(|p| p.name), Some(preset.name));
        // The kept control doesn't count.
        set_plain(&params.listen, true);
        assert_eq!(presets::current(&params).map(|p| p.name), Some(preset.name));
        set_plain(&params.listen, false);
    }
    set_plain(&params.depth, 21.3);
    assert!(presets::current(&params).is_none());
}
