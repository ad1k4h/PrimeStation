# PrimeStation `v1.0.0`

**Beyond Console Gaming** — A native PlayStation 5–inspired console experience for Windows x64 PCs. Launch PrimeStation and your PC transforms into a pure, keyboard-free living-room console with full DualSense support, live hardware temperature widgets, multi-source HD game artwork, a native Chromium web browser, a built-in native BitTorrent client identifying as `PrimeStation 1.0.0`, and GitHub auto-updates.

## Highlights

- **Authentic PS5 Console Interface & Cinematic Boot Animation**: Custom animated PrimeStation boot sequence with golden-sapphire stardust wave & SVG logo reveal, fullscreen-first Games / Media home screen with crisp brand logos, Game Hub (descriptions, metadata, HD screenshots), PS5 Control Center overlay dock, and synthesized PS5-style soundscape.
- **Customizable Live Widgets & Hardware Temperatures**: Pin live **CPU load & °C temperature**, **GPU load, VRAM & °C temperature**, **RAM**, **Storage**, **DualSense battery**, **PrimeTorrent speeds**, and **Uptime** directly to your Home Screen as PS5 glass cards or a compact HUD strip.
- **Full DualSense (PS5 Controller) Support**: Native Rust HID driver over **USB & Bluetooth** supporting the PS Button, Touchpad cursor, live battery & charging indicator, dynamic game-synced RGB Lightbar, haptic feedback/rumble, and adaptive trigger clicks — plus automatic Gamepad API fallback.
- **Zero-Keyboard Operation**: Built-in translucent On-Screen Virtual Keyboard (English QWERTY & Hungarian QWERTZ with accented characters) and a controller-navigable disk/folder/file picker.
- **Universal Game Detection + Multi-Source HD Artwork**:
  - Auto-discovers installed games from **Steam**, **Epic Games**, **GOG Galaxy**, **Xbox / Game Pass**, **Ubisoft Connect**, and **EA**, plus standalone/retro/downloaded `.exe` games (e.g. `Pragmata.exe`).
  - Automatically fetches HD covers, full-bleed heroes, transparent logos, screenshots, and localized descriptions (EN & HU) across **Steam Store**, **Epic Games Store**, **GOG Catalog**, **Wikipedia**, plus optional **SteamGridDB** and **RAWG.io** API keys — and supports setting custom local cover/hero images.
- **Integrated PrimeBrowser**: Embedded native WebView2 Chromium browser with custom brand Quick Dial tiles, DualSense Stick/Touchpad virtual cursor, L2/R2 scrolling, virtual keyboard input, and automatic `magnet:` link interception.
- **Built-in Native PrimeTorrent Client**: Pure-Rust embedded BitTorrent engine (zero external binaries needed!) that announces itself to peers & trackers as **`PrimeStation 1.0.0`** (`-PS1000-...`), with automatic game import on completion — plus optional external Transmission RPC mode.
- **Bilingual (English & Hungarian)**: Defaults to **English**, switchable live to **Magyar (Hungarian)** in Settings.
- **GitHub Actions CI/CD & In-App Updater**: Automatic Windows x64 NSIS & MSI builds and in-app updates from `github.com/ad1k4h/PrimeStation`.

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

Every push to `main` builds a Windows x64 NSIS installer artifact via `.github/workflows/ci.yml`. To publish an official GitHub Release:

```bash
git tag v1.0.0
git push origin v1.0.0
```

## Support & Credits

**PrimeStation 2027 © Adam "ad1k4h" Kecskes**

If you enjoy PrimeStation, you can support development via PayPal: [paypal.me/ad1k4h](https://www.paypal.com/paypalme/ad1k4h)
