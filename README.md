# Grimlite Ri

**Grimlite Ri** is a multiplatform Rust revamp of **Grimlite-Li** for AdventureQuest Worlds, built on top of **Ruffle (`muktiarafi/ruffle-aqw`)** and **egui**.

It preserves **Grimlite-Li's bot behavior and `.gbot` compatibility** while replacing the legacy Windows-only Flash runtime and WinForms UI with a modern cross-platform engine supporting **Desktop (macOS, Windows, Linux)**, **Headless**, and **Android**.

## Highlights

- **Grimlite-Li Bot Behavior Parity**: `.gbot` JSON compatibility (`$type` + `$values`) and command execution aligned with Grimlite-Li (`Combat`, `SkillSet` + Safe Skill, `Map`, `Item`, `Quest`, `Misc`, `Misc 2`, conditional `StatementKind` evaluators, Anti-Counter Attack, Anti-Mod staff alert, Ultra/boss special handlers, and Auto-Relogin).
- **Maid Remake**: Built-in support/follower engine with party coordination, cell jumping, copy-walk, and boss-specific packet handlers.
- **Cross-Platform Lua 5.4 Plugins**: Single-file `.lua` addons powered by `mlua` with dedicated worker threads, packet hooks, Flash calls, hot-reload, and declarative `egui` UIs (see [docs/PLUGINS.md](docs/PLUGINS.md)).
- **Powered by Ruffle (`ruffle-aqw`)**: Runs AQW natively without Adobe Flash Player, with in-process socket packet capture/injection (`CaptureNavigator`), disk SWF `HttpCache`, and multi-tab support.
- **Multiplatform `egui` UI**:
  - **Desktop**: Responsive top navigation bar, detached tool windows, Low Resource Mode, and a lightweight multi-account **Headless** dashboard (`NullRenderer`, 0% GPU).
  - **Android**: Touch-friendly collapsible left icon rail with flyout menus (`Accounts`, `Quick Controls`, `Tools` incl. `Logs` & `Packets`, `Plugins`, `Options`, `Maid`), frame-paced loop, opaque hardware `GpuBlit`, and mobile memory-pressure management.

## Workspace Architecture

- `ruffle/` — [`muktiarafi/ruffle-aqw`](https://github.com/muktiarafi/ruffle-aqw) submodule (Ruffle + Mugetsu 2.0.0 + Turu patches)
- `host/` — `grimlite_host`: ActionScript 3 host SWF (`grimlite.swf`), based on `grimlite-li-swf` and compiled with Ruffle's `asc.jar`
- `bot/` — `grimlite_bot`: Core bot engine (`.gbot` runner, Maid Remake, auto-attack, command executors, packet capture/tampering/spamming, boss/Maid handlers, grabber, Lua 5.4 plugin runtime, state) with zero Ruffle/UI dependencies
- `frontend/` — `grimlite_frontend`: Shared Ruffle `Player` ↔ `grimlite_bot` bridge (`RuffleFlashHost`, `GrimliteExternalInterface`, `CaptureNavigator`, `shared_http_cache`, and `wgpu` helpers)
- `egui_ui/` — `grimlite_egui`: Shared cross-platform `egui` interface, design system (`theme.rs`), modular Bot Manager (`bot_managers/`), Maid UI, Command Editor, Tools, and mobile left-rail UI (`mobile.rs`)
- `app/` — `grimlite-ri`: Desktop application (`winit` + `wgpu`) with multi-tab support
- `headless/` — `grimlite-headless`: Multi-account headless runner using Ruffle `NullRenderer` (0% GPU, 2 FPS in-game)
- `android/` — `grimlite_android`: Android runtime (`cdylib` via `android-activity` `GameActivity` + `wgpu` + `egui`) packaged with Gradle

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

# Headless multi-account client
cargo run -p grimlite-headless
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

### Windows (x64)

```powershell
# Desktop client
cargo build --release -p grimlite-ri --no-default-features --features software_video,external_video,lzma,jpegxr

# Headless multi-account client
cargo build --release -p grimlite-headless
```

Prebuilt artifacts can also be generated on demand via **GitHub Actions** ([`.github/workflows/build.yml`](.github/workflows/build.yml)).

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Workspace crate map, key files, and threading rules
- [docs/PLUGINS.md](docs/PLUGINS.md) — Cross-platform Lua 5.4 plugin development guide

## References & Credits

Grimlite Ri builds upon and draws reference from the following open-source projects:

- **[Grimlite-Li](https://github.com/Froztt13/Grimlite-Li)** — Base project.
- **[grimlite-li-swf](https://github.com/Froztt13/grimlite-li-swf)** — ActionScript 3 host SWF architecture (`grimoire.game.*`, `Externalizer`, `Caller`) adapted in `host/as3/`.
- **[ruffle-aqw](https://github.com/muktiarafi/ruffle-aqw)** (`aqw` branch, incorporating **Mugetsu** and **Turu** patches) — AQW-compatible Ruffle runtime and socket capture/injection hooks.
- **[Ruffle](https://github.com/ruffle-rs/ruffle)** — Open-source Flash Player emulator written in Rust (Copyright © Ruffle LLC and Ruffle contributors, dual-licensed under MIT / Apache-2.0).
- **[egui](https://github.com/emilk/egui)** & **[wgpu](https://github.com/gfx-rs/wgpu)** — Cross-platform immediate-mode GUI and GPU rendering stack (MIT / Apache-2.0).

## License & Copyright

- **Grimlite Ri** is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**, matching `ruffle-aqw` and Mugetsu.
- Copyright © 2026 Grimlite Ri contributors.
- Third-party components retain their respective copyrights and licenses (see `ruffle/LICENSE.md` for Ruffle's MIT / Apache-2.0 notices).

## Disclaimer

*AdventureQuest Worlds* (AQW) and its assets are trademarks and copyrights of **Artix Entertainment, LLC**. Grimlite Ri is an independent, unofficial open-source project and is not affiliated with, endorsed by, or supported by Artix Entertainment, LLC.
