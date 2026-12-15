# Changelog

All notable changes to **TikTok LIVE Studio Lite** are documented in this file.

## [1.6.0] - 2026-12-13

### Added
- **Extension Hub**: use the cloud button or Tools menu to install Viewer Wishes, Camera Support and Mobile Casting. Restart Studio Lite to activate new extensions.
- Drag the dividers between Scenes, Sources, Audio Mixer, Scene Transitions and Controls, or drag the top edge of the dock row. Sizes are saved. Use **Docks > Reset Docks** to restore the layout.
- **Viewer Wishes**: select Gifts, assign actions and count viewer contributions. Gift images are cached on demand, and empty scores stay hidden.
- **Source controls**: lock position and aspect ratio independently, and select camera resolution and frame rate.

### Changed
- Windows Setup shows progress as a percentage and reuses a compatible installed engine. New standalone downloads skip camera effects and mobile casting. Existing camera installations stay active.
- **Game Capture and Window Capture** now add video only by default. Enable separate audio when creating a source if you need an independent mixer channel. Existing mixer channels are preserved.
- Canvas orientation, Preview, Grid and Eco Mode are under **View**. Grid visibility persists across launches. Live Feed is under **Docks**.

### Fixed
- Improved multi-display selection, source visibility, camera capture setup and vertical mixer layout.
- **Alert Box**: Test Follow, Gift and Share now show a preview in Properties and target only the selected alert.
- **LIVE**: check capture readiness before opening the room, confirm outgoing video and preserve the current source if a capture fallback or scene switch fails.
- Prevented device scans and scene sync from initializing MediaSDK at the same time.

## [1.5.2] - 2026-12-12

### Added
- Added **Import Scenes** (`Import` button in the Scenes dock) supporting **OBS Studio** (`%APPDATA%\obs-studio\basic\scenes\*.json`), **Streamlabs Desktop** (`%APPDATA%\slobs-client\SceneCollections\*.json` with `manifest.json` collection names + Dual Output/Folders + exported `.overlay` ZIP packages with bundled assets), and **TikTok LIVE Studio Lite** profile backups (`obs_studio_profile.json`), with Add/Replace import modes and full conversion of Display/Game/Window/Camera/Browser/Image/Media/Color/Text/Slideshow/Nested Scene/Group sources, transforms/crops/bounds/alignment, and visual filters.

### Fixed
- Fixed full-screen / `Fill` Game & Window Capture edge cropping on maximized 16:9 windows (such as windowed maximized `1920x1009` Minecraft on a `1920x1080` canvas): explicitly zeroed `proto3_optional` `prepareClip` in `composeLayerTransformWithClientCrop` so MediaSDK does not double-crop the top edge, updated `ObsLayer::fill_to_canvas` and `should_fill_new_game_layer` with an 8.5% uncropped aspect tolerance (`FILL_UNCROPPED_ASPECT_TOLERANCE = 0.085`), cleared stale symmetric `Fill` crops on `Stretch` / `Fit`, and added startup profile auto-healing (`heal_stale_maximized_fill_crop`).
- Fixed Live Feed viewer profile photos falling back to letter monograms instead of displaying real TikTok profile pictures: added a lazy reusable sandboxed offscreen Chromium `<canvas>` 64×64 PNG decoder (`decodeAvatarViaChromium`) for WebP (including animated/VP8X), AVIF, GIF, and BMP avatars, expanded `collectOrderedImageUrls` to 6 scored candidates (`http://` -> `https://` + `urlListList`), attached `session.defaultSession` + sanitized User-Agent to CDN fetches, upgraded the Rust avatar loader to 3 concurrent workers (`ttl-avatar-worker-0..2`), and used monotonic texture IDs (`avatar_tex_seq`).
- Fixed remaining `v1.5.0` JS modularization missing-reference bugs across `bridge/app/`: exported `clampFinite` from `protocol/stream_audio.js` (fixing `Scene sync failed: clampFinite is not defined` in `buildAudioSettingParam`), injected `app` and `session` into `runtime/live_im.js`, and injected `http` into `runtime/net_auth.js`.
- Eliminated a 2.5-second startup stall when adding or editing Browser Sources (Saweria, SociaBuzz, custom overlays) caused by `mediasdk.syncObsScene` blocking sequentially on `ensureHeadlessSharedTextureSurface` timeout (`2500 ms`) with no retry cooldown. Reduced timeout to `500 ms`, added a 60-second failure cooldown (`shouldSkipStSurfaceRetry`), ran shared-texture negotiation in parallel with visual layer creation, and skipped redundant `ls_monitor.EnumMonitors` calls when existing monitors are unchanged.
- Triggered immediate scene sync (`trigger_scene_sync`) when adding a Browser Source or committing a URL edit instead of waiting for the 250 ms `scene_dirty` debounce.
- Added `browser.status` (`loading` / `ready` / `error` / `closed`) bridge events and a compact `Loading...` indicator on Browser Source rows in the Sources dock until the page finishes loading and settling.
- Cleared the Create Browser URL input (and removed template placeholder text) whenever opening the dialog so previously entered overlay URLs never persist or leak on stream.
- Locked both `studio-app` (including the Live Feed pop-out window) and `studio-installer` to the dark studio theme and dark Windows title bar even when Windows is set to Light Mode.
- Fixed GitHub Actions CI (`cargo-deny` on `ubuntu-latest` scoped to `x86_64-pc-windows-msvc`, updated yanked `owned_ttf_parser` / `ab_glyph`) and `release.yml` optional signing secret check.

