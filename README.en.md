# Pomodoro Rust (Tauri 2 Upgrade)

A frameless, transparent, always-on-top Pomodoro widget for Windows, with a tray icon
and native notifications.

This repository used to be built on **Electron 44 + React 18**. It has been rebuilt with
**Rust + Tauri 2**: the React 18 widget (`src/widget.js`) is reused unchanged in behaviour,
while the desktop shell, window management, tray, single-instance handling, notifications and
autostart are now implemented in Rust. Web content is rendered by the system **WebView2 Runtime**.

![Pomodoro widget](docs/screenshot.png)

[中文](README.md) · [MIT License](LICENSE)

---

## Before / After

| | Electron (v1.0.0) | Rust / Tauri (v2.0.0) |
| --- | --- | --- |
| Desktop runtime | Electron 44 (bundled Chromium + Node) | Rust + Tauri 2 + system WebView2 |
| Main process | Node.js (`main.js` + `preload.js`) | Rust (`src-tauri/src/main.rs`) |
| UI | React 18 | React 18 (same widget source) |
| Windows installer | Portable exe ≈ **98.44 MiB** | NSIS installer ≈ **1.4 MiB** |
| Standalone exe | — | release binary ≈ **3.7 MiB** |
| Size change | baseline | **≈ 98.5% smaller** |

> Baseline: the Electron `v1.0.0` portable asset `Pomodoro-1.0.0-portable.exe` (103,220,259 bytes).
> Exact sizes may vary by a few dozen KB with Rust/NSIS toolchain versions.

---

## Features

### Timer

- **Focus / Short break / Long break** cycle, default 25 / 5 / 15 minutes, all configurable
- Configurable **long-break interval** (default: one long break every 4 pomodoros)
- Start / Pause / Resume / Reset / Skip
- **Auto-start next phase** can be turned off
- Three-tone chime synthesised with WebAudio — **no audio files required**
- Windows system notification at phase end

### Interaction rules

- **While running or paused, the phase buttons are disabled**
- There are exactly two supported ways to change phase:
  - **Skip** — end the current phase following the long-break cadence; a skipped focus session
    **still counts** toward the cycle
  - **Reset** — return to idle, which is **the only time** manual phase switching is allowed
- The subtitle `Session n/N` shows progress within the current cycle

### Window

- Frameless + transparent + always-on-top, **no taskbar entry**
- Drag the title bar to move; position and size are remembered
- Click **⌄** to collapse into a small pill — **the window shrinks with it**
- When collapsed, **the pill itself is also a drag region**
- Click the **⌃** arrow to expand again
- Dragging off-screen snaps back into the work area
- Always-on-top is re-asserted every 2.5 seconds without stealing focus

### Tray

| Menu item | Effect |
| --- | --- |
| Show / Hide widget | Left-clicking the tray icon does the same |
| Always on top | Turn off to make it an ordinary window |
| Launch at login | Writes the current user's startup entry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`) |
| Quit | Really exits (closing the window does not) |

The tray tooltip shows live progress such as `番茄钟 · 专注 24:31`.

### Robustness

- A running timer **resumes after a refresh or restart** (absolute deadline is persisted)
- Single instance: launching again reveals, clamps, expands and highlights the existing window
- A syntax error in the inlined script **fails the build**
- The renderer writes `renderer-ready.json` once the React tree is mounted and measured

---

## Architecture

```
┌──────────────────── Rust desktop shell (src-tauri/src/main.rs) ───────────────────┐
│ Tauri 2: frameless/transparent/topmost window · tray menu · single instance       │
│          notifications · autostart                                                 │
│ Win32: work-area clamp · native drag · topmost guard (2.5s) · ShowWindow hide/show│
│ Data root: POMODORO_DATA_DIR / %LOCALAPPDATA%\Pomodoro / app-data beside the exe  │
└───────────────┬───────────────────────────────────────────────────────────────────┘
                │ Tauri IPC / events
┌───────────────▼──────────── WebView2 (system runtime) ─────────────────────────────┐
│ renderer/index.html (self-contained build artifact)                               │
│  React 18 UMD + src/widget.js + src/tokens.mjs (all inlined)                      │
│  window.pomodoroShell.{ platform, reportSize, setTooltip, notify, startDrag }     │
└────────────────────────────────────────────────────────────────────────────────────┘
```

### Design notes

- **One source of truth for the UI**: `src/widget.js` and `src/tokens.mjs` are still the only
  widget sources. `scripts/build-renderer.mjs` inlines them with React UMD into `renderer/index.html`.
