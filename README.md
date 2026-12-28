# PrimeStation

PrimeStation is a native fullscreen console shell for Windows x64 PCs. It turns a gaming PC connected to a TV or monitor into a controller-first living-room console—no keyboard or mouse needed.

Website: [primestation.ad1k4h.com](https://primestation.ad1k4h.com)  
Discord: [discord.gg/g3F4bQ6pRJ](https://discord.gg/g3F4bQ6pRJ)

## What it does

- **Unified game library:** Automatically detects installed games from Steam, Epic Games, GOG, Xbox/Game Pass, Ubisoft Connect, EA, and standalone `.exe` titles (with a smart bottom-up scanner and interactive launcher picker when multiple `.exe` files exist). Includes custom artwork, tile crop editor, HowLongToBeat completion times, exclusion lists, and in-app uninstallation.
- **Full controller support:** Native HID support for DualSense, DualSense Edge, DualShock 4, and XInput Xbox controllers (Wireless Adapter, Bluetooth, USB) with dynamic button prompts, battery & charging alerts, built-in controller speaker volume control, optional per-game ViGEmBus translation, and a hotkey-activated desktop mouse mode for external installers.
- **In-game overlay & performance telemetry:** Long-press the Home/Guide button during gameplay to pull up a blurred overlay over the paused game, switch or close running apps, or control system power. Includes an in-game-only Diagnostic HUD (FPS, 1% / 0.1% lows, frametime, CPU/GPU temps, clocks, VRAM), per-game FPS & GPU benchmark history, DLSS/FSR/XeSS/API detection, and automatic hardware-upgrade comparisons.
- **Screenshots, Instant Replay DVR & Media Gallery:** Capture screenshots in native, 1080p, or 1440p (PNG, JPG with quality slider, or BMP) and record smooth 30–60s hardware-encoded Instant Replays with Zero-Copy GPU capture (NVENC / AMF / QSV / x264 / x265, H.264 / HEVC / AV1, configurable framerate, bitrate, and RAM or SSD ring cache). Clips play directly in PrimeStation's built-in controller video player.
- **Local Trophies & Multi-User Profiles:** Tracks local/storefront achievements (Bronze, Silver, Gold, Platinum) with shimmering in-game trophy notifications, a dedicated Trophy List modal, a Dashboard Trophy widget, and a Media-tab shortcut. Supports multiple living-room user profiles with 16 custom console avatars, personal accent colors, and per-profile controller LED & speaker settings.
- **Save Vault (Samba / FTP / Google Drive):** Single-slot two-way sync for PrimeStation settings, profiles, trophies, in-game saves, and captured media—with conflict detection (upload local vs. restore from Vault), live top-bar transfer speeds (`Kbit/s`–`Gbit/s`), automatic offline fallback to a custom local folder, and background reconnection sync that uploads pending captures (and cleans up local copies when enabled) as soon as the Vault comes back online.
- **LAN Web Companion Portal:** Built-in password-protected local web companion (`admin` / `primestation` by default, configurable port & credentials) accessible from any PC, laptop, tablet, or phone on your network.
- **Living-room PC controls & built-in tools:** Hardware monitor (NVIDIA, AMD Radeon, Intel, Ryzen sensors), process manager, storage overview, Wi-Fi and native Bluetooth pairing, display resolution & refresh rate switching, quick overlay audio output switcher, DualSense physical Mic Mute LED sync, OLED burn-in screensaver, native Discord Rich Presence, embedded PrimeBrowser with virtual keyboard & saved logins, native trailer/video player, and PrimeTorrent with ISO mounting.
- **Bilingual & auto-updating:** English and Hungarian. Silent background updates directly from GitHub Releases with no token required.

## LAN Web Companion Portal

Turn any phone, tablet, laptop, or second monitor on your local network into a live companion screen for PrimeStation—no extra app install required:

- **Smooth real-time telemetry line charts:** Live 60fps scrolling charts during gameplay and in menus for CPU & GPU temperatures (°C), CPU & GPU frequencies (MHz), CPU / GPU / RAM / VRAM load (%), and real-time FPS / 1% Low / frametime (ms), with single-chart focus mode and interactive hover values.
- **Now Playing & Game Library:** See what is currently running (with cover art, playtime, and live FPS) or browse, search, and sort your full game library with FPS benchmark history, HowLongToBeat times, trophies, and remote **Launch on PC / Stop** controls.
- **Remote PC controls:** Adjust Windows volume, mute audio, toggle microphone mute (synced with DualSense LED), switch audio output devices, trigger remote Screenshots or Instant Replays, and send confirmed Sleep, Restart, or Shutdown commands.
- **Remote PrimeTorrent:** Paste magnet links or drag-and-drop `.torrent` files remotely, view live in-game pause / ISO mount status, pause/resume, or remove torrents (with local file deletion checked by default).
- **Local + Save Vault Media Gallery:** Stream, zoom, download, or delete captured screenshots and DVR clips stored locally or in your Save Vault using a custom video player and photo lightbox.
- **Full console notifications & activity log:** Every remote sign-in, failed login attempt, torrent action, game launch/stop, media deletion, audio change, and power command triggers an instant notification inside PrimeStation (including over running games) with the client's LAN IP and appears in the live Remote Activity Log.

## Installation (Windows x64)

1. Download the latest `PrimeStation_1.1.0_x64-setup.exe` from [GitHub Releases](https://github.com/ad1k4h/PrimeStation/releases/latest) or [primestation.ad1k4h.com](https://primestation.ad1k4h.com).
2. Run the installer and launch PrimeStation.
3. Future updates are detected and installed automatically inside the app.

## Building from source

Requires **Node.js 22+** and **Rust (stable)**.

```bash
npm install
npm run tauri:dev
```

For windowed development:

```bash
PRIMESTATION_WINDOWED=1 npm run tauri:dev
```

Production installer build (Windows x64):

```bash
npm run tauri:build
```

## Community & support

- Join the Discord server for feedback, bug reports, and discussion: [https://discord.gg/g3F4bQ6pRJ](https://discord.gg/g3F4bQ6pRJ)
- Optional support for development: [paypal.me/ad1k4h](https://www.paypal.me/ad1k4h)

## Development note & license

PrimeStation is created by Adam "ad1k4h" Kecskes. AI coding tools were also used during the development of this project.

Released under the [MIT License](LICENSE). You are free to use, modify, and redistribute PrimeStation as long as you keep the original copyright and attribution notice (`Adam "ad1k4h" Kecskes`). Third-party open-source components and their licenses are listed in `LICENSE`.
