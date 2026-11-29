---
status: accepted (built)
---

# A peak envelope and a hard-knee gain computer in dB

Each channel's detection signal is rectified and followed by a one-pole peak envelope with separate attack and release times. Its level in dBFS goes into a hard-knee gain computer:

    reduction = min(depth, max(0, level - threshold) * (1 - 1/ratio))

so a sine at the band's centre reads its own peak, and the reduction is the textbook compressor curve, capped at **Depth**. The tests check this against the formula, both in the meter and in the audio. Stereo link moves each channel's overshoot (level minus threshold, in dB) toward the louder channel's by the **Link** amount, so at 100% both channels get the same reduction and the image doesn't shift.

## Considered Options

- **RMS detection:** smoother, but sibilance is short and peaky, and an RMS window long enough to be smooth reacts late.
- **A soft knee:** gentler around the threshold, but one more control, and the ratio and depth already shape how hard it bites.
- **Lookahead:** catches the very start of an "s" but adds latency; the attack goes down to 0.05 ms instead.

## Consequences

- The level is in dBFS peak, so a full-scale sine reads 0 dB. The level meter in the editor uses the same scale, with the threshold in force drawn across it.
- The gain follows the envelope directly, with no extra smoothing, so very short release times can add some distortion, as on any fast compressor.
