# PrimeStation `v1.0.0`

**Beyond Console Gaming** — A native PlayStation 5–inspired console experience for Windows x64 PCs. Launch PrimeStation and your PC transforms into a pure, keyboard-free living-room console with a customizable PS5 Dashboard & live gaming news, DualSense & DUALSHOCK 4 battery/charging telemetry, multi-source HD artwork & video trailers, a native Chromium browser with custom favicon bookmarks, a built-in native BitTorrent client (`PrimeStation 1.0.0`), and GitHub auto-updates.

## Highlights

- **Authentic PS5 Console Interface & Cinematic Boot Animation**: Custom animated PrimeStation boot sequence with golden-sapphire stardust wave & SVG logo reveal, fullscreen-first Games / Media home screen, Game Hub (descriptions, metadata, **HD trailers/videos**, and screenshots), PS5 Control Center overlay dock, and synthesized PS5-style soundscape.
- **Dedicated PS5 Dashboard Tile + Top-Bar Mini-Widgets**: Sits right next to Game Library just like the PS5 Welcome Hub — featuring detailed **Thermals & Performance** (CPU/GPU °C, VRAM, RAM, live hardware sensors), **Storage & Drives**, **Controller Battery**, **PrimeTorrent Activity**, **Quick Launch**, and a **Live Gaming News Feed** (English & Hungarian). Optionally pin compact CPU/GPU temp, RAM, or download speed pills to the top-right status bar while keeping game screens completely clean.
- **Full DualSense & DUALSHOCK 4 Support**: Native Rust HID driver over **USB & Bluetooth** supporting DualSense, DualSense Edge, and DUALSHOCK 4 (v1/v2/dongle) with live segmented battery bars, charging state, PS Button, Touchpad cursor, dynamic game-synced RGB Lightbar, haptic rumble, and adaptive trigger clicks — plus automatic Gamepad API fallback.
- **Zero-Keyboard Operation**: Built-in translucent On-Screen Virtual Keyboard (English QWERTY & Hungarian QWERTZ with accented characters) and a controller-navigable disk/folder/file picker.
- **Universal Game Detection + Multi-Source HD Artwork & Trailers**:
  - Auto-discovers installed games from **Steam**, **Epic Games**, **GOG Galaxy**, **Xbox / Game Pass**, **Ubisoft Connect**, and **EA**, plus standalone/retro/downloaded `.exe` games (e.g. `Pragmata.exe`).
  - Fetches HD covers, full-bleed heroes, transparent logos, screenshots, **official video trailers**, and localized descriptions (EN & HU) across **Steam Store**, **Epic Games Store**, **GOG Catalog**, **Wikipedia**, plus optional **SteamGridDB** and **RAWG.io** API keys — and supports setting custom local cover/hero images.
- **Integrated PrimeBrowser & Custom Media Bookmarks**: Embedded native WebView2 Chromium browser with crisp brand tiles, DualSense Stick/Touchpad virtual cursor, L2/R2 scrolling, automatic `magnet:` interception, and **custom Media bookmarks** (e.g. `ncore.pro`) that automatically display the website's real Favicon.
- **Built-in Native PrimeTorrent Engine**: Pure-Rust embedded BitTorrent client identifying to peers as **`PrimeStation 1.0.0`** (`-PS1000-...`) with full network controls (custom download directory, download/upload speed limits, max peers/connections, listen port, DHT, UPnP, uTP, LSD, IPv4-only) and automatic game import on completion — plus optional external Transmission RPC mode.
- **Bilingual (English & Hungarian)**: Defaults to **English**, switchable live to **Magyar (Hungarian)** in Settings.
- **GitHub Actions CI/CD & In-App Updater**: Automatic Windows x64 NSIS & MSI builds and in-app updates from `github.com/ad1k4h/PrimeStation`.

## DualSense / DUALSHOCK Controls

| Button | Action |
| :--- | :--- |
| **D-Pad / Left Stick** | Navigate menus, tiles, and keyboard |
| **✕ (Cross)** | Confirm / Play Game / Play-Pause Trailer / Click in Browser |
| **○ (Circle)** | Back / Close overlay |
| **□ (Square)** | Add `.exe` / Add `.torrent` / Address Bar / Backspace |
| **△ (Triangle)** | Scan Library / Add Magnet / Type in Browser / Space |
| **L1 / R1** | Switch Games & Media tabs / Filter tabs / Seek Trailer / Browser History |
| **L2 / R2** | Smooth scroll in Browser / Shift & Submit in Keyboard |
| **OPTIONS** | Game Options / Torrent Actions / Remove Custom Bookmark / Quick Dial |
| **PS Button** (`Tab` / `F1`) | Open / Close PS5 Control Center anywhere |
| **Right Stick / Touchpad** | Virtual Mouse Cursor in PrimeBrowser |

## Development (macOS & Windows)

Prerequisites: **Node.js 22+** and **Rust (stable)**.

```bash
npm install
PRIMESTATION_WINDOWED=1 npm run tauri:dev
```

## Building & Releasing Windows x64 on GitHub

Every push to `main` builds a Windows x64 NSIS installer artifact via `.github/workflows/ci.yml`. To publish an official GitHub Release:

```bash
git tag v1.0.0
git push origin v1.0.0
```

## Support & Credits

**PrimeStation 2027 © Adam "ad1k4h" Kecskes**

If you enjoy PrimeStation, you can support development via PayPal: [paypal.me/ad1k4h](https://www.paypal.com/paypalme/ad1k4h)
