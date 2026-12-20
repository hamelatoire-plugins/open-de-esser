---
status: accepted
---

# A macOS AUv3, wrapped by clap-wrapper like the AUv2

Some hosts load only AUv3, which runs out of process in a sandbox. Ports Open Bass Pedalboard's ADR 0073; the AUv2 is ADR 0010 here.

## Decision

- `au/CMakeLists.txt` adds an appex and its host app when configured with the Xcode generator. `au/build-auv3.sh` builds `target/bundled/OpenDeEsser AUv3.app`, needs Xcode, and targets macOS 12.
- `au/clap-wrapper-main-thread.patch`, applied to both Audio Units, makes clap-wrapper's thread check answer for the main thread only; without it the AUv3 can abort when the host restores state.
- The entitlements are the sandbox and network client access (ADR 0016).
- The macOS installer offers it as a choice, installed to `/Applications`. CI builds it and runs `auval -v aufx Des3 Hmlt`.

## Identity (permanent)

- `aufx`, manufacturer `Hmlt`, subtype **`Des3`**, beside the AUv2's `Dess`, so each saved project reopens the format it was saved with.
- Host app `com.hamelatoire.de-esser-auv3`, appex `com.hamelatoire.de-esser-auv3.extension`, installer package `com.hamelatoire.open-de-esser.auv3`.

## Consequences

- The sandbox keeps the user presets and the update-check choice in the extension's container, apart from the other formats.
- Builds are ad-hoc signed. A user may need to open the host app once before hosts list the plugin.
- iOS is not built.
