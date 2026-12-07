# Messenger Desktop

An unofficial, **fully open-source** desktop wrapper for Facebook Messenger.
It is a clean-room reimplementation of the closed-source *Messenger Next*
(`rozsazoltan/messenger`) application: same idea (Tauri 2 + the system WebView),
but every line that ships is in this repository.

> Not affiliated with Meta. Facebook and Messenger are trademarks of Meta
> Platforms, Inc. Using an unofficial client may violate Meta's terms of
> service.

## Why this exists

The original project ships a polished binary but keeps its application source
closed. That makes it impossible to verify the claims that matter most in a
messenger client: what is sent over the network, what the injected scripts can
do, and what an update can change. This project keeps the useful parts and
removes the parts that require blind trust.

| Concern | Messenger Next (original) | This project |
| --- | --- | --- |
| Application source | Closed, built in a private repo | All source in this repository |
| Injected scripts | Bundled inside the binary | Plain JS files in `src-tauri/inject/`, embedded at compile time |
| Network message capture | Hooks `fetch`/XHR to parse message JSON | **Removed**; notifications use the Notification payload |
| Navigation policy | Narrow internal URL regex | Strict host allowlist in Rust; everything else opens in the browser |
| Remote IPC scope | Broad generic-engine surface; resolved grants include `shell|open`, updater install, process restart and devtools toggle | Capability file + Rust guard, both reviewable; only custom commands |
| Downloads | Native downloader for page-provided URLs | Host allowlist (Meta CDNs only) + filename sanitizing |
| Updates | Silent self-update signed by the author | **Disabled**; releases are downloaded and installed manually |
| Preference UI | Injected modal into the Facebook page | Local Tauri windows (`dist/preferences.html`) |
| Telemetry | Claimed none | None, and no code path that could send it |

The reverse-engineering notes that document the original behavior (and the
limits of that analysis) are in [docs/REVERSE-ENGINEERING.md](docs/REVERSE-ENGINEERING.md).
The security model is in [docs/SECURITY.md](docs/SECURITY.md).

## Features

- Dedicated 1200×780 window for `https://www.facebook.com/messages`
- Native notifications bridged from both `Notification` and service workers
- Unread badge mirrored from the page title to the dock/taskbar
- Download handling for attachments (PDF, archives, documents) with progress
- Save image menu, including `blob:`/`data:` images that the native client cannot fetch itself
- External links open in your real browser; `l.facebook.com` redirects are unwrapped
- Facebook login/2FA popups stay in the managed window
- Preferences window: notifications, details, badge, theme, zoom
- Local download history (open / reveal / clear)
- Native menu with reload, focus-compose, fullscreen and devtools (debug builds)
- No telemetry, no project server, no auto-update

## Requirements

- Rust 1.85 or newer
- Tauri 2 prerequisites for your OS
- Linux: `webkit2gtk-4.1`, `gtk3`, `libappindicator3` (for badges on some desktops),
  `libnotify`, plus a C toolchain and `pkg-config`

On Arch Linux:

```bash
sudo pacman -S --needed base-devel rust pkgconf gtk3 webkit2gtk-4.1 libnotify
```

On Debian/Ubuntu:

```bash
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev \
  libnotify-dev libayatana-appindicator3-dev
```

## Build and run

There is **no JavaScript build step**. The injected scripts and the local HTML
windows are plain files; `include_str!` embeds the scripts into the binary.

```bash
# development
cd src-tauri
cargo run

# release bundle
cargo install tauri-cli --version "^2" --locked
cargo tauri build
```

Bundles land in `src-tauri/target/release/bundle/`.

To point the update dialog at your fork:

```bash
MESSENGER_DESKTOP_REPO=you/messenger-desktop cargo tauri build
```

## Project layout

```
src-tauri/
  src/
    lib.rs          app setup, window creation, menu events
    config.rs       host allowlists and constants
    commands.rs     the IPC surface exposed to the webview
    downloads.rs    streaming downloader + filename handling
    model.rs        settings and download records
    store.rs        atomic JSON persistence
    windows.rs      window factory, navigation guard, menu
  inject/           scripts injected into facebook.com (plain JS)
  capabilities/     Tauri ACL: which window, which origin, which permissions
dist/               local windows (preferences, about, updates)
docs/               architecture, reverse-engineering notes, security model
scripts/            Linux installer
```

## Deliberate limitations

- **No automatic updates.** Shipping a silent updater means whoever holds the
  signing key can replace the app. This build links to release pages instead.
  See [docs/SECURITY.md](docs/SECURITY.md#updates).
- **No network response capture.** The original parses GraphQL responses to
  enrich notifications. This build does not: message content stays in the page,
  and native notifications use only what the page already hands to the
  Notification API.
- **No in-page preference UI.** Preferences, About and Updates are local Tauri
  windows rather than HTML injected into Facebook.
- **Downloads are allowlisted.** Files are fetched only from Facebook and Meta
  CDN hosts. If Meta adds a new download host, extend
  `is_allowed_download` in `src-tauri/src/config.rs`.

## Credits

This is a clean-room reimplementation inspired by **Messenger Next** by
**Rózsa Zoltán** ([@rozsazoltan](https://github.com/rozsazoltan)). No source
code from that project is included, and this project is not affiliated with or
endorsed by its author. See [CREDITS.md](CREDITS.md) for the full list of
credits and analysis tools.

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE).
