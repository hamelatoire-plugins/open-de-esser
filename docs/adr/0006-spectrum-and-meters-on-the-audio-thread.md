---
status: accepted (built)
---

# The spectra and meters are measured on the audio thread

The editor shows the input and output spectra, the detection level against the threshold, the gain reduction and ten seconds of reduction history. As in Open Spectrum Analyzer, two spectrum analyzers (an FFT of about 170 ms, 60 times a second each) run on the audio thread only while the window is open, allocate everything in `activate()`, and hand their averaged spectra over through a `Mutex` the audio thread only ever `try_lock`s. The gain reduction and the detection level go through atomics that the audio thread raises to the block's highest value and the editor swaps back each frame, so short peaks between frames aren't missed. The history lives in the editor, one column per 1/60 s holding the most reduction seen in it.

The detection band and the live cut are drawn from the same filter code the DSP runs (`BandFilters::detect_gain` and `split_gain`), so the picture can't drift from what's applied.

## Considered Options

- **A ring buffer of gain values for the history:** exact per-sample history, but the editor only draws 60 columns a second anyway.
- **Analyzing only the input:** half the CPU, but then the spectrum can't show what was taken out.

## Consequences

- Nothing on the audio thread may wait for the lock, allocate or block. Test with a debug build (`assert_process_allocs`) after touching `process`.
- The history pauses while the window is closed and picks up when it reopens.
