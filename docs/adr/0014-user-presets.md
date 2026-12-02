---
status: accepted (built)
---

# User presets are JSON files in a per-user folder

Users can save the current settings as a preset of their own, load it later from the same PRESET menu as the factory presets ([ADR 0011](0011-factory-presets.md)), and delete it. The design is the one [Open Lo-fi's ADR 0016](https://github.com/hamelatoire-plugins/open-lofi/blob/main/docs/adr/0016-user-presets.md) describes, and `src/user_presets.rs` is the same file, copied unchanged, with nothing specific to this plugin in it. The plugin passes in its name (`Open De-Esser`), its CLAP ID, the parameters the factory presets leave alone (`presets::KEPT`, which is Listen) and its factory presets.

## Where the files go

One file per preset, `<name>.json`, in:

| System  | Folder                                                    |
| ------- | --------------------------------------------------------- |
| Windows | `Documents\Hamelatoire\Open De-Esser\Presets`             |
| Linux   | `~/Documents/Hamelatoire/Open De-Esser/Presets` (the XDG documents folder, else `~/.local/share`) |
| macOS   | `~/Library/Audio/Presets/Hamelatoire/Open De-Esser/Presets` |

The Folder button in the editor opens it in the file manager.

## The file

```json
{
  "format": 1,
  "plugin": "com.hamelatoire.de-esser",
  "name": "My Sibilance",
  "values": { "freq": 6500.0, "depth": 12.0, "relative": 1.0, "mode": 0.0 }
}
```

`values` has every parameter by its `#[id]`, in plain units, the same form the factory presets use. Unknown IDs are ignored, missing ones go back to their default, and a file that is unreadable, for another plugin or in a newer format is skipped and counted in the menu.

## Behaviour

- Loading goes through the host, one gesture per parameter, so it's undoable and automatable. Listen is saved in the file but left where it is on loading, as with a factory preset.
- The menu shows the selected user preset's name while every parameter matches it, then the factory preset that matches, then "Custom".
- The selected user preset's name is a `#[persist]` field (`user-preset`), so it survives closing the editor and reloading the project.
- All file access is on the GUI thread. The audio thread never touches it, so `process` and its real-time rules are unchanged (ADR 0006).

## Considered Options

The same as [Open Lo-fi's ADR 0016](https://github.com/hamelatoire-plugins/open-lofi/blob/main/docs/adr/0016-user-presets.md): the host's own preset system (it differs per host and doesn't move between them), normalized values (a range change would silently change every saved sound), one file for every preset, a shared crate (the plugins are separate repositories), and an Application Support or config folder (hidden from most users).

## Consequences

- Changing `Plugin::NAME` moves the presets folder; don't, or move the files.
- A fix to `src/user_presets.rs` has to be made in Open Lo-fi and copied to every plugin.
- `user_presets.rs`'s own tests run with `cargo test --lib`.
