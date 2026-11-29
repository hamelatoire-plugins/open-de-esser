---
status: accepted (built)
---

# Rust and nice-plug for the plugin

The de-esser ships as VST3 and CLAP plugins for Windows, macOS and Linux. We chose Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug), the RustAudio community's maintained fork of nih-plug, and an egui editor through nice-plug-egui. It's the same stack as the other plugins in the family (Open Guitar Tuner, Open Spectrum Analyzer, Open Stereo Expander and the rest), so they share their build, release and installer setup. nice-plug builds both formats and a standalone app from one crate. The spectrum code (`src/spectrum.rs`, `src/display.rs`) is taken from Open Spectrum Analyzer.

## Considered Options

- **JUCE (C++):** the industry standard, with AU and AAX and the fewest host surprises, but C++ and a heavy framework for a handful of biquads and a gain computer.

## Consequences

- No native AU or AAX. The Audio Unit is the CLAP wrapped by clap-wrapper ([ADR 0010](0010-audio-unit-through-clap-wrapper.md)).
- nice-plug isn't on crates.io, so it's pinned to a git commit on Codeberg in `Cargo.toml`, the same commit as the other plugins. egui is a direct dependency, kept on the version nice-plug-egui uses (0.37).
- The `unsafe_standalone_dpi_fix` feature fixes window scaling in the Windows standalone; it's safe here because the plugin doesn't host other plugins.
