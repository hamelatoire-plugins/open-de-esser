//! Tests of the plugin's parameters and factory presets. The DSP's own tests are in
//! `deesser.rs`.

use crate::deesser::DeEsser;
use crate::presets::{self, Preset};
use crate::{DeEsserParams, Filter};
use nice_plug::prelude::*;
use std::f32::consts::TAU;
use std::sync::atomic::Ordering;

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

#[test]
fn simple_view_flags_hidden_controls_that_shape_the_sound() {
    let params = DeEsserParams::default();
    assert!(params.hidden_changes().is_empty());
    // Q means nothing while the filter is a high-pass.
    set_plain(&params.filter, Filter::HighPass);
    set_plain(&params.q, 4.0);
    assert_eq!(params.hidden_changes(), ["Filter"]);
    set_plain(&params.filter, Filter::Band);
    set_plain(&params.release, 120.0);
    assert_eq!(params.hidden_changes(), ["Q", "Release"]);
    // Controls the simple view shows don't count.
    set_plain(&params.freq, 8_000.0);
    set_plain(&params.threshold, -40.0);
    set_plain(&params.depth, 20.0);
    set_plain(&params.relative, true);
    set_plain(&params.listen, true);
    assert_eq!(params.hidden_changes().len(), 2);
}

#[test]
fn the_view_is_saved_with_the_session() {
    let params = DeEsserParams::default();
    params.advanced_view.store(true, Ordering::Relaxed);
    let saved = params.serialize_fields();
    let loaded = DeEsserParams::default();
    assert!(!loaded.advanced_view.load(Ordering::Relaxed));
    loaded.deserialize_fields(&saved);
    assert!(loaded.advanced_view.load(Ordering::Relaxed));
}

/// Every value a parameter prints reads back to the same value (clap-validator's
/// `param-conversions`, ADR 0020).
#[test]
fn every_parameter_reads_back_what_it_prints() {
    let params = DeEsserParams::default();
    for (id, ptr, _) in params.param_map() {
        for step in 0..=10 {
            let normalized = step as f32 / 10.0;
            // SAFETY: the parameters outlive the call, and nothing else reads them meanwhile.
            let text = unsafe { ptr.normalized_value_to_string(normalized, true) };
            let back = unsafe { ptr.string_to_normalized_value(&text) };
            let back = back.unwrap_or_else(|| panic!("{id}: can't read back '{text}'"));
            // The printed text rounds, so compare what it prints again.
            let again = unsafe { ptr.normalized_value_to_string(back, true) };
            assert_eq!(text, again, "{id}");
        }
    }
}
