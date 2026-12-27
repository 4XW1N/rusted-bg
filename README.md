# Rusted BG

Live wallpapers for Windows, macOS, Linux and Android. Videos, pictures and GPU-drawn scenes play
behind the desktop icons, and a native window manages them. The desktop app is written in Rust.

- **Library** (start page): your own videos and pictures, the wallpapers you downloaded,
  six built-in procedural scenes, and your presets. Works offline.
- **Discover**: browses and downloads wallpapers from a GitHub repository,
  [4XW1N/rusted-bg](https://github.com/4XW1N/rusted-bg) by default.
- **Favorites**, **Editor** (colors, speed, brightness, particles, framing) and **Settings**.

**[Website](https://4xw1n.github.io/rusted-bg/)** |
**[Windows](https://github.com/4XW1N/rusted-bg/releases/latest/download/rusted-bg.exe)** |
**[macOS](https://github.com/4XW1N/rusted-bg/releases/latest/download/Rusted_BG.dmg)** |
**[Linux](https://github.com/4XW1N/rusted-bg/releases/latest/download/Rusted_BG-x86_64.AppImage)** |
**[Android](https://github.com/4XW1N/rusted-bg/releases/latest/download/rusted-bg.apk)** |
**[All releases](https://github.com/4XW1N/rusted-bg/releases)**

This repository holds the app's source, its website and the wallpaper catalog. The parts that only
the Linux version uses are not published here yet.

## Install

### Windows

Download `rusted-bg.exe` from the latest release and open it. The file is both the app and its
setup: the first time, it offers to install itself for your Windows account, without
administrator rights, or to run without installing. It is not code-signed, so Windows may show
a warning.

Setup copies the app to `%LOCALAPPDATA%\Programs\Rusted BG` and adds a Start menu shortcut. A
desktop shortcut and Start with Windows are optional. The app
looks for new versions and installs them with one click; opening a newer `rusted-bg.exe` works too.
To remove it, use Installed apps in Windows Settings; your library and settings are kept unless
you choose to delete them.

### Linux

Download `Rusted_BG-x86_64.AppImage` from the latest release. It needs a 64-bit Intel or AMD PC
with glibc 2.35 or newer, such as Ubuntu 22.04. Make it executable and open it:

```bash
chmod +x Rusted_BG-x86_64.AppImage
./Rusted_BG-x86_64.AppImage
```

It offers to install itself for your account, without a password, and adds an app menu entry. The
installed app finds later versions itself. `--portable` runs it without the setup.

The wallpaper needs an X11 desktop, or a Wayland one that offers layer-shell or Xwayland. Known
limits:

- On KDE Plasma the wallpaper may cover the desktop icons.
- On GNOME the Activities overview shows the normal background. With Wayland, "Pause for other
  apps" cannot see native Wayland windows there.
- Files cannot be dragged into the window on Wayland; use the import button.

### Android

Download `rusted-bg.apk` from the latest release on a phone with Android 8 or newer and open it.
The app finds later versions itself. Its source is in `android`.

### macOS

Download `Rusted_BG.dmg` from the latest release. It needs macOS 11 or newer. Open it and drag
Rusted BG to Applications. The app is not notarized by Apple, so macOS blocks it the first time:
open System Settings > Privacy & Security, scroll down and choose Open Anyway. The app finds later
versions itself.

The Mac version is new. It passes its tests on an Apple silicon Mac, but has not been tried on an
Intel Mac or with several screens. The app and its updater are built and tested by the workflow in
`.github/workflows/macos.yml`, which runs the scripts in `packaging/macos`.

## Build from source

Needs Windows 10 or 11, a DirectX 12 graphics driver and stable Rust. The GNU toolchain also
needs MinGW-w64 with `windres` on the path.

```powershell
# Optional: keeps gigabytes of build files out of a folder synced by OneDrive
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\rusted-bg-target"

cargo build --release
& "$env:CARGO_TARGET_DIR\release\rusted-bg.exe"
```

A release build shows the setup when it is opened from outside the install folder; add
`--portable` to skip it. Closing the window leaves the wallpaper running. To stop it, use
Settings in the app or run `rusted-bg --stop`.

| Command | What it does |
|---|---|
| `rusted-bg --demo` | Try the interface with temporary storage and a local catalog. Never touches the desktop; marked with a DEMO badge. |
| `rusted-bg --page NAME` | Opens `library`, `discover`, `favorites`, `editor` or `settings`. |
| `rusted-bg --capture FILE` | Saves a picture of the window and exits. |
| `rusted-bg --portable` | Opens the app without the setup. |
| `rusted-bg --setup`, `--uninstall` | Opens the setup or the removal window (Windows and Linux). |
| `rusted-bg --status` | Prints playback state and measurements as JSON. |
| `rusted-bg --restore` | Starts the last wallpaper; used by "Start with Windows". |
| `rusted-bg --stop` | Stops cleanly and restores the normal wallpaper. |

Shortcuts: Ctrl+1 to Ctrl+5 change page, Ctrl+F searches, Ctrl+I imports, F5 refreshes the
catalog, Escape closes.

## Adding wallpapers to Discover

Add the files to `thumbnails`, `previews` and `wallpapers`, add an entry to `catalog.json`, and
push to `main`. Discover and the website both read that file. The
[catalog guide](examples/catalog/README.md) explains every field. Do not move these files:
installed copies of the app read them from this location. The repository, branch and path the
app uses can be changed under Settings.

## Layout

| Path | Contents |
|---|---|
| `crates/manager` | The program: the window (egui, eframe, wgpu) and the setup |
| `crates/renderer` | The wallpaper process, built into the same program |
| `crates/media` | Video playback, thumbnails, picture loading, MP4 writing |
| `crates/procedural` | GPU engine for the shaders in `assets/shaders` |
| `crates/catalog` | Catalog parsing, cache, resumable downloads |
| `crates/storage` | Settings, library, managed files |
| `crates/platform` | Monitors, power, autostart, shortcuts, process metrics, logging |
| `crates/shared` | Types and the messages between the two processes |
| `catalog.json`, `thumbnails`, `previews`, `wallpapers` | The live catalog |
| `examples/catalog` | A copy of the catalog for demo mode, with the guide and JSON schema |
| `index.html`, `site` | The website |
| `android` | The Android app |
| `packaging/macos` | The macOS app build and its tests |
| `build-release.ps1`, `third-party-licenses.py` | Release program and third-party licence list |

Settings and the library are in `%APPDATA%\RustedBG`; wallpapers, caches and logs are in
`%LOCALAPPDATA%\RustedBG`. On Linux they are in `~/.config/rusted-bg` and
`~/.local/share/rusted-bg`.

## How it works

**Video** on Windows uses Media Foundation: hardware decoding through DXVA, nothing to
redistribute, and no codec licences to pass on. Frames go from the decoder to the screen on
the GPU. If hardware decoding fails, software decoding takes over. H.264 MP4 always works.
WebM (VP9, AV1) and HEVC depend on the video extensions from the Microsoft Store; the app
says so when one is missing.

On Linux a small ffmpeg, bundled in the AppImage, decodes in its own process, with VA-API or
NVIDIA hardware decoding where it works and software decoding otherwise.

**The desktop**: on Windows the renderer places one window per monitor behind the icons, supports both
the classic and the Windows 11 24H2 desktop structure, and attaches again when Explorer
restarts or monitors change. This structure is not a documented Windows interface, so a
future update may need changes in `crates/renderer/src/desktop.rs`. On Linux it uses a layer-shell background surface
or an X11 desktop window.

**One file, two processes.** The app starts itself a second time as the wallpaper renderer.
They talk over a named pipe, or a Unix socket on Linux, limited to this computer. If the renderer crashes, the window
stays usable, restarts it once and then offers a button.

**Pausing.** The wallpaper plays while you are on the desktop. As soon as another app is in use,
video decoding and drawing stop on every monitor and the last frame stays. "Pause for other
apps" in Settings offers looser rules, such as pausing only for fullscreen apps. A shader
wallpaper that starts behind another app first draws 240 still frames (8 s at 30 FPS), because
an AMD driver thread otherwise keeps a processor core busy.

**Catalogs are data only.** Addresses must be HTTPS, files are size-limited, checked against
their SHA-256 and recognised by content before they are added. No tokens are stored.

## Tests

```powershell
cargo test --workspace
cargo test -p catalog -- --ignored   # downloads the public catalog
```

## Measurements

Release build, Ryzen 7 4700U with integrated Radeon graphics, one 1920x1080 60 Hz monitor,
30 FPS limit. Samples of about ten seconds, as reported by the renderer and Windows.

| Renderer | CPU | GPU | Memory | Average frame | 95th percentile |
|---|---|---|---|---|---|
| 1080p H.264 video | 0.9 % | 9.6 % | 144 MB | 33.4 ms | 34.1 ms |
| Neon Horizon shader | 0.5 % | 17.4 % | 207 MB | 33.3 ms | 33.7 ms |
| Aurora Drift shader | 0.7 % | 19.6 % | 207 MB | 33.3 ms | 33.8 ms |

The video dropped no frames. The shaders missed 20 and 11 of about 440, counted from the
moment they were applied. The first picture appears about 1.2 s after the renderer starts.
The window uses 220 MB and 0.04 % CPU while idle.

Not tested on real hardware: several monitors, monitor or DPI changes, restarting Explorer,
running on battery, dedicated graphics cards, and the effect on games.

## Licence

[MIT](LICENSE). The program also contains open source software by others; their licences are in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) and under Settings in the app.
