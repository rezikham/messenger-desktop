# Architecture

## Process model

```
┌──────────────────────────── Tauri process (Rust) ────────────────────────────┐
│                                                                              │
│  main webview (remote)                 local webviews                         │
│  https://www.facebook.com/messages     preferences.html / about / updates    │
│  ┌───────────────────────────┐         ┌──────────────────────────────┐      │
│  │ injected scripts          │         │ vanilla HTML + JS            │      │
│  │  00-early  bridge         │         │ invoke() custom commands     │      │
│  │  20-notifications         │         └──────────────┬───────────────┘      │
│  │  30-auth-bridge           │                        │                      │
│  │  40-links                 │                        │                      │
│  │  50-downloads             │                        │                      │
│  │  60-badge                 │                        │                      │
│  │  70-shortcuts             │                        │                      │
│  └─────────────┬─────────────┘                        │                      │
│                │ window.__TAURI__.core.invoke         │                      │
│                ▼                                      ▼                      │
│  ┌──────────────────────────────────────────────────────────────────────┐    │
│  │ commands.rs: settings, notifications, badge, downloads, windows      │    │
│  └───────┬───────────────────────┬──────────────────────┬───────────────┘    │
│          ▼                       ▼                      ▼                    │
│   store.rs (JSON)          downloads.rs            notification plugin       │
│   config dir / data dir    reqwest + tokio         opener plugin             │
└──────────────────────────────────────────────────────────────────────────────┘
```

There is no web server, no Node process and no bundled JavaScript framework.
The only remote code is Facebook's own page, loaded by the system WebView.

## Startup sequence

1. `run()` registers the notification and opener plugins.
2. `Store::load` reads `settings.json` and `state.json` from the app config
   directory and `downloads.json` from the app data directory. Missing or
   corrupt files fall back to defaults.
3. `create_main_window` builds the remote window with:
   - `initialization_script` containing the seven injected files,
   - `on_navigation` policy (`config::is_allowed_navigation`),
   - `on_new_window` policy (fold Facebook popups into the main window, send
     everything else to the browser, deny unmanaged windows).
4. `install_menu` adds the native menu and accelerators.
5. Saved theme and zoom are applied to the main window.

## Injected scripts

All scripts are plain IIFEs, concatenated in filename order at compile time and
embedded with `include_str!`. They run at document start, before Facebook's
bundles, and share the `window.__MESSENGER_DESKTOP__` object created by
`00-early.js`.

`00-early.js` exposes:

| Member | Purpose |
| --- | --- |
| `invoke(cmd, args)` | Waits for the Tauri IPC bridge, then calls a command |
| `getPreferences()` / `setPreferences(patch)` | Read/write settings |
| `on(name, cb)` / `emit(name, detail)` | In-page event bus |
| `notify(title, body)` | Native notification respecting preferences |
| `focusComposer()` | Focuses the message composer |
| `settings`, `platform`, `isChinese` | Convenience state |

The other modules use only that surface, so the native-command list in one file
is the complete privileged API used by injected code.

## IPC command surface

| Command | Used by | Notes |
| --- | --- | --- |
| `get_runtime_preferences` / `set_runtime_preferences` | prefs window, injection | Whole settings object, validated in Rust |
| `get_app_setting` / `set_app_setting` | compatibility | Single-key access |
| `get_runtime_state_flag` / `set_runtime_state_flag` | compatibility | Local boolean flags |
| `claim_startup_notification_onboarding_check` | compatibility | One-shot onboarding flag |
| `consume_startup_update_channel_override` | compatibility | Reads and deletes a channel override file |
| `get_app_version`, `get_project_info` | about window | |
| `send_notification` | notification bridge | Dropped when notifications are disabled |
| `set_app_badge`, `clear_app_badge`, `set_dock_badge`, `increment_dock_badge` | badge bridge | Best effort per platform |
| `download_file` | download bridge | URL host allowlist, 4 GiB cap, streaming |
| `download_file_by_binary` | image menu, `blob:`/`data:` links | Base64 payload, 64 MiB cap, sanitized filename, magic-byte extension |
| `get_download_history`, `clear_download_history` | prefs window | |
| `open_download_history_item`, `reveal_download_history_item` | prefs window | |
| `webview_navigate`, `set_zoom`, `update_theme_mode` | compatibility | Rust-side eval / window APIs |
| `open_external` | link actors | http(s)/mailto only |
| `open_preferences_window`, `open_about_window`, `open_updates_window` | menus, links | Local windows |
| `focus_composer` | menu | Evaluates a fixed selector script |
| `fetch_releases` | updates window | GitHub API, read-only |
| `install_update` | compatibility | Always returns "disabled" |
| `open_release_page` | updates window | Opens a release URL externally |
| `open_privacy_settings`, `restart_app` | compatibility | Platform-specific |

## Security boundaries

- **Navigation**: only `https://facebook.com`, `https://*.facebook.com`,
  `https://messenger.com`, `https://*.messenger.com`, the Meta redirect hosts
  `fbsbx.com`, `fb.me` and `m.me`, and `about:blank` load in the privileged
  webview. Any other http(s) URL is handed to the OS browser and the navigation
  is cancelled; duplicate browser opens are collapsed for 3 seconds.
- **New windows**: denied at the Rust layer. Facebook URLs navigate the managed
  window; external URLs open in the browser.
- **IPC origin**: `capabilities/remote-facebook.json` grants the remote
  capability only to the Messenger origins listed above, in the `main` window.
- **Downloads**: `https` only; host must be Meta-controlled
  (`facebook.com`, `*.facebook.com`, `fbcdn.net`, `*.fbcdn.net`, `fbsbx.com`,
  `*.fbsbx.com`, `messenger.com`, `*.messenger.com`). Filenames are stripped of
  paths and dangerous characters. Files are written to a `.part` file and
  renamed on success. `blob:`/`data:` images are sent as a base64 payload capped
  at 64 MiB, pass through the same filename sanitizer and are saved with an
  extension derived from magic bytes.
- **External opens**: scheme allowlist (`http`, `https`, `mailto`); Facebook
  links are kept in-app.
- **Settings**: untrusted JSON is sanitized (theme/policy enums, zoom clamped
  to 0.5–2.5). Writes are atomic.

## Data locations

| Data | Path |
| --- | --- |
| Settings, flags | `$XDG_CONFIG_HOME/<app-id>/settings.json`, `state.json` |
| Download history | `$XDG_DATA_HOME/<app-id>/downloads.json` |
| Downloaded files | The OS downloads directory |
| WebView data (cookies, cache) | Managed by WebKitGTK/Tauri |

No database, no key-value store, no logging service.
