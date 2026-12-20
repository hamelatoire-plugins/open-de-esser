---
status: accepted
---

# Block-size independence, latency and validators

Ports Open Bass Pedalboard's ADR 0069, ADR 0078 and its block-size fix.

## Findings

- **Block size.** The de-esser processes one frame at a time and takes its settings once per host block, so with settings that don't change, the output is identical at any block size. The pedalboard's fault (an order change made at the end of a chunk) has no counterpart here, so no DSP changed. `src/host_tests.rs` holds this, including 441 and 480 frames.
- **Automation is still per block.** A parameter changed by the host takes effect at the next block, unsmoothed. That is how the plugin already behaved and isn't changed here.
- **Latency.** The de-esser adds none and never reports any, so the CLAP rule that latency changes only in `activate` (the reason for ADR 0078) is already met. A future feature that adds latency must report it from `activate` only.

## Validators

A `validate` job runs `clap-validator` 0.4.1 on the CLAP (Windows and Linux) and `pluginval` 1.0.4 at strictness 5 on the VST3 (Windows). It is not one of the ruleset's required checks and has `continue-on-error`. `auval` stays in the macOS job.
