# Grimlite Ri

**Grimlite Ri** is a full **Rust** and **Ruffle (`ruffle-aqw`)** revamp of **Grimlite-Li** with **egui**, rebuilt from the ground up for cross-platform support — no Adobe Flash Player required.

It brings your existing **`.gbot` scripts** and Grimlite-Li bot features to **Windows**, **macOS**, **Linux**, and **Android**, plus an ultra-lightweight **Headless** mode for multi-account AFK farming.

> [!NOTE]
> **Beta Status**: Grimlite Ri is currently in **beta** and under active development. Expect frequent development updates, feature additions, and bug fixes—check **Releases** or use the built-in **Software Updater** in **About** to stay up to date.

---

## Screenshots

| Main Window & Resource Monitor | Bot Manager (`.gbot` Scripts & Options) |
|---|---|
| ![Grimlite Ri Overview & About](docs/screenshots/overview-about.jpg) | ![Grimlite Ri Bot Manager](docs/screenshots/bot-manager.jpg) |

---

## Quick Start (For AQW Players)

1. **Download**: Grab the latest build for your device from **Releases** (or run the [GitHub Actions build workflow](.github/workflows/build.yml)):
   - **Windows (x64)**: `grimlite-ri-*-windows-x64.zip` (or `grimlite-headless-*-windows-x64.zip` for low-CPU farming)
   - **macOS (Apple Silicon)**: `grimlite-ri-*-macos-arm64.zip` (or `grimlite-headless-*-macos-arm64.zip` for headless farming)
   - **Linux (x64)**: `grimlite-ri-*-linux-x64.tar.gz` (or `grimlite-headless-*-linux-x64.tar.gz` for headless farming — extract and optionally run `./install-desktop.sh` to add to your app menu)
   - **Android (`arm64-v8a`)**: `grimlite-ri-*-android-arm64-v8a.apk`
2. **Log In**: Launch Grimlite Ri and log in to your AQW account.
   - Use the **Accounts** menu to save accounts for one-click login, or click **`+`** in the top tab bar to run multiple accounts at once.
3. **Run a Bot**:
   - Open **Bot → Bots** to load any existing Grimoire / Grimlite-Li `.gbot` file, then click **Start Bot**.
   - Want quick combat without a script? Click **Auto Attack** in the top bar (or in **Quick Controls** on Android).
   - Playing in a support/party comp? Check **Maid** to configure **Maid Remake** (auto-follow, heals/buffs, and ultra boss mechanics).

### What Each Menu Does

| Menu | What It's For |
|---|---|
| **Accounts** | Save AQW login profiles and manage account tabs. |
| **Bot** | Load, edit, and run `.gbot` scripts (`Combat`, `Skills`, `Map`, `Item`, `Quest`, `Misc`, `Options`, `Bots`, `Info`). |
| **Tools** | **Fast Travel**, **Loader / Grabber** (load shops/quests/SWFs or grab IDs), **Smart Combat**, **Hotkeys**, **Cosmetics**, **Logs**, **Floating Keys** *(Android)*, and **Packets** (Logger, Spammer, Tamperer). |
| **Packets** *(Desktop)* | Quick access to Packet Logger, Spammer & Sender, and Tamperer / Interceptor (also inside **Tools** on Android). |
| **Plugins** | Load cross-platform `.lua` addons via **Plugin Manager** without restarting (see [docs/PLUGINS.md](docs/PLUGINS.md)). |
| **Options** | Toggle game helpers (Infinite Attack Range, Enemy Magnet, Lag Killer, Hide Players, Disable FX, Skip Cutscenes, Walk Speed, Anti-Counter Attack), **Low Resource Mode**, and **Android Graphics & Memory** controls (**Graphics API**: Auto / Vulkan / GLES / CPU 2D, **Render Scale**, **Vector Quality**, **Frame Interpolation**, FPS overlay, memory trimming). |
| **Maid** | Party/follower automation (Maid Remake) with presets and ultra boss support. |

---

## Highlights

