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

Strings in the binary contain the complete injected JavaScript. The command
dispatcher (Ghidra `FUN_009d0237`, see below) compares against this complete
list:

`get_runtime_preferences`, `set_runtime_preferences`,
`reset_runtime_preferences`, `get_runtime_state_flag`,
`set_runtime_state_flag`, `get_app_setting`, `set_app_setting`,
`get_app_version`, `is_debug_build`, `fetch_releases`, `install_update`,
`send_notification`, `set_app_badge`, `clear_app_badge`,
`increment_dock_badge`, `set_dock_badge`, `set_dock_badge_label`,
`download_file`, `download_file_by_binary`, `get_download_history`,
`clear_download_history`, `open_download_history_item`,
`reveal_download_history_item`, `set_zoom`, `update_theme_mode`,
`clear_cache_and_restart`, `restart_app`, `open_privacy_settings`,
`consume_startup_update_channel_override`,
`claim_startup_notification_onboarding_check`, plus `plugin:shell|open`,
`plugin:process|*` and `plugin:window|*`.

Two of these are not called by the Messenger inject bundle and appear to belong
to the generic ViewDock engine:

- `download_file_by_binary` takes `BinaryDownloadParams` (three fields; one is
  named `binary`), i.e. file bytes arrive over IPC instead of a URL. The
  Messenger bundle instead downloads `blob:`/`data:` URLs by synthesising an
  anchor click and letting the native `on_download` handler save the file.
- `clear_cache_and_restart` clears WebView browsing data and restarts.

The injected code is generic ViewDock functionality as well: context menu,
clipboard paste handling, fullscreen helpers, OAuth glue, the Tauri HTTP plugin
and updater glue are all compiled in. The Messenger-specific modules are the
notification, auth, download, badge and preference pieces described below.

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

## Ghidra analysis (2026-12-08)

The first pass reported that no decompiler was usable. That was an environment
problem, not a missing capability:

- The system `java` pointed at a corrupt `java-27-openjdk` (`libjli.so` is not a
  valid ELF). Pointing `~/.local/bin/java` at the existing Temurin 25 JDK made
  REA detect **Ghidra 12.2** immediately.
- Hopper 5 (Linux/GNUstep) still fails to start headlessly: it scans plugins and
  never opens a window or connects its bridge, so REA times out. IDA and Kuna
  remain unconfigured (`REA_IDA_MCP_CONFIG`, `REA_KUNA_COMMAND` are unset).

Ghidra's **default** auto-analysis does not finish on this binary: the
`Decompiler Switch Analysis` pass repeatedly restarts over the Rust code, and
`Create Address Tables` creates hundreds of segments. Analysis completed after
disabling those two plus `Decompiler Parameter ID`, `Function ID`,
`Embedded Media`, `Aggressive Instruction Finder` and `Shared Return Calls`.

Result: **27,394 functions**, image base `0x00100000`, ELF x86-64. The command
dispatcher was decompiled, and 27 functions referencing command/URL strings were
dumped. Observations:

- The dispatcher is a chain of `FUN_00849bea(..., "command_name", len)` string
  comparisons followed by indirect calls into async command futures. This is how
  the complete command list above was recovered.
- Serde type strings confirm the IPC payloads: `DownloadFileParams` and
  `NotificationParams` with three elements each, `BinaryDownloadParams` with
  three elements and a `binary` field, and `StoredDownloadEntry` with four.
- The decompiled dispatcher and command trampolines contain **no** `system`,
  `popen`, `exec*` or `posix_spawn` calls. The ELF imports `execvp`/`posix_spawnp`
  for the `open`/updater crates elsewhere, but not in these paths.
- A long embedded ACL string lists the resolved command identifiers. The subset
  that reads like a granted remote capability includes `plugin:notification|*`,
  `plugin:path|*`, `plugin:shell|open` with scopes `https://*` and `tel:*`,
  `plugin:webview|internal_toggle_devtools`, window close/fullscreen/focus/theme
  controls, updater `check`/`download`/`install`/`download_and_install`,
  `plugin:process|exit|restart`, window-state save/restore and menu commands.
  Shell **execute/spawn/kill** appears in the compiled plugin catalogue but is
  **not** in that resolved identifier subset.
- No new network endpoint strings appeared in the decompiled functions. The
  previously observed endpoint set is unchanged.

Caveat: the ACL is embedded as a permission catalogue plus a resolved command
list; the exact capability JSON (window labels and remote URL patterns) was not
recovered. The grant attribution above is inferred from the resolved identifiers,
not from a parsed capability file. The async state machines behind the command
trampolines were only partially decompiled because switch recovery was disabled
for tractability, so the internal behaviour of `download_file_by_binary` in
particular is not proven line-by-line.

## Packaging observations

- The Windows MSI is a WiX 3.14.1 package authored by `datarose.net`. A
  string-level inspection found no Authenticode signature stream and no
  `MsiDigitalSignature` table, which does not match the README's "signed MSI"
  claim. This is an observation from the file, not a definitive verification.
- The macOS build is not notarized according to the README.
- The binary carries no `cargo-auditable` (`.dep-v0`) metadata, so the exact
  Rust dependency set and its provenance cannot be recovered.

## What could not be verified

- The Rust core is only **partially decompiled**. Ghidra 12.2 was made to work,
  but the default analysis is intractable on this binary and the reduced pass
  leaves async state machines incomplete. The download/notification/update
  command internals are therefore not proven line-by-line.
- The exact compiled capability file (window labels, remote URL patterns,
  per-window permission sets) was not recovered. The resolved command list is
  visible, but which window/origin receives it is inferred.
- No dynamic execution or traffic capture was performed (deliberately: running
  the untrusted binary was out of scope). Everything above is static.
- Absence of telemetry strings is not proof that no network call exists; it is
  the strongest statement static analysis can make without observing execution.

## Clean-room statement

Only observable interfaces and behavior were used: package metadata, embedded
configuration, command names, module boundaries, and the documented feature
set. The implementation in this repository was written from scratch. No
minified or extracted source from the original application is shipped here.