## [1.5.1] - 2026-12-12

### Fixed
- Fixed a critical `v1.5.0` regression in `bridge/app/runtime/browser_source.js` where `shuttingDown` was referenced without being injected via `ctx` from `bridge/app/bridge.js`, causing an uncaught `ReferenceError` on Browser Source `did-finish-load` / `paint`. Hoisted `shuttingDown` and injected `isShuttingDown: () => shuttingDown`.
- Fixed missing `net` module injection in `createLiveImRuntime` (`bridge/app/runtime/live_im.js`) for non-TLS `ws://` WebSocket fallback.
- Increased Chromium Browser Source `--disk-cache-size` (32 MB) and `--media-cache-size` (16 MB) so overlay CDN scripts, fonts, and alert GIFs stay cached across cold starts.

### Tests
- Added an isolated Browser Source runtime lifecycle test covering `dom-ready`, `did-frame-finish-load`, `did-finish-load`, initial white-flash skipping, `paint`, URL redaction, and `shuttingDown` gating without real Electron.
- Added a static wiring test verifying `bridge.js` supplies every `ctx` key required by `runtime/*.js` and `rpc/*.js` with no undeclared bridge-scoped references.

## [1.5.0] - 2026-12-12

### Security
- Hardened Browser Source windows with `sandbox: true`, deny-all `setPermissionRequestHandler` / `setPermissionCheckHandler` on `persist:browser-sources`, and `will-navigate` / `will-redirect` `http`/`https`-only navigation guards.
- Added `redactUrl()` and `redactInlineUrls()` to strip query strings, fragments, and credentials from all Browser Source debug logs (`browser_*_debug.log`), with 1024-char line caps on `console-message` entries and size truncation.
- Enforced fail-closed Windows Authenticode verification (`WinVerifyTrust` embedded + Windows Catalog + publisher allowlist) on **all** staged `.exe`/`.dll` binaries in both core engine updates and Mobile Casting before execution or commit, in addition to in-archive MD5 verification.
- Unified `.userdata` resolution via `studio_core::session_import::resolve_userdata_dir()`, strengthened `auth.logout` to stop `liveIm` and wipe `defaultSession` storage/caches without touching `persist:browser-sources`, and documented the `%LOCALAPPDATA%` migration design in `docs/USERDATA_MIGRATION_PROPOSAL.md`.
- Enabled `clippy::undocumented_unsafe_blocks`, extracted shared Win32 RAII helpers (`win32_util.rs` and GDI guards), and documented invariants on every `unsafe` block across the workspace.
- Closed an authority `?`/`#` parsing edge case in `is_allowed_tiktok_release_url`.

### Reliability & Testing
- Classified every empty `catch {}` / `.catch(() => {})` in `bridge/app/bridge.js` into documented best-effort cleanups or redacted debug logging (`TTL_BRIDGE_DEBUG=1`).
- Removed unused `#[allow(unused_imports)]` attributes in `app/mod.rs` and unused `LiveFeedCardPalette::ornament` dead code in `app/docks`.
- Added Rust unit tests for pure logic in `settings`, `state`, `studio_mode`, `login`, and failure-path tests in `engine_updater`.
- Split `bridge/test/bridge_protocol.test.js` into domain suites: `auth`, `stream`, `scene`, `feed`, `boost`, and `browser`.

### Architecture & Tooling
- Refactored large Rust and JS files into cohesive domain submodules (`app/settings/*`, `app/docks/*`, `app/state/*`, `win_preview/*`, `engine_updater/*`, `bridge/app/protocol/*`, `bridge/app/runtime/*`) while keeping public APIs, staging scripts, and provenance comments intact.
- Unified workspace and bridge versions to `1.5.0` via `[workspace.package]` with `rust-version = "1.88"`, added `rust-toolchain.toml`, `.editorconfig`, `dependabot.yml`, `SECURITY.md`, `CONTRIBUTING.md`, `deny.toml`, parallel CI jobs (including `reference-js/rust/*` fmt/clippy/test, security audits, and `--self-check` smoke test), and automated `.github/workflows/release.yml`.
- Updated `scripts/build_setup.ps1` to run `npm ci --omit=dev` and pack only runtime-required files; removed the unused `scripts/extract_mediasdk_proto.py` script.

## [1.4.0] - 2026-12-11

### Added
- Browser Source offscreen overlay rendering (SociaBuzz, Saweria, custom URLs) with visibility override, Mediashare OOPIF support, monotonic auto-fit borders, and white-flash suppression.
- On-screen Alert Box source (Follow/Gift/Share) with OG and custom alert sounds, custom background images, and Live Feed transparent pop-out window.
- Optional Mobile Casting add-on with atomic staging commit, offline MD5 + Authenticode USB driver verification, and single-run UAC setup.
- Named pipe IPC CSPRNG authentication, runtime version guard (`1.41.2`), and `docs/PROVENANCE.md` license/notice accuracy updates.

## [1.3.0] - 2026-12-11

### Added
- Single-file Windows installer (`TikTok-LIVE-Studio-Lite-Setup.exe`) with Start Menu/Desktop shortcuts, standalone core engine CDN bootstrap, and uninstall option.
