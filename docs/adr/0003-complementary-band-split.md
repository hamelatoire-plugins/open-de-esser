---
status: accepted (built)
---

# Split-band mode subtracts a scaled band, so it's transparent at no reduction

Split-band mode must turn down only the sibilant band, and with no reduction it must give back the input unchanged. The band is split off with a complementary pair, `band(x)` and `x - band(x)`, and the output is

    out = x - (1 - g) * band(x)

where `g` is the gain the detector asks for (1 for no reduction). At `g = 1` the output is the input sample for sample, whatever the filters do. In **Band** mode, `band` is an RBJ band-pass with a 0 dB peak at the frequency and the chosen Q, so full reduction becomes a notch and anything in between a bell cut. In **High-pass** mode, `band` is `x - lp(x)` with `lp` a 4th-order Butterworth low-pass at the frequency, so the output is `g*x + (1 - g)*lp(x)`. In both, the response never rises above 0 dB at any frequency, since it's a mix of the input with a filter whose gain is at most 1 (the tests sweep this).

Wideband mode multiplies the whole signal by `g`.

The detector listens to the band itself in Band mode, and to a separate 4th-order Butterworth high-pass in High-pass mode, because the complement `x - lp(x)` has a bump at the corner and a gentler skirt, which would let loud low vowels trigger it. **Listen** outputs the detection signal, so what you hear is what the detector reacts to.

## Considered Options

- **A dynamic bell or shelf whose gain follows the reduction:** also transparent at 0 dB, but the coefficients have to be recomputed every sample as the gain moves, and a shelf's shape changes with its gain.
- **A Linkwitz-Riley crossover:** sums flat in magnitude but not in phase, so the output at no reduction would be an all-pass copy of the input rather than the input.
- **A linear-phase FFT split:** no phase shift in the band, but it adds latency, which a de-esser on a vocal shouldn't need.

## Consequences

- Below the band, split-band mode isn't exactly untouched while it reduces: the band filters still pass a little there, with a phase shift. The tests hold content an octave or more away to within 0.25 dB at full reduction.
- In High-pass mode the cut eases in over about an octave above the frequency (about -14 dB at 1.5 times the frequency at full reduction), so set the frequency a little below the sibilance.
