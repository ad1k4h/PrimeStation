<p align="center">
  <img src="docs/screenshots/banner.jpg" alt="PrimeStation — 4K Living-Room Console Shell for Windows PC" width="100%" />
</p>

<h1 align="center">PrimeStation</h1>

<p align="center">
  <strong>Native fullscreen 4K living-room console shell for Windows 10 &amp; 11 (x64)</strong><br />
  Turn any gaming PC connected to a TV or monitor into a controller-first console — no keyboard or mouse needed.
</p>

<p align="center">
  <a href="https://primestation.ad1k4h.com">Website</a> •
  <a href="https://github.com/ad1k4h/PrimeStation/releases/latest">Download Latest (.exe)</a> •
  <a href="https://discord.gg/g3F4bQ6pRJ">Discord</a> •
  <a href="https://www.paypal.com/paypalme/ad1k4h">PayPal</a> •
  <a href="https://revolut.me/ad1k4h">Revolut</a>
</p>

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/dashboard.webp" alt="PrimeStation 4K Dashboard Hub" />
      <br /><sub><strong>4K Dashboard Hub</strong> — Live CPU/GPU/Storage sensors, DualSense battery, PrimeTorrent &amp; Quick Launch</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/library.webp" alt="PrimeStation Unified Game Library" />
      <br /><sub><strong>Unified Game Library</strong> — Steam, Epic, GOG, Xbox, EA, Ubisoft &amp; standalone titles with HiDPI tiles</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/overlay.webp" alt="Blurred In-Game Overlay & Discreet FPS HUD" />
      <br /><sub><strong>Blurred In-Game Overlay &amp; ETW FPS HUD</strong> — Auto-pauses gameplay with live FPS, 1% / 0.1% lows &amp; quick controls</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/settings.webp" alt="Controller & ViGEmBus Settings" />
      <br /><sub><strong>Native Controller &amp; System Settings</strong> — DualSense/DS4/Xbox HID, per-game ViGEmBus translation &amp; 4K Hz switcher</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/web-companion.jpg" alt="LAN Web Companion 60fps Telemetry Studio" />
      <br /><sub><strong>LAN Web Companion Dashboard</strong> — Exact CPU/VGA/RAM specs, 4 radial gauges &amp; 60fps live telemetry charts</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/web-stream.jpg" alt="Zero-Delay WebRTC UDP Live Stream in Browser" />
      <br /><sub><strong>Zero-Delay WebRTC UDP Live Stream</strong> — Play in any browser with &lt;1ms KBM/Gamepad input, audio &amp; capture hotkeys</sub>
    </td>
  </tr>
</table>

## What it does

