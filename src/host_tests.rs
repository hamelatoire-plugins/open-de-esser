//! Host compatibility checks (ADR 0017). Test-only.
//!
//! Each run drives the de-esser the way `DeEsserPlugin::process` does: per host block the
//! settings are set, then the frames are processed one at a time.

use crate::deesser::{DeEsser, ProcessMode, Settings};
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;

/// Bursts of a 6 kHz tone over a low note, so the de-esser cuts and recovers.
fn input(sr: f32) -> Vec<[f32; 2]> {
    (0..sr as usize)
        .map(|n| {
            let t = n as f32 / sr;
            let burst = if (n / 3_000) % 2 == 0 { 0.6 } else { 0.02 };
            let x = burst * (TAU * 6_000.0 * t).sin() + 0.2 * (TAU * 220.0 * t).sin();
            [x, 0.7 * x]
        })
        .collect()
}

fn run(sr: f32, input: &[[f32; 2]], channels: usize, host_block: usize, settings: Settings) -> Vec<[f32; 2]> {
    let mut de_esser = DeEsser::new(sr, settings);
    let mut out = input.to_vec();
    for block in out.chunks_mut(host_block) {
        de_esser.set(settings);
        for frame in block {
            de_esser.process(&mut frame[..channels]);
        }
    }
    out
}

/// The output must not depend on the host's buffer size.
#[test]
fn block_size_does_not_change_the_output() {
    let input = input(SR);
    for mode in [ProcessMode::Split, ProcessMode::Wide] {
        for relative in [false, true] {
            let settings = Settings { mode, relative, threshold: if relative { -6.0 } else { -30.0 }, ..Settings::default() };
            for channels in [1, 2] {
                let reference = run(SR, &input, channels, input.len(), settings);
                assert!(reference != input, "{mode:?} relative {relative}: nothing happened");
                for host_block in [1, 7, 64, 100, 441, 480, 512, 1024, 4096] {
                    let out = run(SR, &input, channels, host_block, settings);
                    assert!(out == reference, "{mode:?}, relative {relative}, {channels} ch, block {host_block}");
                }
            }
        }
    }
}

#[test]
fn every_common_sample_rate_stays_finite() {
    for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
        let out = run(sr, &input(sr), 2, 512, Settings::default());
        assert!(out.iter().flatten().all(|x| x.is_finite()), "{sr} Hz");
        assert!(out.iter().any(|f| f[0] != 0.0), "{sr} Hz");
    }
}
