# PrimeStation

PrimeStation is a native fullscreen console shell for Windows x64 PCs. It turns a gaming PC connected to a TV or monitor into a controller-first living-room console—no keyboard or mouse needed.

Website: [primestation.ad1k4h.com](https://primestation.ad1k4h.com)  
Discord: [discord.gg/g3F4bQ6pRJ](https://discord.gg/g3F4bQ6pRJ)

## What it does

- **Unified game library:** Automatically detects installed games from Steam, Epic Games, GOG, Xbox/Game Pass, Ubisoft Connect, EA, and standalone `.exe` titles. Supports manual game entry, custom artwork, exclusion lists, and in-app uninstallation.
- **Full controller support:** Native HID support for DualSense, DualSense Edge, DualShock 4, and XInput Xbox controllers (Wireless Adapter, Bluetooth, USB) with dynamic button prompts, battery & charging status, built-in controller speaker volume control, optional per-game controller translation via ViGEmBus, and a hotkey-activated desktop mouse mode for external installers.
- **In-game overlay & performance telemetry:** Long-press the controller Home/Guide button during gameplay to pull up a translucent overlay over the paused game, switch or close running apps, toggle the real-time diagnostic HUD (FPS, 1% / 0.1% lows, frametime, CPU/GPU temps, clocks, VRAM), or control system power. Per-game FPS history, DLSS/FSR/XeSS/API detection, and hardware upgrade comparisons are tracked automatically.
- **Dashboard & system controls:** Hardware monitor (NVIDIA, AMD Radeon, Intel, Ryzen sensors), process manager, storage overview, Wi-Fi and native Bluetooth pairing, display resolution & refresh rate switching, system audio, and configurable gaming news feeds.
- **Built-in media & tools:** Embedded Chromium web browser with on-screen virtual keyboard, saved logins, and custom favicon bookmarks, native video/trailer player, and an integrated BitTorrent client (`PrimeTorrent`) with ISO mounting.
- **Bilingual & auto-updating:** English (default) and Hungarian. Automatic background updates directly from GitHub Releases with no token required.

## Installation (Windows x64)

1. Download the latest `PrimeStation_1.0.0_x64-setup.exe` from [GitHub Releases](https://github.com/ad1k4h/PrimeStation/releases/latest) or [primestation.ad1k4h.com](https://primestation.ad1k4h.com).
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
- Optional support for development: [paypal.me/ad1k4h](https://www.paypal.com/paypalme/ad1k4h)

## License

Released under the [MIT License](LICENSE). You are free to use, modify, and redistribute PrimeStation as long as you keep the original copyright and attribution notice (`Adam "ad1k4h" Kecskes`). Third-party open-source components and their licenses are listed in `LICENSE`.
