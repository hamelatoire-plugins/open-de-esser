---
status: accepted (built)
---

# Factory presets

A PRESET menu in the header, after the Mode, Filter and Relative switches, offers starting points: Male Vocal, Female Vocal, Gentle Dialogue, Harsh Sibilance, Wideband Vocal, Cymbal Tamer and Fret Squeak. They live in `src/presets.rs` as lists of parameter values by ID, in plain units (switches 0 or 1, Filter and Mode by their index).

- **A preset sets every parameter except the kept ones.** Any parameter a preset doesn't list goes back to its default, so a preset always lands on the same sound whatever was set before. The only kept one (`KEPT`) is Listen, which is for finding the sibilance, not part of the sound. Stereo link is not kept: every preset leaves it at its default of 100%, but it's part of how a preset sounds.
- **Presets go through the host.** Applying one sets each parameter with a begin/set/end gesture through the `GuiContext`, like a knob move, so the host can undo it and records it as automation.
- **The menu shows "Custom" once a knob moves.** It shows the name of the preset every parameter still matches, or "Custom" when none does. Turning Listen on doesn't count. Hovering a preset shows what it's for.
- **Most presets use the relative threshold**, so they work whatever level the track comes in at. Cymbal Tamer uses an absolute threshold, since cymbals on overheads or a mix don't have a steady full-band level to follow.

## Considered Options

- **Host presets only (CLAP/VST3 preset files):** each host shows them differently and some not at all; the menu is the same everywhere. Hosts can still save their own presets as usual.
- **Leave unlisted parameters alone:** a preset would sound different depending on what was set before, and the menu couldn't tell whether it still applies.
- **Set the parameters directly instead of through the host:** the host wouldn't know they changed, so undo, automation and the host's display would be out of step.

## Consequences

- A new parameter goes back to its default whenever a preset is applied. Give it a value in the presets that need one, or add it to `KEPT`.
- `nan_free_through_every_preset`, `presets_name_real_parameters_in_range` and `an_applied_preset_is_recognised_until_a_knob_moves` in `src/tests.rs` cover the presets; how they sound still needs listening to.
- The factory part of the menu isn't saved: it's worked out from the parameters, so a session reopens on the preset it still matches. The selected user preset's name is saved (ADR 0014).
