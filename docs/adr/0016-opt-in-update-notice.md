---
status: accepted
---

# An opt-in notice when a newer version is out

Nothing told a user that a newer release existed. This ports the design of Open Bass Pedalboard's ADR 0051, which has the research.

## Decision

- **Off by default.** The user turns it on in the **Updates** menu in the gain-reduction panel's corner (the top bar has no room: the advanced view already overflows it), which says what is sent: the IP address and `User-Agent: OpenDeEsser/<version>`. The plugin made no network call before this.
- **At most once a day**, on a background thread started when the editor opens, with a 5-second timeout and a 64 KiB limit. Nothing runs on the audio thread. Every error is silent.
- **It reads `releases/latest/download/latest.json`**, which the release job now writes, and falls back to the GitHub REST API only when that file is missing. A URL outside this repository is refused.
- **It only links to the release page.** Nothing is downloaded or installed.
- The choice is global, in `open-de-esser/update.json` in the user's data folder, not in the session.
- The request uses `ureq` 3 (MIT OR Apache-2.0).

## Consequences

Most users won't turn it on. A sandboxed host without network access shows no notice. The `latest.json` address can only be confirmed with a real release.
