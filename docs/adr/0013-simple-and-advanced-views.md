---
status: accepted (built)
---

# Simple and advanced views

The window has two views, picked with SIMPLE and ADVANCED at the top. It follows the other plugins in the family (Open Compressor's ADR 0012).

- **Simple** (the default) shows Frequency, Threshold, Depth, Listen, the Relative switch and the PRESET menu. These are what de-essing mostly comes down to: where the sibilance sits, how loud it has to get before it's turned down, and by how much at most. The Threshold knob follows the Relative switch, so the two stay together.
- **Advanced** adds Mode (split-band or wideband), Filter (band or high-pass), Q, Ratio, Attack, Release and Stereo link.

The spectrum, the reduction history and the meters are the same in both views, and so is the knob row's height: the simple view fills the room its missing knobs leave with a note, so nothing moves when switching.

The view only changes what's drawn. Every parameter ID and every audio path stays the same: hidden controls keep their values, keep shaping the sound and stay automatable, and switching views never changes the audio. The factory PRESET menu is in the header in both views and works the same.

When a control the simple view hides is away from its default, the simple view says so in orange ("Also set in Advanced: Mode, Release"). Clicking that line opens the advanced view. `DeEsserParams::hidden_changes` decides what counts. Q only counts in band mode, since the high-pass filter doesn't use it. When nothing is changed, the same spot shows a dim hint of what the advanced view holds. Most factory presets set advanced controls, so the orange line shows after picking one; that is intended.

The view is saved with the session in a `#[persist = "advanced_view"]` field, not a parameter, so hosts don't list it among the automatable parameters.

## Considered Options

- **Mode and Filter in the simple view:** they are the two choices that change what the plugin is, but they are set once per source and a preset sets them. They add two groups of buttons to a header that is already full.
- **Relative in the advanced view:** the threshold knob would then silently mean two different things in the simple view. Keeping the switch beside it avoids that.
- **Hide the advanced controls behind a panel that grows the window:** hosts handle a plugin resizing itself unevenly, and the window size is the user's choice.
- **Reset the hidden controls when switching to simple:** switching views would change the sound, and switching back would lose settings.
- **A parameter for the view:** it would show up in the host's automation list, and automating a view makes no sense.
- **Open sessions saved before this change in the advanced view:** sessions don't record which view they were made in. The hidden-settings line covers them instead.

## Consequences

- `advanced_view` is a saved identity like the parameter IDs: renaming it resets every saved session to the simple view.
- A new control has to be put in one view or the other. If it goes in the advanced view only, add it to `hidden_changes`.
- `simple_view_flags_hidden_controls_that_shape_the_sound` and `the_view_is_saved_with_the_session` cover the line and the saving. How the views look still needs checking in a host or the standalone.
