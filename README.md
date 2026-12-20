# Open De-Esser

A de-esser plugin, in VST3 and CLAP formats (plus Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui. It tames harsh "s", "sh" and
"t" sounds by turning down the sibilant band, or the whole signal, while they're too loud.

<img src="docs/screenshots/plugin-split-band.png" alt="The de-esser in split-band mode, with the detection band highlighted at 6.5 kHz over a voice's spectrum and a history of gain reduction below" width="760">

- **Simple and advanced views**, picked with SIMPLE and ADVANCED at the top. Simple, the
  default, shows Frequency, Threshold, Depth, Listen, the Relative switch and the PRESET menu.
  Advanced adds Mode, Filter, Q, Ratio, Attack, Release and Stereo link. The hidden controls
  keep working as set, and when one is away from its default the simple view says so in orange
  ("Also set in Advanced: …"); click it to open the advanced view. The view is saved with the
  session and changes nothing in the sound (ADR 0013).

  <img src="docs/screenshots/plugin-simple-view.png" alt="The simple view: Frequency, Threshold and Depth knobs, with the spectrum, reduction history and meters" width="760">
- **Factory presets** in the header: Male Vocal, Female Vocal, Gentle Dialogue, Harsh
  Sibilance, Wideband Vocal, Cymbal Tamer and Fret Squeak. A preset sets every control except
  Listen, goes through the host so it can be undone, and the menu shows "Custom" once you move
  a knob.
- **User presets**: **Save** the current settings under a name, pick them from the same menu
  under the factory presets, and **Delete** them. Each is a JSON file you can back up or
  share, in `Documents\Hamelatoire\Open De-Esser\Presets` on Windows,
  `~/Documents/Hamelatoire/Open De-Esser/Presets` on Linux and
  `~/Library/Audio/Presets/Hamelatoire/Open De-Esser/Presets` on macOS; **Folder** opens it. The
  menu remembers the preset with the project. See [ADR 0014](docs/adr/0014-user-presets.md).

  <img src="docs/screenshots/preset-menu.png" alt="The header with the PRESET menu after the Mode, Filter and Relative switches" width="760">
- **Split-band** mode turns down only the sibilant band and leaves the rest alone.
  **Wideband** mode turns down the whole signal, which can sound more natural on some voices.
- **Band** detection listens to a band around the **Frequency** (2 to 16 kHz) as wide as the
  **Q** (0.5 to 8). **High-pass** detection listens to everything above the frequency.
- **Threshold** from −60 to 0 dBFS, **Ratio** from 1:1 to 20:1, and **Depth**, the most it ever
  takes off, up to 30 dB.
- **Attack** from 0.05 to 20 ms and **Release** from 5 to 500 ms.
- **Relative** threshold: the threshold follows the overall level, set from −30 to +12 dB
  relative to it, so one setting works on quiet and loud lines alike.
- **Listen** plays what the detector hears, to find where the sibilance sits.
- **Stereo link** from 0% (each channel on its own) to 100% (both get the same reduction).
- The input and output spectra, with the detection band shaded and the cut being made drawn
  over them. Drag on the spectrum to move the band, and scroll over it to change the Q.
- A level meter with the threshold in force across it, a gain reduction meter with the most
  reduction so far, and ten seconds of reduction history.
- Drag the corner to resize the window. Drag a knob up or down to turn it, hold Shift for fine
  steps, and double-click to reset it.
- No latency.

<img src="docs/screenshots/plugin-wideband-relative.png" alt="The de-esser in wideband mode with high-pass detection and a relative threshold" width="760">

- **Keyboard**: Tab to a knob, then arrow keys turn it (Page Up and Page Down go further,
  Shift is fine).
- **Update notice**, off by default: turn on **Check for updates** in the **Updates** menu and
  at most once a day the plugin asks GitHub for the latest release, sending your IP address and
  the plugin's version. It only links to the release page.

## How it works

`src/deesser.rs` splits each channel with a complementary pair: the band, and the input minus
the band. Split-band mode outputs `x - (1 - g) * band(x)`, where `g` is the gain the detector
asks for, so with no reduction the output is exactly the input, and as `g` drops it becomes a
bell cut (Band) or a high-cut above the frequency (High-pass) that never boosts anything. The
detector follows the peak level of the band (or of a 4th-order high-pass) with the attack and
release times, and a hard-knee gain computer turns how far it is over the threshold into
reduction, capped at the depth. In relative mode the threshold rides on the full-band level,
averaged over 300 ms.

`src/spectrum.rs` and `src/display.rs`, taken from
[Open Spectrum Analyzer](https://github.com/hamelatoire-plugins/open-spectrum-analyzer),
measure the input and output spectra while the window is open. `src/editor.rs` draws them with
the band, the cut, the meters and the history. Every buffer is allocated before playback
starts, so the audio thread never allocates.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle de_esser --release
```

This writes `target/bundled/OpenDeEsser.vst3` and `OpenDeEsser.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `OpenDeEsser.component`, an Audio Unit for Logic, GarageBand and
other hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal de_esser --release`. CI checks it with Apple's `auval`.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin de-esser-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to process it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`.

### Installing on Windows with the wizard

Download `open-de-esser-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-de-esser/releases/latest) and run
it. It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle de_esser --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on macOS with the installer

Download `open-de-esser-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-de-esser/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (the Audio Unit),
so the installer asks for an administrator password. Open a newer one to update.

The package isn't signed or notarized yet, so macOS refuses to open it at first:

- **macOS 15 Sequoia and later:** click **Done**, open **System Settings → Privacy & Security**,
  scroll down to the message about the package and click **Open Anyway**, then confirm with your
  password.
- **macOS 14 and earlier:** Control-click (or right-click) the package in Finder, choose
  **Open**, then **Open** again in the dialog.

Plugins installed by the package aren't quarantined, so they load without the `xattr` step the
zip needs. If you copied the plugin to `~/Library/Audio/Plug-Ins` before, delete that copy so
your host doesn't list it twice. macOS has no uninstaller for packages: to remove the plugin,
delete its bundles from the folders above, then forget its receipts:

```sh
pkgutil --pkgs | grep com.hamelatoire.open-de-esser
sudo pkgutil --forget com.hamelatoire.open-de-esser.vst3   # and .clap, .au
```

To build the package yourself on a Mac, bundle the plugin and the Audio Unit as above, then run
`./installer/macos/build.sh`. It writes the package to `target/installer/`. See
[ADR 0012](docs/adr/0012-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-de-esser/releases/latest):

- Debian and Ubuntu: `open-de-esser-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-de-esser-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-de-esser-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/OpenDeEsser.vst3` and `/usr/lib/clap/OpenDeEsser.clap`, where
hosts look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-de-esser`, `sudo dnf remove open-de-esser` or `sudo pacman -R open-de-esser`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0015](docs/adr/0015-linux-packages.md).

On a Mac with Xcode, `./au/build-auv3.sh` also builds `OpenDeEsser AUv3.app`, which carries
an Audio Unit v3 extension ([ADR 0018](docs/adr/0018-auv3-through-clap-wrapper.md)). Put it in
`/Applications` and open it once so hosts list it.

## Tests

```sh
cargo test --lib
```

The tests drive the DSP with synthetic sines and noise. They check that the reduction matches
the threshold, ratio and depth maths, both in the meter and in the audio; that split-band mode
leaves content outside the band within 0.25 dB at full reduction; that the band and its
complement sum back to the input sample for sample when there's no reduction, and that
split-band never boosts any frequency; that wideband turns everything down together; that the
relative threshold gives the same reduction 20 dB apart; and that listen, stereo link and
retuning behave; and that every factory preset names real parameters in range, cuts a
loud tone without NaNs and is recognised until a knob moves; and that the simple view names the hidden controls that are away from their defaults and the view is saved with the session; and that user presets round-trip through their files, skipping bad ones and keeping unknown IDs out. The spectrum and display tests come from Open Spectrum Analyzer.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-de-esser/releases), add a
label to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Unit in the macOS zip, the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0008](docs/adr/0008-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