- **Grimlite-Li & `.gbot` Compatibility**: Supports `$type` + `$values` `.gbot` files and command execution (`Combat`, `SkillSet` + Safe Skill, `Map`, `Item` including `UnBankItems` / `BankingItems`, `Quest` with accept-first Auto Quest coordination, `Misc`, `Misc 2` including nested `LoadBot` / `Return` call stacks, `Boosts` auto-activation, conditional statements, `Beep` sound alerts, Anti-Counter Attack, Anti-Mod staff alert, Ultra/boss special handlers, and Auto-Relogin).
- **Smart Combat**: Aura-aware class rotation profiles with custom rule editing and Skill 6 (potion/scroll) support.
- **No Adobe Flash Required**: Powered by `ruffle-aqw`, with built-in disk SWF caching (`HttpCache`), socket packet capture/injection (`CaptureNavigator`), and multi-tab support.
- **Maid Remake**: Built-in support/follower engine with party coordination (`.tp`, `.join`, `.acc`, `.turnin`, `.target`), cell jumping, copy-walk, and boss-specific packet handlers.
- **Cross-Platform Lua 5.4 Plugins**: Single-file `.lua` addons powered by `mlua` with dedicated worker threads, packet hooks, Flash calls, auto-attack API, hot-reload, and declarative `egui` UIs.
- **Built-In Software Updater**: Checks GitHub Releases once daily (or on demand in **About**), with in-place auto-update on Windows, macOS & Linux and direct browser APK download on Android.
- **Desktop, Android & Headless**:
  - **Desktop**: Responsive top navigation bar, detached tool windows, frame interpolation pacing, **Low Resource Mode** with live player telemetry & active quest progress, and an automatic multi-threaded **`vello_cpu` 2D CPU software renderer** (`ruffle_render_software`) with a cross-frame sparse-strip cache (`RUFFLE_STRIP_CACHE_MB`, default 64 MB) and dirty-rect partial redraw (`RUFFLE_PARTIAL_REDRAW`, default on) for GPU-less Windows/Linux systems (such as WARP / VMs).
  - **Android**: Touch-friendly collapsible left icon rail with flyout menus, floating keys, native IME text bar above the soft keyboard, SAF folder/file pickers, native **AAudio** sound output (API 26+, with automatic headset/Bluetooth disconnect recovery and background silent-mode pausing), smart Vulkan-first `Auto` backend (with single-thread GLES fallback and disk-backed Vulkan pipeline cache), zero-blit direct-to-swapchain fast path in Native + collapsed-rail gameplay, optional **`CPU 2D`** (`vello_cpu` + 24 MB strip cache + dirty-rect partial redraw) backend, retained `egui` primitive caching, Android ADPF (`APerformanceHintManager`, API 31+), display-synced frame interpolation (`60–120 Hz`), render scale presets (`540p` / `660p` default / `Native`) & live Vector Quality (`Low` / `Medium` / `High`), hardware `GpuBlit`, background foreground-service botting with automatic headless transition, and mobile memory management.
  - **Headless**: Multi-account dashboard using Ruffle `NullRenderer` (0% GPU, 2 FPS in-game) with room number tracking and per-tab inventory search.

---

## Workspace Architecture (For Developers)

