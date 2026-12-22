# PrimeStation `v1.0.0`

**Beyond Console Gaming** — A native PlayStation 5–inspired console experience for Windows x64 PCs. Launch PrimeStation and your PC transforms into a pure, keyboard-free living-room console with a customizable PS5 Dashboard & live gaming news, DualSense & DUALSHOCK 4 battery/charging telemetry, multi-source HD artwork & video trailers, a native Chromium browser with custom favicon bookmarks, a built-in native BitTorrent client (`PrimeStation 1.0.0`), and GitHub auto-updates.

## Highlights

- **Authentic PS5 Console Interface & Cinematic Boot Animation**: Custom animated PrimeStation boot sequence with golden-sapphire stardust wave & SVG logo reveal, fullscreen-first Games / Media home screen, Game Hub (descriptions, metadata, **HD trailers/videos**, and screenshots), PS5 Control Center overlay dock, and synthesized PS5-style soundscape.
- **In-Game PS Button Overlay, Running Apps Switcher & Power Menu**: Hold or tap the **PS Button** at any time — **even while playing a game** — to view all **Running Applications** spawned by PrimeStation (running game, live PrimeBrowser session, active ISO installer). Press **OPTIONS** on any running app to **Close Application** (just like PlayStation 5, cleanly silencing & destroying PrimeBrowser or closing games), open quick **PrimeBrowser & Bookmarks** (e.g. `ncore.pro`), view live **Notifications**, and access PC Power Controls (**Standby / Sleep**, **Hibernate**, **Restart**, **Shut Down**).
- **Full Theme, Wallpaper & Animation Customization**: Choose from **7 built-in animated console themes** (PS5 Classic Cobalt, 30th Anniversary Gold, Cyber Neon, Northern Aurora, Crimson Eclipse, Deep Space Nebula, Pure Obsidian OLED) or pick a **custom wallpaper image**, configure **5 animation styles** (Silk Waves, Aurora Borealis, Bokeh Stardust, Cyber Grid, Static), animation speed, particle density, glass blur depth, accent color, card shimmer, and focus pulse.
- **Smart Always-on-Top Console Window**: Fullscreen console mode automatically stays Always on Top, disables Always on Top in Windowed mode, and yields strictly to any running game so the game remains on top.
- **100% Controller-Only Spatial Navigation**: Every single element — Top Bar (Search, Settings, Player Profile, DualSense Battery, Network), Dashboard widgets & gaming news, Game Hub trailers & screenshots, Settings two-pane toggles & sliders, Control Center overlay panels, and modals — is reachable via D-Pad, Left Stick, and Right Stick smooth scroll.
- **Dedicated PS5 Dashboard Tile + Multi-Vendor GPU Telemetry**: Sits right next to Game Library just like the PS5 Welcome Hub — featuring detailed **Thermals & Performance** with dedicated **NVIDIA** (clock, wattage, fan, VRAM, driver), **AMD Radeon** (WDDM 3D load, dedicated VRAM, driver, temps), **Intel**, and **macOS Apple Metal** GPU cards, **Storage & Drives**, **Controller Battery**, **PrimeTorrent Activity**, **Quick Launch**, and a **Live Gaming News Feed** (English & Hungarian).
- **System Network, Wi-Fi, Bluetooth & Audio Output Controls**: Live Ethernet / Wi-Fi status & traffic in the Top Bar and Settings (scan & connect Wi-Fi networks with on-screen keyboard), Bluetooth accessories list with **Pair New Device**, **Disconnect**, and **Forget / Unpair**, and real OS System Master Volume, Mute, and Audio Output device controls.
- **Universal Game Detection + Exclusion Blacklist + Custom Name Manual Add**:
  - Auto-discovers installed games from **Steam**, **Epic Games**, **GOG Galaxy**, **Xbox / Game Pass**, **Ubisoft Connect**, and **EA**, plus standalone/retro/downloaded `.exe` games (e.g. `Pragmata.exe`).
  - **Exclude unwanted detected titles** permanently from future scans (with 1-click Restore in Settings).
  - Add any `.exe` manually in **Settings → Game Library & Artwork** with a **custom game name** so PrimeStation automatically fetches the matching HD cover, full-bleed hero, transparent logo, icon, screenshots, **official video trailers**, and localized descriptions (EN & HU).
- **Integrated PrimeBrowser & Custom Media Bookmarks**: Embedded native WebView2 Chromium browser with crisp brand tiles, DualSense Stick/Touchpad virtual cursor, L2/R2 scrolling, automatic `magnet:` interception, and **custom Media bookmarks** (e.g. `ncore.pro`) that automatically display the website's real Favicon.
- **Built-in Native PrimeTorrent Engine + Multi-Folder Destination Picker + ISO Installer**: Pure-Rust embedded BitTorrent client with multiple saved download drives/folders (1-click destination picker on every magnet or `.torrent` import), queue reordering Up/Down, max active torrents, max active worker threads, max peer connections, speed limits, listen port, DHT/UPnP/uTP/LSD/IPv4-only, native **ISO mounting & setup.exe installer workflow**, and completion notifications.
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
| **PS Button (Hold / Tap)** (`Tab` / `F1`) | Summon Bottom Overlay (even in-game), Switch/Close Game, Bookmarks & Power Menu |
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
