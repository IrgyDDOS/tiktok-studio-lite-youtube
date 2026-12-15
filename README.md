# TikTok LIVE Studio Lite

![TikTok LIVE Studio Lite](./assets/banner.jpg)

> [!CAUTION]
> Unofficial project provided "as is". Use entirely at your own risk; `hayzeedsukacuking` and contributors are not liable for account restrictions, stream issues, or data loss.

Lightweight Rust desktop client with an OBS layout powered by TikTok's official streaming engine.

## Features

- **One-Click Installer & Updates**: Single `.exe` setup with Start Menu, Desktop shortcut, and in-app engine updates.
- **Direct TikTok Login**: Sign in via QR Code, Official Browser, or Session Import (no Stream Key).
- **OBS Workspace & HD Icons**: Multi-layer canvas, 5-dock layout, Studio Mode, filters, custom hotkeys, and 4x4 SSAA HD icons.
- **Scene Transitions**: 60 FPS preview and native MediaSDK GPU transitions (`Cut`, `Fade`, `Slide`, `Swipe`, `Fade to Color`).
- **View**: choose landscape or portrait, toggle Preview, Grid or Eco Mode. Grid visibility is saved across launches. Show or hide **Live Feed** under **Docks**.
- **Live Feed & Alert Box**: Real-time chat, gifts, follows, shares, likes, joins, host replies, profile avatars, pop-out window, on-screen Alert Box source, and OG/custom alert sounds.
- **Browser Source**: Offscreen transparent web overlay source for SociaBuzz, Saweria, StreamElements, and custom URLs.
- **Auto-Sync & Dynamic Resize**: Low-latency ABR, automatic delay resync, and live game resize sync.
- **Smooth Preview & Gaming**: 30-60 FPS preview, low-latency NVENC, EcoQoS bypass, auto-default Windows audio, local recording, Game tags, and Boost Cards.

## OG vs Lite

![TikTok LIVE Studio vs Studio Lite Benchmark](./assets/benchmark-comparison.png)

*Measured: official TikTok LIVE Studio 1.41.2 vs Studio Lite 1.0.0 (see image footnote for hardware)*

## Supported TikTok LIVE Studio Runtime

This release targets **TikTok LIVE Studio `1.41.2`** (Windows x64). On startup and before engine updates, Studio Lite checks the staged runtime version against `SUPPORTED_RUNTIME_VERSIONS` (`1.41.2`) and blocks going LIVE on mismatched protocol versions rather than risking MediaSDK/webcast errors.

## Source controls

- **Game Capture / Window Capture**: separate audio is off for each new source. Leave it off if Desktop Audio already captures the app. For independent volume, enable **Capture Game Audio** or **Capture Window Audio** and mute Desktop Audio if it captures the same sound. Existing mixer channels are preserved.
- **Camera / Video Capture Device**: select a camera and a supported 720p or 1080p mode at 30 or 60 FPS. Start with 720p30 if the camera is busy or the driver rejects a mode.
- **Position and aspect ratio**: right-click a source or open Properties. Lock position (`L`) pins the top-left corner. Lock aspect ratio keeps width and height proportional. The locks are independent.
- **Viewer Wishes**: install the Gift catalog in **Tools > Extension Hub** and restart Studio Lite. Open **Tools > Viewer Wishes > + Add**. Gift images are cached as needed; uncheck **Download Gift images** for text only. **All** combines the [downloaded catalog](https://github.com/WaGi-Coding/tiktok-gift-ids), [additional Gifts](https://www.eulerstream.com/docs/tiktok-gifts-list) and TikTok's current response. **TikTok** filters to Gifts reported for your session; **Refresh** updates prices and availability. Search by name or ID and select 2–6 different Gifts. Set an action for each, then choose **Start now** while LIVE. This local overlay counts matching Gifts including combo increments. **Stop & reset** ends the round.

## Mobile Casting (Optional)

iOS and Android screen casting (wireless AirPlay/Android Wireless and wired USB) is an optional add-on in **Tools > Extension Hub**. Restart Studio Lite after installation to enable casting. Downloading it adds an additional ~6.5 MB pack from TikTok's official CDN (verified with both in-archive MD5 and Windows Authenticode before commit). For wired USB casting, the **Install USB Driver (1x)** button re-verifies the bundled driver installer's recorded MD5 and Authenticode signature before installing the USB driver once with Windows administrator permission (UAC), so subsequent launches do not prompt for admin.

## Installation

1. Download **`TikTok-LIVE-Studio-Lite-Setup.exe`** (and verify against **`SHA256SUMS.txt`**) from **Releases**.
2. Run the installer, choose the install folder and shortcuts, and click **Install Now**.
3. Open **TikTok LIVE Studio Lite** from Start Menu or Desktop, sign in, and go LIVE.

*(Requirements: Windows 10/11 64-bit.)*

## Troubleshooting

- **Browser Source overlay (SociaBuzz / Saweria / Mediashare) does not trigger or stays blank**:
  - Verify the URL uses `https://` (non-HTTP schemes are blocked by design).
  - Click **Refresh Cache** in the Browser Source properties panel and trigger a test alert.
  - Inspect `.userdata/browser_frames/browser_<layer_id>_debug.log` (URL query tokens are automatically redacted).
- **"Streaming engine failed to connect" on startup**:
  - Close any running official TikTok LIVE Studio instance or leftover `MediaSDK_Server.exe` process, then relaunch Studio Lite.
- **Engine download rejected by Authenticode / integrity check**:
  - Studio Lite verifies every downloaded `.exe` and `.dll` with MD5 and Windows Authenticode (`WinVerifyTrust`) before running or committing files. Ensure Windows Root Certificates are up to date and retry the download on a clean network connection.
- **USB Mobile Casting driver fails integrity check**:
  - Reinstall the optional Mobile Casting add-on in **Tools > Extension Hub** and restart Studio Lite so fresh MD5 and Authenticode signer records are available in `.mobile_cast_installed`.

## Build from Source

Requires Rust `1.88+` (`cargo`, Edition 2024) and Node.js `20+`:

```powershell
Set-Location tiktok-studio-lite
.\scripts\build_setup.ps1
```

For contributor workflow and test commands, see **[CONTRIBUTING.md](./CONTRIBUTING.md)** and **[SECURITY.md](./SECURITY.md)**.

## License

**[GPL-3.0-only](./LICENSE)** with preservation of legal notices and author attribution under GPL-3.0 Section 7(b) in **[NOTICE](./NOTICE)**. Copies and derivative works must keep `LICENSE` and `NOTICE` intact (and preserve the credit to `hayzeedsukacuking` and repository URL in any About/Legal screen they display), and comply with GPL-3.0 Sections 4–6. *(A link back to this repository in your project's README is appreciated as a courtesy, though not a license condition.)*

For an inventory of modules that reimplement TikTok LIVE Studio 1.41.2 protocols and behaviors for local interoperability, see **[docs/PROVENANCE.md](./docs/PROVENANCE.md)**.
