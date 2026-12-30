# FigCraft offline

This version of FigCraft makes no network connections and accepts none. This page says what was
removed, lists everything that still goes in or out, says what an app can't rule out, and how a check
keeps it this way. It is a fork of `storytold/figcraft` 0.21.0 (commit `cb77b11`).

## What was removed

The code is gone, not switched off, and so are the packages it used.

| Removed | What it did |
|---|---|
| Live sessions, on the local network and through a server | Shared a file with other people as you edited, opened a port on your computer, and could ask your router to let people in |
| `figcraft-server` | The server program for sharing, team libraries and plugin directories |
| Online files, team libraries on a server | Published and fetched files and libraries |
| `figcraft://` links that open the app | Let a web page start FigCraft and join a session. `figcraft://node/12` and the like remain as text inside the app |
| Update checks, and the installers they downloaded | Asked the vendor's site and GitHub |
| The AI assistant | Sent parts of your design to a model provider |
| The control channel (`--control`) and agents in the open window | Listened on a port of this computer |
| Plugin directories, and web requests by plugins | Downloaded plugins; fetched and sent data for them |
| Font and icon downloads, link previews, pictures for designs pasted from Figma | Fetched from the web |
| Opening a link in your browser | Links in text, on boards and in prototypes are copied instead |
| In the packages: the vendor's apt and yum repository, the Flatpak's network permission, the AppImage's update address, the link scheme | Added when you installed |

What this means for files and settings you already have:

- A file that was shared, or that used a library on a server, still opens with everything it copied.
  Adding a library by a server address is refused with the reason.
- A plugin that asks for web access (`permissions.network`) or for libraries on a server
  (`permissions.teamLibraries`) is refused with the reason.
- Settings of removed features stay in the settings file unread, so another version can still use
  them. That includes saved keys and tokens. They sit in FigCraft's settings folder (below), some in
  files of their own such as `agents.json`; delete them there if you don't want them kept.
- A `.deb` or `.rpm` of another version may have added the vendor's package repository to your
  system, and this version doesn't take it out. To remove it, delete
  `/etc/apt/sources.list.d/artcraft.sources` and `/etc/apt/keyrings/artcraft.gpg` (Debian, Ubuntu),
  `/etc/yum.repos.d/artcraft.repo` (Fedora) or `/etc/zypp/repos.d/artcraft.repo` (openSUSE). While it
  is there, a system update may replace this version with the vendor's.

## What goes in and out

### Files

- **Open:** `.figcraft`, `.fig`, `.jam`, `.penpot`, `.sketch`, `.xd`, `.svg`, and JSON in FigCraft's or
  Figma's file format.
- **Import and place:** pictures (PNG, JPEG, GIF, WebP, BMP, TIFF, HEIF, AVIF, camera raw), video,
  audio, CSV, Markdown, variables and code connections as JSON, font files.
- **Save and export:** `.figcraft`, `.fig` (experimental), PNG, JPEG, WebP, SVG, PDF, Android vectors,
  HTML prototypes, Markdown, CSV, ZIP, animations, variables, code and asset folders. An exported HTML
  prototype loads nothing from the web; links you put in the design are in it and work when clicked.
- **Libraries and branches** are local: a library is a `.figcraft` file, a branch is kept in its file.
- **Files it watches:** open files and linked pictures, to notice a change by another program.

### Folders of its own

- **Settings folder** (`~/.config/FigCraft` on Linux, `~/Library/Application Support/FigCraft` on
  macOS, `%APPDATA%\FigCraft` on Windows, or the folder `FIGCRAFT_CONFIG_DIR` names): preferences,
  recent files, the last session, projects, installed plugins, and recovery copies of unsaved work,
  written every few seconds so a crash loses little. A crash report is sent nowhere.
- **Fonts and icons, read only:** the system's font folders, the Craft apps' shared font folder, and
  the icons folder. To add an icon set, put its SVG files there as
  `<library>/<variant>/<name>.svg`; `icons.libraries` names the folder. To add a font, install it on
  the computer.
- **Temporary files:** pictures handed to PhotoCraft, and SVG copied on macOS.
- **Log:** messages go to standard error. There is no log file.

### The desktop

- **Clipboard:** text, HTML, pictures and SVG in; text, code, pictures and SVG out. Anything on the
  clipboard can be read by other programs, and by your system's clipboard sync if you use one.
- **Drag and drop:** files into the window.
- **Input:** keyboard, pointer, pen tablet, screen reader, and game controllers in prototypes
  (Windows).
- **Sound out:** the board timer's music and a timeline's audio.
- **System services:** file dialogs, file types, "show in folder", dark mode, language, reduced motion,
  and your account's name for comments (you can change it). On Linux these use local sockets: the
  Wayland or X11 display, the desktop bus (D-Bus) and the sound server.
- **Other programs:** Edit in PhotoCraft starts PhotoCraft with a copy of the picture.
- FigCraft has no printing, microphone, camera or screen capture feature.

### Command line, agents and plugins

- **`figcraft-cli`** reads and writes the files you name, standard input and output
  ([cli.md](cli.md)).
- **`figcraft-cli mcp`** lets an agent tool on this computer drive a session without a window, over
  standard input and output, inside the folders you name ([mcp.md](mcp.md)). It opens no port. The
  agent tool itself may well be online: what it reads from your design, it can send on.
- **Plugins** are folders you import. They run in a sandbox without files or network
  ([plugins.md](plugins.md)). A plugin can offer a file to save, and you choose where.
- **Environment variables** set the settings folder, fonts, graphics and window options.

### The web build

`apps/figcraft-web` runs in a browser, which has to load the page from somewhere. The page's scripts
talk to no server; the packaged page loads its own files from the site it came from. If you want no
network at all, use the desktop app.

## What the app can't rule out

- **A network drive or synced folder.** If you open or save a file there, your system reads and writes
  it over the network. Paths to other computers written inside a design are refused; a folder you pick
  yourself is yours to pick.
- **`DISPLAY` and `PULSE_SERVER`.** On Linux these can name another computer to show the window or play
  the sound. They are set outside the app and normally name this one.
- **Your system.** It may check an app's signature online before starting it, sync the clipboard, or
  report crashes to its maker.
- **Building.** Cargo downloads the packages in `Cargo.lock` from crates.io and GitHub, and the
  packaging scripts download their tools. After `cargo fetch --locked`, `cargo build --offline` works
  without the network. The built app needs none of it.

To have the system enforce it too, run the Flatpak, whose sandbox has no network, or block the app in
your firewall.

## How it stays that way

`cargo xtask offline` runs as part of `cargo xtask ci`. It fails when:

- **a dependency** is a network client, server, TLS, WebSocket or DNS package, checks for updates,
  reports crashes, or opens addresses in a browser. It reads Cargo's whole graph: every system, and
  build and test packages too. A few packages have some socket code and are here for something else,
  like the desktop bus or watching files; each has a row with its reason, and features that would add
  more are refused;
- **FigCraft's own code** (`crates/`, `apps/`, `plugins/`, tests aside) uses TCP or UDP, a browser
  request, or a call that opens an address;
- **a package** asks for network access, a link scheme, an update address or a package repository.

The lists and reasons are in `xtask/src/offline.rs`. The check reads names and source text. It can't
see a socket opened through raw system calls or inside a package it has a reason for, so a new row
there deserves a look.
