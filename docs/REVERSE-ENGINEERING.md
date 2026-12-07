# Reverse-engineering notes: Messenger Next v1.9.2

These notes document the observations that informed the clean-room
reimplementation. They are provided for transparency and for anyone reviewing
the original binary. No code from the original application is included in this
repository.

## Target

| Item | Value |
| --- | --- |
| Project | `https://github.com/rozsazoltan/messenger` ("Messenger Next") |
| Release | `v1.9.2`, published 2026-11-20 |
| Package inspected | `messenger-next-amd64.deb`, 5,222,598 bytes |
| SHA-256 | `cb7df7458c5d1717cc530e713e0e57260dd01d5cc6ed63b48bced16ffe52d875` |
| Binary | `/usr/bin/viewdock-messenger-next`, 14,970,448 bytes, stripped ELF PIE |
| Binary SHA-256 | `3c1effea119ba8a9b742e6e755a32fcffc49760e8a684f613d7eca9378e59374` |

The package checksum matched the release `SHA256SUMS`.

## Public repository

- Contains only `assets/`, `docs/`, `scripts/install-linux.sh`, `LICENSE`,
  `README.md`.
- No application source, no CI workflows, no build scripts for the app.
- 26 commits; first commit 2026-02-27; latest push 2026-11-20 at the time of
  inspection.
- The README states the application source is closed; docs and scripts are
  AGPL-3.0. GitHub reports the license as `NOASSERTION`.
- The README claims: no ads, no telemetry, no message/credential collection,
  authentication in Meta's UI, no project message server, macOS build not
  notarized, Windows package "signed", updates verified.

## Package contents

The `.deb` contains:

- `usr/bin/viewdock-messenger-next` (the Tauri binary)
- two PNG icons
- two `.desktop` entries (`Exec=viewdock-messenger-next`)
- **no** `preinst`, `postinst`, `prerm` or `postrm` maintainer scripts

Dependencies: `curl`, `wget`, `libappindicator3-1`, `libwebkit2gtk-4.1-0`,
`libgtk-3-0`. The ELF is a normal PIE linked against GTK3, WebKitGTK 4.1,
libsoup3 and glib; NX stack and GNU_RELRO are present; no packer markers.

## Linux install script

`scripts/install-linux.sh`:

- POSIX `sh`, `set -eu`, validates `--stable` / `--prerelease` /
  `--release VERSION` and a package format.
- Downloads only over HTTPS (`--proto '=https' --tlsv1.2`) from GitHub
  releases, fetches `SHA256SUMS` from the same release and verifies with
  `sha256sum --check`.
- Installs with the system package manager or as an AppImage in
  `~/.local/bin`; writes an update-channel override with `umask 077`.
- No hidden commands or extra downloads.

Caveat: the checksum file comes from the same release, so it protects against
transport corruption, not against a compromised repository.

## Embedded configuration

Plain strings in `.rodata` show a Tauri 2 application called `viewdock`, with
Messenger configured as an app profile:

- `productName`: `messenger-next`
- `identifier`: `com.datarose.messenger-next`
- `version`: `1.9.2`
- `withGlobalTauri`: `true`
- `security.csp`: `null`
- `mainBinaryName`: `viewdock-messenger-next`
- window URL: `https://www.facebook.com/messages`
- window size: 1200×780, resizable
- internal URL regex:
  `^https://(www\.)?facebook\.com/(messages|messenger_media)(/.*)?$`
- `ignore_certificate_errors`: `false`
- `enable_wasm`: `false`
- updater endpoint:
  `https://github.com/rozsazoltan/messenger/releases/latest/download/latest.json`
- updater minisign public key id: `4087C1D71BF623C0`
- build paths reference `/home/runner/_work/viewdock/viewdock/apps/messenger/...`,
  i.e. binaries are built on GitHub Actions from a private repository.

The release `latest.json` and per-asset `.sig` files use the same minisign key,
so the Tauri updater verifies signatures against the author's key.

## IPC surface observed in the injected bundle

Strings in the binary contain the complete injected JavaScript. Command names
called through `window.__TAURI__.core.invoke` include:

`get_runtime_preferences`, `set_runtime_preferences`,
`get_runtime_state_flag`, `set_runtime_state_flag`, `get_app_setting`,
`set_app_setting`, `get_app_version`, `fetch_releases`, `install_update`,
`send_notification`, `set_app_badge`, `clear_app_badge`, `set_dock_badge`,
`increment_dock_badge`, `download_file`, `get_download_history`,
`clear_download_history`, `open_download_history_item`,
`reveal_download_history_item`, `webview_navigate`, `set_zoom`,
`update_theme_mode`, `restart_app`, `open_privacy_settings`,
`consume_startup_update_channel_override`,
`claim_startup_notification_onboarding_check`, plus `plugin:shell|open`,
`plugin:process|*` and `plugin:window|*`.

Injected modules visible by name/comment:

- `inject/early` (reload shortcut)
- macOS internal-link handling
- focus composer
- auth bridge (keeps `/two_step_verification/` URLs in-app after validating
  HTTPS, facebook.com host, no credentials)
- notification bridge (overrides `Notification` and
  `ServiceWorkerRegistration.showNotification`)
- network message capture (see below)
- preferences / notification onboarding modals
- app menu, about modal, updates modal
- unread tracker, message notification service
- download service
- Tauri gateway

## Notification enrichment

The original hooks `fetch` and `XMLHttpRequest` to capture responses, but only
when `captureNetworkMessages` is enabled, only same-origin,
`application/json`/`javascript`, and only up to 96 KB. Parsed records are capped
(48 records, 12k nodes, 500 chars) and used to populate sender/title/body for
native notifications. Message text is not sent anywhere; it is only rendered in
the local notification.

This project does not implement that hook.

## Network destinations

Static strings contain only:

- `github.com/rozsazoltan/messenger` (releases, issues, discussions)
- `www.facebook.com/messages`
- `datarose.net` (an About-dialog link)
- DBus/W3C documentation and schema URLs

No analytics, telemetry, crash-reporting, keylogging, `eval` or process-spawn
frameworks were found in the string table.

## Packaging observations

- The Windows MSI is a WiX 3.14.1 package authored by `datarose.net`. A
  string-level inspection found no Authenticode signature stream and no
  `MsiDigitalSignature` table, which does not match the README's "signed MSI"
  claim. This is an observation from the file, not a definitive verification.
- The macOS build is not notarized according to the README.
- The binary carries no `cargo-auditable` (`.dep-v0`) metadata, so the exact
  Rust dependency set and its provenance cannot be recovered.

## What could not be verified

- The stripped Rust core was **not decompiled**. Ghidra was unavailable in the
  analysis environment, IDA/Kuna were unconfigured, and the Hopper provider
  timed out twice. No dynamic execution or traffic capture was performed
  (deliberately: running the untrusted binary was out of scope).
- The compiled Tauri ACL table could not be extracted from the binary, so the
  exact remote-IPC grant (Facebook-only vs. broader) is unknown. The fact that
  injected code on `facebook.com` can call `invoke` proves *some* remote grant
  exists.
- Absence of telemetry strings is not proof that no network call exists; it is
  the strongest statement static analysis can make without decompilation.

## Clean-room statement

Only observable interfaces and behavior were used: package metadata, embedded
configuration, command names, module boundaries, and the documented feature
set. The implementation in this repository was written from scratch. No
minified or extracted source from the original application is shipped here.