- **Native dragging**: the title bar and pill body call `startDrag()` → Tauri `start_dragging()`.
  The expand arrow on the pill is excluded from the drag region so a drag never expands accidentally.
- **Native window control**: show/hide and always-on-top use Win32 APIs to avoid the Tauri/tao
  internal visibility flag getting out of sync with native `ShowWindow` (which otherwise makes
  "hide" a no-op or makes the window disappear when toggling always-on-top).
- **Adaptive data root**: `POMODORO_DATA_DIR`, then `%LOCALAPPDATA%\Pomodoro`; if AppData is
  not writable in a restricted environment it falls back to `app-data` beside the executable,
  then to the system temp directory. WebView2's user-data folder follows the same root.
- **Single instance**: `tauri-plugin-single-instance` calls `reveal_main`, emitting `reveal` so
  the renderer expands and pulses.

---

## Project layout

```
pomodoro-rust/
├─ package.json                # only React build deps + scripts
├─ make-icons.py               # writes icons to assets/ and src-tauri/icons/
├─ LICENSE                     # MIT
├─ src/
│  ├─ widget.js                # single source: timer engine + widget UI + styles
│  └─ tokens.mjs               # design tokens (light / dark CSS variables)
├─ scripts/
│  ├─ build-renderer.mjs       # generates renderer/index.html for Tauri
│  ├─ dom-test.mjs             # real-browser tests: widget (26 checks)
│  ├─ dom-test-tauri.mjs       # real-browser tests: Tauri shell contract (21 checks)
│  ├─ check-assets.mjs         # checks Tauri icon resources
│  ├─ make-screenshot.mjs      # generates docs/screenshot.png
│  └─ verify-all.mjs           # build + all tests (--package adds cargo tauri build)
├─ src-tauri/
│  ├─ Cargo.toml               # Rust package + Tauri plugins
│  ├─ tauri.conf.json          # window, bundle, icons
│  ├─ build.rs
│  ├─ capabilities/default.json
│  ├─ icons/                   # icon.ico / icon.png / tray.png
│  └─ src/main.rs              # all Rust shell logic
├─ assets/                     # original icons and resources
├─ docs/screenshot.png         # widget screenshot
└─ renderer/                   # build output (gitignored)
```

---

## Build & package

### Requirements

- **Windows 10 / 11 x64**
- **Rust** stable (built here with Rust 1.100.1, GNU toolchain `x86_64-pc-windows-gnu`)
- **Tauri CLI v2**: `cargo install tauri-cli --version "^2"`
- **Node.js ≥ 20** (only for the renderer build and DOM tests)
- **WebView2 Runtime** (usually present on Windows 10/11; NSIS install mode is set to `skip`)
- Optional: Python + Pillow (only for `npm run icons`)
- Optional: Chrome / Edge (only for DOM tests)

### Commands

```bash
npm install                # installs React UMD build deps only (no Electron)
npm run renderer           # generates renderer/index.html
npm run test               # widget DOM tests + Tauri shell DOM tests
npm run dev                # cargo tauri dev
npm run build              # cargo tauri build (release exe + NSIS installer)
node scripts/verify-all.mjs --package   # build + all tests + package
```

Artifacts:

- `src-tauri/target/release/pomodoro.exe`
- `src-tauri/target/release/bundle/nsis/Pomodoro_2.0.0_x64-setup.exe`

> If crates.io is slow on your network, configure a mirror (for example rsproxy) in a local
> `.cargo/config.toml` (already excluded via `.git/info/exclude` and not committed).

---

## Data directory

`window-state.json`, `app.log`, `renderer-ready.json` and the WebView2 user-data folder live
under one app data root:

1. `POMODORO_DATA_DIR` environment variable (portable / isolated testing)
2. `%LOCALAPPDATA%\Pomodoro`
3. `app-data\` beside the executable (portable build)
4. `Pomodoro\` under the system temp directory

The old Electron `%APPDATA%\番茄钟` data is never modified or deleted.

---

## Verification

- `scripts/dom-test.mjs`: 26/26 passing (widget logic, real browser)
- `scripts/dom-test-tauri.mjs`: 21/21 passing (Tauri shell contract, real browser)
- Live parity: Electron v1 and Rust/Tauri v2 were run side by side; the same interaction
  sequence (start / pause / resume / reset / skip / settings toggles / collapse / expand) was
  driven over WebView2/Chromium DevTools Protocol. UI text, state, disabled-button rules,
  collapsed size (136×60) and expanded size (264×298) matched. Single-instance reveal,
  close-to-tray, show/hide, always-on-top toggling, timer resume after restart and window
  position restoration were also exercised.

---

## License

[MIT](LICENSE)
