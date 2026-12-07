# Credits

## Original project

This is a **clean-room reimplementation** inspired by **Messenger Next** by
**Rózsa Zoltán** ([@rozsazoltan](https://github.com/rozsazoltan)):

- https://github.com/rozsazoltan/messenger

The original is a polished, closed-source Tauri wrapper for Facebook Messenger.
Its public repository, release packages and binaries were studied statically to
understand the feature set and the shape of the native command surface. **No
source code from Messenger Next is included in this repository.** The
observations and their limits are documented in
[docs/REVERSE-ENGINEERING.md](docs/REVERSE-ENGINEERING.md).

This project is not affiliated with, endorsed by, or supported by the original
author.

## Maintainer

- David Nguyen ([@rezikham](https://github.com/rezikham))

## Built with

- [Tauri](https://tauri.app/) 2 and its notification/opener plugins
- [Rust](https://www.rust-lang.org/) and [WebKitGTK](https://webkitgtk.org/)
- GTK 3

## Analysis tools

- [Ghidra](https://ghidra-sre.org/) 12.2 for native decompilation
- [REA](https://github.com/morluto/rea) for target/session management and
  evidence handling

## Trademarks

Facebook and Messenger are trademarks of Meta Platforms, Inc. This project is
independent and unofficial. The app icons in `src-tauri/icons/` were generated
for this project.
