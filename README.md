# PrimeStation

**Beyond Console Gaming** — A native PlayStation 5–inspired console experience for Windows x64 PCs. Launch PrimeStation and your PC transforms into a pure, keyboard-free living-room console with full DualSense support, automatic multi-platform & standalone game detection, HD artwork & metadata, an embedded Chromium web browser, an integrated Transmission torrent client, and built-in GitHub auto-updates.

## Highlights

- **Authentic PS5 Console Interface**: Fullscreen-first home screen with Games / Media tabs, animated squircle tile ribbon, dynamic full-bleed HD hero artwork, floating bokeh ambience, Game Hub (descriptions, metadata, HD screenshot gallery), Control Center overlay dock, and synthesized PS5-style UI soundscape.
- **Full DualSense (PS5 Controller) Support**: Native Rust HID driver over **USB & Bluetooth** supporting the PS Button, Touchpad cursor, real-time battery & charging indicator, dynamic game-synced LED Lightbar, haptic feedback/rumble, and adaptive trigger tactile clicks — plus automatic Web Gamepad API fallback for any other controller.
- **Zero-Keyboard Operation**: Built-in translucent On-Screen Virtual Keyboard (English QWERTY & Hungarian QWERTZ with accented characters) and a controller-navigable disk/folder/file picker.
- **Universal Game Detection + Automatic Artwork**:
  - Auto-discovers installed games from **Steam**, **Epic Games**, **GOG Galaxy**, **Xbox / Game Pass**, **Ubisoft Connect**, and **EA**.
  - Smart standalone folder & executable scanner for platform-independent, retro, or downloaded `.exe` games (e.g. `Pragmata.exe`) with automatic release-tag cleaning.
  - Zero-key automatic HD cover art, full-bleed hero banners, transparent logos, screenshots, accent color extraction, and localized descriptions (English & Hungarian), plus optional SteamGridDB key support.
- **Integrated PrimeBrowser**: Embedded native WebView2 Chromium browser with Quick Dial bookmarks, DualSense Stick/Touchpad virtual cursor, L2/R2 smooth scrolling, virtual keyboard typing, and automatic `magnet:` link interception directly into Transmission.
- **Integrated Transmission Torrent Client**: Bundles `transmission-daemon.exe` automatically in Windows x64 builds, connects via native Transmission RPC, displays live speeds/peers/ETA/files in a PS5 UI, and automatically scans completed downloads to import newly downloaded games onto your Home Screen.
- **Bilingual (English & Hungarian)**: Defaults to **English**, switchable live to **Magyar (Hungarian)** in Settings.
- **GitHub Actions CI/CD & In-App Updater**: Automatically builds Windows x64 NSIS & MSI installers on GitHub Actions and lets users check, download, and install updates straight from `github.com/ad1k4h/PrimeStation` releases.

## DualSense Controls

| Button | Action |
| :--- | :--- |
| **D-Pad / Left Stick** | Navigate menus, tiles, and keyboard |
| **✕ (Cross)** | Confirm / Play Game / Click in Browser |
| **○ (Circle)** | Back / Close overlay |
| **□ (Square)** | Add `.exe` / Add `.torrent` / Address Bar / Backspace |
| **△ (Triangle)** | Scan Library / Add Magnet / Type in Browser / Space |
| **L1 / R1** | Switch Games & Media tabs / Filter tabs / Browser History |
| **L2 / R2** | Smooth scroll in Browser / Shift & Submit in Keyboard |
| **OPTIONS** | Game Options / Torrent Actions / Quick Dial |
| **PS Button** (`Tab` / `F1`) | Open / Close PS5 Control Center anywhere |
| **Right Stick / Touchpad** | Virtual Mouse Cursor in PrimeBrowser |

## Development (macOS & Windows)

Prerequisites: **Node.js 22+** and **Rust (stable)**.

```bash
npm install
PRIMESTATION_WINDOWED=1 npm run tauri:dev
```

## Building & Releasing Windows x64 on GitHub

Every push to `main` runs `.github/workflows/ci.yml` on `windows-latest`, bundles the official Windows x64 `transmission-daemon.exe`, and produces a downloadable Windows x64 NSIS installer artifact.

To publish an official release (which the in-app **System Software Update** automatically detects and installs):

```bash
git tag v0.1.0
git push origin v0.1.0
```

`.github/workflows/release.yml` automatically builds the signed/unsigned Windows x64 `.exe` (NSIS) and `.msi` installers with bundled Transmission and publishes them to **GitHub Releases**.
