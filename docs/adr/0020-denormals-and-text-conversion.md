---
status: accepted
---

# Flush denormals, and read back every parameter's text

The `validate` job (ADR 0017) ran `clap-validator` on the Linux CLAP and found three failures and a warning. All four were real faults in the plugin, not the runner:

- **`process-sleep-constant-mask` and `process-sleep-process-status`:** after the input went silent, the output held subnormal samples (for example -9.4e-39 at sample 311). The filters' states, the envelope and the split-band correction `(1 - g) * band` all decay exponentially and never reach zero.
- **`process-audio-denormals` (warning):** processing denormals took 2.1 times as long, for the same reason.
- **`param-conversions`:** Ratio, Attack and Release printed text (`4.0:1`, `0.50 ms`) that the plugin couldn't read back, so a host's text entry failed. Frequency already had a parser.

## Decision

- Anything under 1e-20 (-400 dB) is flushed to zero in the biquads' states, the envelope, the mean square and the split-band correction (`flush` in `src/deesser.rs`). Nothing audible changes, and split-band is still exactly `x` when there is no reduction.
- Ratio, Attack and Release read back their own text (`4:1`, `0.5 ms`, `0.5 s` or a bare number).
- The tests `a_silent_tail_decays_to_zero_not_to_subnormals` and `every_parameter_reads_back_what_it_prints` hold both.

## Also

The Windows `validate` job failed before testing anything, because Git Bash on the runner has no `unzip`. It now uses `7z`.
