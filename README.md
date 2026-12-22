# PrimeStation `v1.0.0`

**Beyond Console Gaming** — A native next-gen living-room gaming console interface for Windows x64 PCs. Launch PrimeStation and your PC transforms into a pure, keyboard-free console with a customizable Gamer Dashboard & customizable Gaming/Esports News Portals (`Esport1`, `PC Guru`, `GameStar HU`, `IGN Hungary`, `Gamekapocs`, `GAMEPOD.hu`, `PC Gamer`, `IGN`, `VGC`, `DSOGaming`, `Eurogamer`, `GameSpot` + custom RSS feeds), DualSense & DUALSHOCK 4 battery/charging telemetry, multi-source HD artwork & video trailers, a native Chromium browser with custom favicon bookmarks, a built-in native BitTorrent client (`PrimeStation 1.0.0`), and GitHub auto-updates.

## Highlights

- **2026 4K Dual-Act Cinematic Boot Intro (`ad1k4h` & `PrimeStation`)**: Crisp native 4K HiDPI vector & canvas startup sequence with **Act 1** (`ad1k4h Interactive Entertainment` molten-gold diamond + cathedral synth chord) and **Act 2** (OLED obsidian 3D isometric `PrimeStation` monolith + crystal bell arpeggio + `Engineered by Adam "ad1k4h" Kecskes`), replayable anytime from Settings.
- **Full Audio, 22 Themes, Seasonal FX & Live 4K Dynamic Wallpapers**: Independent toggles for menu SFX, boot audio, and ambient music; **22 curated console themes** (including 6 girly/pastel/glam themes: **Sakura Rose Blossom**, **Cotton Candy Pastel**, **Velvet Berry Glam**, **Diamond Ice Rose**, **Peach Sunset Cream**, **Lavender Dream Mist**, plus **Christmas Hearth Gold**, **Winter Holiday Frost**, **Esports Volt Lime**, **Abyssal Deep Ocean**, **Magma Forge**, **Tokyo Rain Midnight**); **9 canvas effects** (`Auto Seasonal`, `Winter Snowfall`, `Sakura Petals`, `Autumn Leaves`, `Silk Waves`, `Aurora`, `Bokeh Stardust`, `Cyber Grid`); **Live 4K Wallhaven Online Wallpaper Gallery** (12 SFW categories + opt-in 18+ toggle strictly OFF by default) with local offline caching; PS-style **slide-in corner notifications**; witty bilingual **time-of-day, seasonal & holiday greetings**.
- **Automatic Game Performance Mode & Strict In-Game Input Lockout**: While any game runs, PrimeStation strictly locks all controller & keyboard input (only **holding the PS Button ≥ 0.5s** summons the In-Game Overlay to return to PrimeStation or close the game), halts canvas/CSS/Framer Motion animations, disables GPU `backdrop-filter` blur, suspends Dashboard & telemetry polling, drops Windows process priority (`BELOW_NORMAL_PRIORITY_CLASS`) & trims RAM, and optionally auto-pauses PrimeTorrent — fully customizable in **Settings → Performance & Game Mode**.
- **In-Game PS Button Overlay, Mouse Power/Exit Button & Running Apps Switcher**: Hold or tap the **PS Button** at any time — **even while playing a game** — OR click the dedicated **`⏻` Power / Exit** button in the top bar (available on Home, Settings, Library, Torrents, and bottom bar) with a mouse to immediately open the **Power & Exit Menu** (**Close PrimeStation**, **Minimize to Desktop**, **Standby / Sleep**, **Hibernate**, **Restart**, **Shut Down**) or view & close **Running Applications** with **OPTIONS**.
- **Customizable Gaming & Esports News Portals**: Enable or disable Hungarian & international news portals (**Esport1**, **PC Guru**, **GameStar HU**, **IGN Hungary**, **Gamekapocs**, **GAMEPOD.hu**, **PC Gamer**, **IGN**, **VGC**, **DSOGaming**, **Eurogamer**, **GameSpot**) or add any custom RSS/Atom feed URL directly in **Settings → Gaming News Portals**, with live portal filter chips & a featured hero lead story on the Dashboard.
- **Smart Always-on-Top Console Window & Rock-Solid Persistence**: Fullscreen console mode automatically stays Always on Top, respects Windowed mode without snapping back, yields to running games, guards against accidental reloads/crashes, and saves all settings atomically.
- **100% Controller-Only Spatial Navigation**: Every element — Top Bar (Search, Settings, Player Profile, DualSense Battery, Network), Dashboard widgets & gaming news, Game Hub trailers & screenshots, Settings two-pane toggles & sliders, Control Center overlay panels, and modals — is reachable via D-Pad, Left Stick, and Right Stick smooth scroll.
- **Dedicated Dashboard Tile + Multi-Vendor GPU Telemetry**: Detailed **Thermals & Performance** with dedicated **NVIDIA** (clock, wattage, fan, VRAM, driver), **AMD Radeon** (WDDM 3D load, dedicated VRAM, driver, temps), **Intel**, and **macOS Apple Metal** GPU cards, **Storage & Drives**, **Controller Battery**, **PrimeTorrent Activity**, **Quick Launch**, and live Gaming News.
- **System Network, Wi-Fi, Bluetooth & Audio Output Controls**: Live Ethernet / Wi-Fi status & traffic in the Top Bar and Settings (scan & connect Wi-Fi networks with on-screen keyboard), Bluetooth accessories list with **Pair New Device**, **Disconnect**, and **Forget / Unpair**, and real OS System Master Volume, Mute, and Audio Output device controls.
- **Universal Game Detection + Exclusion Blacklist + Custom Name Manual Add**:
  - Auto-discovers installed games from **Steam**, **Epic Games**, **GOG Galaxy**, **Xbox / Game Pass**, **Ubisoft Connect**, and **EA**, plus standalone/retro/downloaded `.exe` games (e.g. `Pragmata.exe`).
  - **Exclude unwanted detected titles** permanently from future scans (with 1-click Restore in Settings).
  - Add any `.exe` manually in **Settings → Game Library & Artwork** with a **custom game name** so PrimeStation automatically fetches the matching HD cover, full-bleed hero, transparent logo, icon, screenshots, **official video trailers**, and localized descriptions (EN & HU).
