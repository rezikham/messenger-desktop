# Contributing

This project exists to make a Messenger wrapper auditable. Changes that widen
the trusted computing base need extra scrutiny.

## Ground rules

- No minified code, generated bundles, or downloaded scripts. The injected
  files are shipped verbatim and embedded with `include_str!`.
- No new network destination without a documented reason and a host allowlist.
- No analytics, crash reporting or remote configuration.
- No automatic updater.
- Keep the custom IPC surface small. Every `#[tauri::command]` is reachable
  from the remote page unless it explicitly calls `local_only`.

## Review checklist for security-relevant changes

1. Does the change add a command, permission or capability? Update
   `docs/ARCHITECTURE.md` and the threat model.
2. Does it touch `src-tauri/src/config.rs`? Add tests for allowed and rejected
   hosts/schemes.
3. Does it handle a filename or path? Test traversal and Windows-special
   characters.
4. Does it read a URL from the page? Validate it in Rust, not only in JS.
5. Does it log? Never log cookies, message text, tokens or full URLs with
   query strings.

## Development

```bash
cd src-tauri
cargo fmt
cargo clippy --all-targets
cargo test
cargo run
```

There is no npm/yarn step. The local windows are plain HTML/CSS/JS.

## Commit messages

Use the imperative mood and explain the security consequence when relevant,
e.g. `Restrict download hosts to Meta CDNs`.