- `ruffle/` — [`Froztt13/ruffle-aqw`](https://github.com/Froztt13/ruffle-aqw) submodule (branch `aqw`), synced directly from [`ruffle-rs/ruffle`](https://github.com/ruffle-rs/ruffle) with AQW patches, disk-backed Vulkan pipeline caching, and `ruffle/render/software` (`vello_cpu` 2D CPU renderer + cross-frame sparse-strip cache + dirty-rect partial redraw)
- `host/` — `grimlite_host`: ActionScript 3 host SWF (`grimlite.swf`), based on `grimlite-li-swf` and compiled with Ruffle's `asc.jar`
- `bot/` — `grimlite_bot`: Core bot engine (`.gbot` runner, Maid Remake, auto-attack, command executors, packet capture/tampering/spamming, boss/Maid handlers, grabber, Lua 5.4 plugin runtime, self-updater, state) with zero Ruffle/UI dependencies
- `frontend/` — `grimlite_frontend`: Shared Ruffle `Player` ↔ `grimlite_bot` bridge (`RuffleFlashHost`, `GrimliteExternalInterface`, `CaptureNavigator`, `shared_http_cache`, frame interpolation `Pacing`, and `wgpu` helpers)
- `egui_ui/` — `grimlite_egui`: Shared cross-platform `egui` interface, design system (`theme.rs`), modular Bot Manager (`bot_managers/`), Maid UI, Command Editor, Tools, and mobile left-rail UI (`mobile.rs`)
- `app/` — `grimlite-ri`: Desktop application (`winit` + `wgpu` / `vello_cpu` software renderer) with multi-tab support
- `headless/` — `grimlite-headless`: Multi-account headless runner using Ruffle `NullRenderer` (0% GPU, 2 FPS in-game)
- `android/` — `grimlite_android`: Android runtime (`cdylib` via `android-activity` `GameActivity` + `wgpu` / `vello_cpu` + `egui` + native AAudio + dynamic ADPF) packaged with Gradle

## Build & Run

Requires **Rust (`1.99.1`, via `rust-toolchain.toml`)** and **Java 17+** (for Gradle/Android or if rebuilding `bot/assets/grimlite.swf`).

```bash
# Clone with the ruffle-aqw submodule
git clone --recursive https://github.com/Froztt13/Grimlite-Ri.git
cd Grimlite-Ri

# Optional: rebuild embedded host SWF (bot/assets/grimlite.swf)
cargo run -p grimlite_host
```

### macOS (Apple Silicon)

```bash
# Fast debug .app bundle (build & launch)
./scripts/build-macos-app.sh --debug --run

# Release .app bundle (target/release/bundle/Grimlite Ri.app)
./scripts/build-macos-app.sh --release

# Headless multi-account `.app` bundle (target/release/bundle/Grimlite Ri Headless.app)
./scripts/build-macos-headless-app.sh --release
```

### Android (`arm64-v8a`)

Requires Android SDK/NDK (`ANDROID_HOME` / `ANDROID_NDK_HOME`) and [`cargo-ndk`](https://github.com/bbqsrc/cargo-ndk) with target `aarch64-linux-android` installed.

```bash
# Build native library + debug APK (android/app/build/outputs/apk/debug/app-debug.apk)
./scripts/build-android-apk.sh --debug

# Build release APK
./scripts/build-android-apk.sh --release

# Install debug APK onto a connected device/emulator via adb
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

### Linux (x64 / arm64)

Install system development libraries first (Debian/Ubuntu example — see [`.github/linux-dependencies.txt`](.github/linux-dependencies.txt)):

```bash
sudo apt-get update
sudo apt-get install -y $(cat .github/linux-dependencies.txt)
```

Then build and stage (or package `.tar.gz` archives):

```bash
# Build & stage both desktop and headless release binaries (or add --archive / --run)
./scripts/build-linux.sh --release --target all

# Build desktop only in debug mode and launch
./scripts/build-linux.sh --debug --target app --run

# Add extracted/staged Grimlite Ri to your desktop application menu (no root required)
./dist/linux-x64/release/grimlite-ri/install-desktop.sh

# Or build directly with cargo:
cargo build --release -p grimlite-ri --no-default-features --features software_video,external_video,lzma,jpegxr,fontconfig-dlopen
cargo build --release -p grimlite-headless
```

> [!TIP]
> On Linux Wayland/X11, `grimlite-ri` defaults to **Vulkan** (and falls back to **OpenGL** automatically; you can also switch in the right-click menu). For `grimlite-headless` on older OpenGL-only GPUs or VMs, launch with `GRIMLITE_RENDERER=glow ./grimlite-headless`.

### Windows (x64)

```powershell
# Build both desktop and headless release binaries (or add -Zip / -Run)
./scripts/build-windows-exe.ps1 -Profile release -Target all

# Or build directly with cargo:
cargo build --release -p grimlite-ri --no-default-features --features software_video,external_video,lzma,jpegxr
cargo build --release -p grimlite-headless
```

Prebuilt artifacts can also be generated on demand via **GitHub Actions** ([`.github/workflows/build.yml`](.github/workflows/build.yml)).

## Verifying Official Downloads

Only download Grimlite Ri from the official [GitHub Releases](https://github.com/Froztt13/Grimlite-Ri/releases) page. Every official release includes:

- **`SHA256SUMS.txt`** — SHA-256 checksums for all `.zip`, `.tar.gz`, and `.apk` release packages (also verified automatically by the built-in updater before installation):
  ```bash
  # macOS / Linux
  sha256sum -c SHA256SUMS.txt --ignore-missing
  ```
  ```powershell
  # Windows (PowerShell)
  Get-FileHash .\grimlite-ri-v0.7.0-windows-x64.zip -Algorithm SHA256
  ```
- **GitHub Build Provenance Attestations** — Cryptographic Sigstore attestations bound directly to `Froztt13/Grimlite-Ri`:
  ```bash
  gh attestation verify grimlite-ri-v0.7.0-windows-x64.zip --owner Froztt13
  ```
- **Android APK Signing Certificate (`ANDROID-SIGNING-SHA256.txt`)** — Official Android release APKs embed and self-verify the release signing certificate SHA-256 fingerprint on launch and warn if the APK was re-signed or tampered with.

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Workspace crate map, key files, and threading rules
- [docs/PLUGINS.md](docs/PLUGINS.md) — Cross-platform Lua 5.4 plugin development guide
- [docs/RUFFLE_SYNC.md](docs/RUFFLE_SYNC.md) — Runbook for syncing the `ruffle/` submodule directly from `ruffle-rs/ruffle`
- [docs/ANDROID_PERF_PLAN.md](docs/ANDROID_PERF_PLAN.md) — Android rendering & runtime performance roadmap (Phases 1–3 implemented; Phase 4 future work)

## References & Credits

Grimlite Ri builds upon and draws reference from the following open-source projects:

- **[Grimlite-Li](https://github.com/Froztt13/Grimlite-Li)** — Base project.
- **[grimlite-li-swf](https://github.com/Froztt13/grimlite-li-swf)** — ActionScript 3 host SWF architecture (`grimoire.game.*`, `Externalizer`, `Caller`) adapted in `host/as3/`.
- **[Ruffle](https://github.com/ruffle-rs/ruffle)** — Open-source Flash Player emulator written in Rust (Copyright © Ruffle LLC and Ruffle contributors, dual-licensed under MIT / Apache-2.0).
- **[Mugetsu (`muktiarafi/ruffle-aqw`)](https://github.com/muktiarafi/ruffle-aqw)** — AQW-specific Ruffle performance/compatibility patches and desktop runtime helpers (MIT / Apache-2.0).
- **[Vello (`vello_cpu`)](https://github.com/linebender/vello)** — SIMD-accelerated 2D CPU vector renderer (Apache-2.0 / MIT).
- **[egui](https://github.com/emilk/egui)** & **[wgpu](https://github.com/gfx-rs/wgpu)** — Cross-platform immediate-mode GUI and GPU rendering stack (MIT / Apache-2.0).
- **[mlua](https://github.com/mlua-rs/mlua) & [Lua 5.4](https://www.lua.org)** — Embedded Lua scripting runtime for cross-platform plugins (MIT).
- **[Android Game SDK (`GameActivity`)](https://developer.android.com/games/agdk)**, **[`ndk` / AAudio](https://github.com/rust-mobile/ndk)**, **[`rustls`](https://github.com/rustls/rustls)**, and **[`symphonia`](https://github.com/pdeljanov/Symphonia)** — Android native runtime, audio output, TLS, and media decoding (see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for full license attributions).

## Contact

- **Discord**: `@froztt13`

## License & Copyright

- **Grimlite Ri** is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [`LICENSE`](LICENSE).
- Copyright © 2026 Grimlite Ri contributors.
- Third-party components (including **Ruffle**, **Vello**, **wgpu**, **egui**, **lyon**, **mlua**, **mimalloc**, and optional **OpenH264**) retain their respective copyrights and licenses — see [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md) and [`ruffle/LICENSE.md`](ruffle/LICENSE.md). All release packages bundle `LICENSE`, `THIRD-PARTY-NOTICES.md`, and `licenses/RUFFLE-LICENSE.md` (with full MIT and Apache-2.0 texts).

## Disclaimer

*AdventureQuest Worlds* (AQW) and its assets are trademarks and copyrights of **Artix Entertainment, LLC**. Grimlite Ri is an independent, unofficial open-source project and is not affiliated with, endorsed by, or supported by Artix Entertainment, LLC.