- **Integrated PrimeBrowser & Custom Media Bookmarks**: Embedded native WebView2 Chromium browser with crisp brand tiles, DualSense Stick/Touchpad virtual cursor, L2/R2 scrolling, automatic `magnet:` interception, permanent browser close, and **custom Media bookmarks** (e.g. `ncore.pro`) displaying real site Favicons.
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
| **OPTIONS** | Game Options / Close Running App / Torrent Actions / Remove Custom Bookmark / Quick Dial |
| **PS Button (Hold / Tap)** (`Tab` / `F1`) | Summon Bottom Overlay (even in-game), Running Apps Switcher, Bookmarks & Power Menu |
| **Right Stick / Touchpad** | Virtual Mouse Cursor in PrimeBrowser & Smooth Scroll |

## Development (macOS & Windows)

Prerequisites: **Node.js 22+** and **Rust (stable)**.

```bash
npm install
PRIMESTATION_WINDOWED=1 npm run tauri:dev
```

## Building & Auto-Updating Windows x64 on GitHub

Every push to `main` builds a Windows x64 NSIS installer via `.github/workflows/ci.yml` and automatically updates the rolling `v1.0.0` GitHub Release. PrimeStation automatically checks for new builds/versions on launch, pops up the **Update Available** modal, downloads with a live progress bar, installs silently, and relaunches automatically.

For private repositories, generate a **GitHub Fine-Grained Personal Access Token** (`GitHub → Settings → Developer settings → Personal access tokens → Fine-grained tokens`):
- **Repository access:** `Only select repositories` → `ad1k4h/PrimeStation`
- **Repository permissions:** `Contents: Read-only` (plus automatic `Metadata: Read-only`)
- Paste the token in **Settings → System → GitHub Token**.

To publish a new versioned GitHub Release:

```bash
git tag v1.0.0
git push origin v1.0.0
```

## Support & Credits

**PrimeStation 2027 © Adam "ad1k4h" Kecskes**

If you enjoy PrimeStation, you can support development via PayPal: [paypal.me/ad1k4h](https://www.paypal.com/paypalme/ad1k4h)
