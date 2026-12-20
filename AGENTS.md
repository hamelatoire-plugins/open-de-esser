# Open De-Esser

A de-esser plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                      # DSP, spectrum, display and preset tests on synthetic signals
cargo xtask bundle de_esser --release # target/bundled/OpenDeEsser.vst3 and .clap
cargo run --release --bin de-esser-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP, the analysis and the curve maths.

## Where things are

- `src/deesser.rs`: the DSP, with no plugin types: band filters, envelope, gain computer, split-band and wideband output. Most behaviour is tested here.
- `src/lib.rs`: parameters, the plugin, and the hand-over to the editor.
- `src/editor.rs`: knobs, the spectrum with the band and the live cut, the reduction history and the meters.
- `src/presets.rs`: the factory presets and the menu's logic (ADR 0011), tested in `src/tests.rs`. A new parameter goes back to its default when a preset is applied; give it a value in the presets that need one, or add it to `KEPT` if presets should leave it alone.
- `src/user_presets.rs`: user presets as JSON files in the Documents folder (ADR 0014, which copies ADR 0016 from Open Lo-fi). Copied unchanged from Open Lo-fi: fix it there and copy it again, don't edit it here. Its tests run with `cargo test --lib`.
- `src/update_check.rs`: the opt-in update notice (ADR 0016). `src/accessibility.rs`: keyboard steps and contrast maths (ADR 0019). `src/host_tests.rs`: block-size and sample-rate checks (ADR 0017).
- `src/spectrum.rs` and `src/display.rs`: taken from Open Spectrum Analyzer.
- `installer/`: the Windows installer (`windows/`, ADR 0009), the macOS package (`macos/`, ADR 0012) and the Linux packages (`linux/build.sh`: .deb, .rpm and Arch, system-wide, ADR 0015).

## Rules the code depends on

- **Transparent at no reduction:** split-band mode is `x - (1 - g) * band(x)`, so with no reduction the output is the input sample for sample (ADR 0003). Keep that form when changing the filters; the tests check it, and that split-band never boosts.
- **Real-time safe `process`:** the DSP and, while the window is open, two FFTs run on the audio thread (ADR 0006). Allocate every buffer in `activate()`, and only ever `try_lock` the shared spectrum there. `assert_process_allocs` fails debug builds that allocate in `process`, so test with a debug build after touching that path.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `#[persist]` keys (`advanced_view`, `user-preset`), the `Filter` and `Mode` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes and bundle identifiers in `au/CMakeLists.txt` (`Hmlt`/`Dess`, ADR 0010; the AUv3's `Des3`, ADR 0018), the installer's `AppId` (ADR 0009) and the macOS package identifiers (ADR 0012) and the Linux package names (ADR 0015). Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0008). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
