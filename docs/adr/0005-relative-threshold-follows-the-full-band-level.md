---
status: accepted (built)
---

# The relative threshold follows the full-band level

A fixed threshold catches too much on loud lines and too little on quiet ones. With **Relative** on, the threshold in force is the full-band level plus the relative threshold setting (-30 to +12 dB), so the band's level is compared with the signal's, not with full scale. The full-band level is each channel's mean square averaged over 300 ms, plus 3 dB so a sine reads its peak like the detector does. The threshold never goes below -60 dBFS, so noise and room tone in pauses aren't de-essed.

The relative setting is a parameter of its own (`rel_threshold`) rather than a second meaning of the absolute threshold, so switching modes doesn't throw away either setting and automation always means one thing.

## Considered Options

- **The same threshold parameter, read as relative in relative mode:** one knob fewer, but its value would mean something different depending on another switch.
- **A faster reference:** follows the voice more closely, but then a long "s" raises the reference itself and lets itself through.

## Consequences

- The knob row shows the threshold that's in use: the absolute one, or the relative one with a "dB rel" unit.
- A test feeds the same material at two levels 20 dB apart and checks that the reduction is the same.
