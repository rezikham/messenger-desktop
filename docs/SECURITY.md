# Security model

This document describes what the app trusts, what it does not, and the
trade-offs that come with wrapping a remote web application.

## Threat model

### Assets

- Your Facebook session (cookies inside the WebView)
- Message content rendered by the page
- Files downloaded through the app
- Local settings and download history

### Trusted

- The Rust code in this repository
- Tauri 2 and its plugins (pinned by `Cargo.toml` / `Cargo.lock`)
- The system WebView and OS
- `https://www.facebook.com` and its subdomains
- GitHub's API and release pages (only when you open the updates dialog)

### Untrusted

- Any script, ad, or third-party embed running inside the Facebook page
- Any URL supplied by the page (downloads, external links, popups)
- Any file in the settings/download history directories
- The network between you and Facebook/Meta CDNs

## Controls

| Risk | Control |
| --- | --- |
| Phishing / malicious navigation in the privileged window | Rust `on_navigation` host allowlist; everything else opens in the system browser |
| Popup escaping the managed window | `on_new_window` denies new windows; Facebook URLs are folded into the main window |
| Remote page abusing native IPC | Capability scoped to Facebook origins and to the `main` window; injected surface is small and enumerated |
| Arbitrary file download | HTTPS-only, Meta CDN host allowlist, 4 GiB cap, filename sanitizing, `.part` then rename |
| Page-supplied bytes (`blob:`/`data:`) | Base64 payload capped at 64 MiB, same filename sanitizer, extension from magic bytes, saved only in Downloads |
| Path traversal via filename | Basename only, separators/control characters stripped, length capped |
| Settings tampering | JSON parsed into a typed struct, enums validated, zoom clamped, atomic writes |
| Update supply chain | No updater is compiled in; the user downloads releases manually |
| Silent data collection | No analytics dependency and no endpoint other than Facebook, GitHub, and Meta CDNs |

## What changed from the original app

The original Messenger Next is closed source. Its downloaded package was
inspected statically (see `docs/REVERSE-ENGINEERING.md`); no malware was found,
but several properties could not be verified. This implementation deliberately
diverges:

1. **No self-updater.** The original embeds a Tauri updater with a pinned
   minisign key. That is a legitimate design, but it means the key holder can
   ship arbitrary code to every installation. Here, `install_update` always
   returns an error and the UI links to release pages. If you want an updater,
   add one with a key you control and publish the key in this repository.
2. **No response-body capture.** The original hooks `fetch`/XHR (same-origin,
   `application/json`, ≤96 KB, opt-in) to enrich notifications. This build does
   not read message responses at all; notifications use the payload Facebook
   already passes to the Notification API.
3. **No in-page privileged UI.** Preferences/About/Updates are local windows
   with a separate origin, instead of HTML injected into facebook.com.
4. **Host allowlists in Rust.** Navigation, downloads and external opens are
   validated on the native side, not only in injected JavaScript.
5. **One window, one capability.** Only the `main` window gets the remote
   capability. Local windows cannot invoke remote-origin APIs.
6. **No generic engine plugins.** The original compiles in the whole ViewDock
   plugin set: `shell` (open **and** execute/spawn), `http`, `oauth`, `updater`,
   `process`, `window-state` and the global-shortcut plugin. Its resolved remote
   grant includes `plugin:shell|open`, updater install, process restart and the
   devtools toggle. This project includes none of those plugins; the remote page
   can only call the small custom command list in `commands.rs`, and every
   settings/history mutation is restricted to local windows.

## Residual risks

- **Facebook page code is still powerful.** It runs in the same WebView that
  has the IPC bridge. The injected scripts add a small API, but a compromised
  Facebook page could call the same commands (download a Meta-hosted file, show
  a notification, open the preferences window). It cannot read local files,
  execute programs, or fetch arbitrary hosts through the downloader.
- **The IPC allowlist is configuration, not a sandbox.** Review
  `src-tauri/capabilities/remote-facebook.json` and the custom command list in
  `src-tauri/src/commands.rs` together. Keep custom commands minimal.
- **Cookies and session data live in the WebView profile.** Anyone with access
  to your user account can read them. Use full-disk encryption and a locked
  session.
- **Meta can change the page at any time.** Selectors used for the composer
  focus and title-based unread count are best-effort and fail closed (no crash,
  no data loss).
- **Unofficial clients may violate Meta's terms.** Account restrictions are a
  real possibility independent of this code.

## Updates

There is intentionally no update channel. To upgrade:

1. Open **Messenger → Check for Updates** and read the release notes.
2. Download the package for your platform from the release page.
3. Verify the SHA-256 checksum published with the release.
4. Install it the same way you installed the previous version.

Reproducible builds are not guaranteed across toolchains, but the source and
lockfile are published so anyone can rebuild and compare behavior.

## Reporting a vulnerability

Open a private security advisory on the project repository (GitHub → Security →
Advisories) rather than a public issue. Include the version, platform, a
minimal reproduction, and the impact. Please do not include real message
content or session cookies.

## Verifying a build yourself

```bash
git clone <this repository>
cd messenger-desktop/src-tauri
cargo build --release
sha256sum target/release/messenger-desktop
```

Compare the embedded scripts with the repository:

```bash
strings target/release/messenger-desktop | grep -c "MESSENGER_DESKTOP"
```

The injected files are embedded verbatim; there is no minifier or bundler that
could hide a second payload.