- **Unified game library & smooth launcher handoff:** Automatically detects installed games from Steam, Epic Games, GOG, Xbox/Game Pass, Ubisoft Connect, EA, and standalone `.exe` titles (with a smart bottom-up scanner and interactive launcher picker when multiple `.exe` files exist). Includes Lanczos3 HiDPI covers, interactive tile crop editor, HowLongToBeat completion times, exclusion lists, in-app uninstallation, and seamless focus handling for external storefronts and their login/update/settings subprocesses.
- **Full native controller support:** Native Rust HID support for DualSense, DualSense Edge, DualShock 4, and XInput Xbox controllers (Wireless Adapter, Bluetooth, USB) with dynamic button prompts, battery & charging alerts, built-in controller speaker volume control, remote controller source indicators (`Apple TV` / `Web`), optional per-game ViGEmBus translation, and a hotkey-activated desktop mouse mode for external installers.
- **In-game overlay & performance telemetry:** Long-press the Home/Guide button during gameplay to pull up a blurred overlay over the paused game, switch or close running apps, or control system power. Includes an in-game-only Diagnostic HUD (ETW FPS, 1% / 0.1% lows, frametime, CPU/GPU temps, clocks, VRAM), per-game FPS & GPU benchmark history, DLSS/FSR/XeSS/API detection, automatic hardware-upgrade comparisons, and **5-minute local telemetry persistence** so real-time charts stay populated across app restarts.
- **Screenshots, Instant Replay DVR (with Audio) & Media Gallery:** Capture screenshots in native, 1080p, or 1440p (PNG, JPG with quality slider, or BMP) and record smooth 30–60s hardware-encoded Instant Replays with native Windows WASAPI Loopback system audio, Zero-Copy GPU capture, and granular per-encoder controls (NVENC `p1`–`p7` + `ULL`/`LL`/`HQ`, AMF, QSV, x264/x265 presets/tunes/threads, CBR/VBR/CQP, 1s/2s GOP, and RAM or SSD ring cache). Clips play directly in PrimeStation's built-in controller video player, and the Media Gallery shows **Screenshots & Clips**, **Game Saves**, and **System / Safety Backups** cleanly in separate tabs.
- **Local Trophies & Multi-User Profiles:** Tracks local/storefront achievements (Bronze, Silver, Gold, Platinum) with shimmering in-game trophy notifications, optional auto-replay clip on trophy unlock, a dedicated Trophy List modal, a Dashboard Trophy widget, and a Media-tab shortcut. Supports multiple living-room user profiles with 16 custom console avatars, personal accent colors, and per-profile controller LED & speaker settings.
- **Unified Local Vault & Remote Save Vault (Samba / FTP / Google Drive):** Choose or create a dedicated **Local Vault Folder** on any drive during first-run setup or anytime in Settings (with in-browser folder creation via `R1` and automatic non-destructive migration). Game saves (opt-in raw file-level per-profile backup & profile-switch sync with automatic `_safety` snapshots), PrimeStation config backups, screenshots, and Instant Replay clips all live cleanly in this unified Local Vault, which automatically serves as a full local substitute whenever the remote Save Vault is offline—and syncs back when connectivity returns, with itemized diffs (`PrimeStation Config` vs. specific `Game Save`) and live connection health in both the Top Bar and Web Companion.
- **LAN Web Companion Portal, WebRTC Streaming & Apple TV 4K (Moonlight):** Built-in bilingual (EN/HU) password-protected local web companion (`admin` / `primestation` by default, configurable port & credentials) accessible from any PC, laptop, tablet, or phone—with live telemetry, remote PC controls, multi-select media & saves/backups management, PrimeTorrent, native WebRTC UDP live screen streaming, and a built-in **Apple TV 4K Moonlight Host** for `<10ms` 4K HDR10 TV streaming with Bluetooth controller passthrough.
- **Living-room PC controls & built-in tools:** Hardware monitor (NVIDIA, AMD Radeon, Intel, Ryzen sensors), process manager, storage overview, Wi-Fi and native Bluetooth pairing, display resolution & refresh rate switching, quick overlay audio output switcher, DualSense physical Mic Mute LED sync, OLED burn-in screensaver, native Discord Rich Presence, embedded PrimeBrowser with virtual keyboard & saved logins, native trailer/video player, and PrimeTorrent with ISO mounting.
- **Bilingual, guided & auto-updating:** English and Hungarian, interactive First-Run Setup Wizard with EULA, and silent background updates directly from GitHub Releases with no token required.

## LAN Web Companion Portal & Remote Streaming

Turn any phone, tablet, laptop, or second monitor on your local network into a live companion screen—or play your PC remotely over LAN with near-zero latency and no extra app install:

- **Zero-Delay WebRTC UDP Live Streaming & Remote Play:** Native pure-Rust WebRTC UDP RTP H.264 stream (with MSE fallback for H.265) backed by Zero-Copy DXGI `ddagrab` GPU capture and an independent ~25ms WASAPI system audio stream. Control your PC and games in real time over an unordered `<1ms` UDP `RTCDataChannel` using Keyboard, Mouse (with optional cursor visibility & FPS Pointer Lock), or connected Xbox / DualSense controllers—with in-stream **Screenshot (`F9` / `Alt+S`)** and **Instant Replay (`F10` / `Alt+R`)** buttons, automatic resolution transcoding, selectable GPU vs. CPU scaler, full per-encoder tuning, live WebRTC diagnostics, low-FPS performance warnings, self-healing reconnect, bilingual EN/HU switcher, and zero idle load when nobody is watching.
- **Hardware Specs, Radial Gauges & 5-Minute Persistent Real-Time Charts:** Always-visible exact CPU, VGA/VRAM/Driver, RAM, and Display hardware specs, 4 dedicated single-ring gauges (CPU, GPU, RAM, VRAM), per-core CPU load/clock matrix, and buttery 60fps real-time line charts for temperatures (°C/W), load (%), frequencies (MHz), and live FPS / 1% / 0.1% Low / frametime (ms) — automatically seeded with up to 5 minutes of persisted local telemetry even right after an app restart.
- **Live Save Vault Status & Reconnect:** See whether your Save Vault is active, syncing, reconnecting (with retry count & countdown), or offline directly in the dashboard, with a one-click reconnect trigger.
- **Now Playing & Game Library:** See what is currently running (with cover art, playtime, and live FPS) or browse, search, and sort your full game library with FPS benchmark history, HowLongToBeat times, trophies, and remote **Launch on PC / Stop** controls.
- **Remote PC controls:** Adjust Windows volume, mute audio, toggle microphone mute (synced with DualSense LED), switch audio output devices, trigger remote Screenshots or Instant Replays, and send confirmed Sleep, Restart, or Shutdown commands.
- **Remote PrimeTorrent:** Paste magnet links or drag-and-drop `.torrent` files remotely, view live in-game pause / ISO mount status, pause/resume, or remove torrents (with local file deletion checked by default).
- **Local + Save Vault Media Gallery, Multi-Select Delete & Saves/Backups:** Stream, zoom, download, or batch-delete multiple selected screenshots and DVR clips locally and from Save Vault at once, plus inspect **Game Saves** and **System / Safety Backups** in separate dedicated views (with remote one-click config backup).
- **Full console notifications & activity log:** Every remote sign-in, failed login attempt, live stream start, torrent action, game launch/stop, media deletion, audio change, and power command triggers an instant notification inside PrimeStation (including over running games) with the client's LAN IP and appears in the live Remote Activity Log.

