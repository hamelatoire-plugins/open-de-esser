---
status: accepted
---

# Keyboard, screen-reader labels, contrast and colour vision

Ports the parts of Open Bass Pedalboard's ADR 0068 that apply.

## What is built

- **Keyboard.** Knobs take focus with Tab and show a white ring. Arrow keys step by 1% (at least one step of the parameter), Page Up and Page Down ten times as far, Shift a tenth as far.
- **Screen-reader labels.** Each knob gives egui its name and value. Nothing reaches the operating system yet, because egui-baseview has no AccessKit bridge, so a screen reader still sees an empty window.
- **Contrast.** The simple view's note was dimmed below 4.5:1 and is now at full strength. Tests in `src/editor.rs` hold the text colours at 4.5:1 and the meter marks at 3:1. Disabled knobs stay dim.
- **Colour vision.** No colour changes: the input, output and cut curves are blue, white and orange and named in a legend, the level meter's colour change repeats what the threshold line shows, and a new release changes the menu's words as well as its colour.

## Not built

Keyboard dragging of the spectrum's band (the Frequency and Q knobs do the same), an AccessKit bridge and a text-size setting.
