# Changes

The work log of this fork, newest first. Each entry says what was wanted, where it stands, what was
decided, how it was checked, and the commits and version that hold it. A hash can only be written once
its commit exists, so a later tracking commit fills it in.

## 1. Fully offline: no networking in or out

- **Status:** complete
- **Asked for:** 2026-12-30
- **Version:** 0.21.0, not changed by this work. Removing features breaks what others relied on, so the
  next version made from it should be 0.22.0
- **Implementing commits:** TO FILL in the tracking commit
- **Base:** `cb77b11` (upstream `main`)

### Objectives

1. No outgoing requests: no update checks, downloads, uploads, AI providers or opened web pages.
2. No incoming connections: no live sessions, hosting, control port or `figcraft://` links.
3. Remove multiplayer and the server, not only switch them off, with the packages they used.
4. List every input and output that remains.
5. Keep it from coming back by accident.

### Completion

| Part | State |
|---|---|
| Removed crates: `collab-net`, `agent`, `figcraft-server`; `collab` reduced to `merge` (branch merging) | done |
| Engine, plugin host, CLI, MCP server | done |
| Desktop app, interface and its 28 languages, web build | done |
| Packages and workflows: no repository, network permission, link scheme, update address or server | done |
| `cargo xtask offline`, in `cargo xtask ci` and CI | done |
| Documentation, [`docs/offline.md`](docs/offline.md) | done |
| `docs/parity-checklist.md`, regenerated with `cargo xtask parity` | done |

### Decisions

- **Everything that connects goes**, the AI assistant, plugin directories and libraries on a server
  included. None was kept as an option, because an option can be switched on.
- **Links are copied, not opened.** Opening one makes the browser send a request.
- **Fonts and icons are read, not fetched.** Install a font on the computer; put an icon set's SVG files
  in the icons folder.
- **The MCP server stays, on standard input and output only.** It opens no port and needs folders to
  work in. `--headless` is still accepted so existing configurations keep working.
- **Plugins that ask for the network are refused** with the reason, rather than run without it.
- **Files made with other versions still open.** What they and the settings file hold for removed
  features is kept as it is and not used, saved keys and tokens included.
- **The page API of the web build stays** (`window.figcraft`, [`docs/control-protocol.md`](docs/control-protocol.md)):
  it is a script on the same page, not a connection.
- **Share became Export.** The green button at the top right opened the sharing window; it now opens the
  export window. Its colour setting is named after it.
- **New texts are in English only for now.** Seven texts changed; other languages show them in English
  until someone translates them ([`docs/translating.md`](docs/translating.md)).
- **Some packages with socket code stay** because they do something else: the desktop bus, the display,
  sound, watching files. Each is listed with its reason in `xtask/src/offline.rs`.
- **Upstream's progress documents are kept with a note at the top**, since most of what they say still
  holds; pages only about removed features are deleted.

### Verification

Checked on Linux (x86-64) with Rust 1.100.1.

| Check | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo test --workspace` | 10,243 pass, 9 fail, 37 ignored. The same 9 fail in `cb77b11` (11,747 pass there): 6 `board_code_tests`, 2 `board_code_gutter_tests` and `small_caps_native_or_synthesised`. The rest of the difference is the tests of what was removed |
| `cargo xtask offline`, `layers`, `docs`, `assets` | pass |
| `cargo xtask wasm`: the web build and the example plugins for wasm32 | pass (the web build is checked, not run in a browser) |
| `packaging/check-app-specific.sh`, `packaging/linux/apprun-test.sh` | pass |
| The desktop app run with a trace of its network system calls: start, templates, menus, preferences, export window, plugins, libraries, icons, a board with a pasted web address, a prototype with an outside link, a restart with recovery | only local sockets, to the X11 display and the desktop bus; no internet socket, nothing listening |
| `figcraft-cli` exporting, and an MCP session on standard input and output, traced | no network system call |
| The windows that changed, looked at | as intended |
| macOS and Windows | not built or run |
| Installers (`.deb`, `.rpm`, AppImage, Flatpak, macOS, Windows) | not built |