## Apple TV 4K Streaming (Moonlight)

Stream PrimeStation's full 4K console interface and all your PC games to an **Apple TV 4K** in another room with `<10 ms` latency using the free official **Moonlight** app:

- **Built-in Managed Host:** PrimeStation manages an isolated Sunshine streaming host automatically—one click downloads the portable engine, configures Windows Firewall ports, and exposes a single clean **`PrimeStation`** desktop entry so Moonlight launches straight into your console interface without a duplicate game list.
- **4-Digit PIN Pairing Everywhere:** Toggle the Apple TV host and enter the 4-digit Moonlight PIN directly from PrimeStation Settings, the In-Game Overlay, or the Web Companion's dedicated **Apple TV** tab.
- **Full Bluetooth Controller Passthrough:** Pair a DualSense, DualShock 4, or Xbox controller directly to your Apple TV over Bluetooth and control PrimeStation's menus and every PC game natively (automatically shown with an Apple TV remote indicator badge on the Dashboard & Top Bar).
- **4K 60/120fps HDR10 & Full Sunshine Tuning:** Configure Sunshine directly from both PrimeStation Settings and the Web Companion—capture backend (DXGI / WGC), encoder (NVENC P1–P7, Two-Pass, Spatial AQ, HAGS RT; AMD AMF quality/RC; Intel QSV; CPU threads), HEVC/AV1 HDR10, max bitrate, QP, FEC, LAN encryption, audio routing, automatic TV resolution/Hz/HDR matching, Back/Select-to-Home Guide emulation, UPnP, port, and Sunshine Web UI access. Also works with Moonlight on iOS, iPadOS, macOS, and Android.

## PrimeStation vs. Steam Big Picture vs. Playnite

| Capability | PrimeStation | Steam Big Picture | Playnite |
|---|---|---|---|
| Native Rust backend & ~0% CPU/GPU in-game hibernation | Built-in | Heavy Chromium client | Partial (.NET WPF) |
| Native DualSense, DualShock 4 & Xbox Wireless Adapter (battery, speaker, LEDs) | Built-in | Steam Input only | Plugins needed |
| Live ETW FPS, 1% / 0.1% Lows, DLSS/FSR/XeSS & Hardware Upgrade % Gain | Built-in | Basic FPS only | None |
| Blurred Live-Game Overlay + Auto-Pause (works across all games) | Built-in | Steam only | None |
| Built-in Apple TV 4K Streaming via Moonlight (Managed Sunshine + full config) | Built-in | Steam Link only | None |
| Zero-Delay Browser WebRTC UDP Streaming & Remote Play (`<1ms` KBM/Gamepad) | Built-in | None | None |
| Bilingual LAN Web Companion Dashboard (60fps telemetry, remote launch & power) | Built-in | None | None |
| 4K Screenshots + Zero-Copy GPU Instant Replay DVR with WASAPI Audio | Built-in | Steam only | None |
| Unified Local Vault + Samba / FTP / Google Drive Sync & Offline Fallback | Built-in | Steam Cloud only | Plugins needed |
| Multi-User Profiles, Local Trophies & HowLongToBeat | Built-in | Limited / Steam only | Plugins needed |
| Native 4K 60–240Hz Switcher, Bluetooth Pairing, Audio Switcher & OLED Care | Built-in | Limited | None |
| Built-in Controller Browser, PrimeTorrent + ISO Mount & Crash/DLL Catcher | Built-in | Basic browser only | None |
| 100% Free, Open Source (MIT), Zero Account Required | Built-in | Account required | Yes (MIT) |

## Installation (Windows x64)

1. Download the latest `PrimeStation_1.2.4_x64-setup.exe` from [GitHub Releases](https://github.com/ad1k4h/PrimeStation/releases/latest) or [primestation.ad1k4h.com](https://primestation.ad1k4h.com).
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
- Optional support for development: [PayPal](https://www.paypal.com/paypalme/ad1k4h) • [Revolut](https://revolut.me/ad1k4h)

## Development note & license

PrimeStation is created by Adam "ad1k4h" Kecskes. AI coding tools were also used during the development of this project.

Released under the [MIT License](LICENSE). You are free to use, modify, and redistribute PrimeStation as long as you keep the original copyright and attribution notice (`Adam "ad1k4h" Kecskes`). Third-party open-source components and their licenses are listed in `LICENSE`.
