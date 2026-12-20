# Third-Party Licenses & Notices

**Grimlite Ri** is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** (see [`LICENSE`](LICENSE)).

Grimlite Ri incorporates and links third-party open-source software whose original copyrights, license texts, and modification notices are preserved below. In binary release packages, this file is distributed alongside `LICENSE`, `licenses/RUFFLE-LICENSE.md` (containing the full MIT and Apache License 2.0 texts and Ruffle's third-party crate attributions), and `licenses/OpenH264-license.txt`.

---

## Core Runtime & Rendering Components

### Ruffle (Modified Fork: `Froztt13/ruffle-aqw`)
- **Upstream**: https://github.com/ruffle-rs/ruffle
- **License**: Dual-licensed under **MIT** OR **Apache License, Version 2.0**
- **Copyright**: Copyright © 2018–2026 Ruffle LLC and Ruffle contributors
- **Full License Texts**: See `ruffle/LICENSE.md` (bundled as `licenses/RUFFLE-LICENSE.md` in release archives).
- **Notice of Modifications (Apache-2.0 §4(b))**: Grimlite Ri uses a modified fork (`Froztt13/ruffle-aqw`, branch `aqw`) synced from `ruffle-rs/ruffle` with AQW-specific socket capture/injection hooks, memory management improvements, lazy shape/font parsing, native `DeviceType::Cpu` resource caps, disk-backed Vulkan `PipelineCache`, and a multi-threaded `vello_cpu` 2D software renderer (`ruffle/render/software`).

### Mugetsu (`muktiarafi/ruffle-aqw`)
- **Upstream**: https://github.com/muktiarafi/ruffle-aqw
- **License**: Dual-licensed under **MIT** OR **Apache License, Version 2.0** (derived from Ruffle)
- **Copyright**: Copyright © muktiarafi and contributors
- **Attribution & Notice of Modifications**: Grimlite Ri incorporates and adapts AQW-specific Ruffle performance and compatibility patches from Mugetsu (`render_thread`, `shape_uploads`, `layer_cache`, `evict_unused_shapes`, PowerVR/GLES `wgpu-hal` workarounds, and TCP keepalive) as well as desktop runtime/UI helpers adapted in `app/src/mugetsu.rs`, `app/src/windows.rs`, `app/src/gui/context_menu.rs`, and `app/src/gui/prompt.rs`.

### Vello (`vello_cpu`, `vello_common`)
- **Upstream**: https://github.com/linebender/vello
- **License**: Dual-licensed under **Apache License, Version 2.0** OR **MIT**
- **Copyright**: Copyright © The Vello Authors / Linebender contributors
- **Notice of Modifications (Apache-2.0 §4(b))**: Grimlite Ri applies a local patch to `vello_cpu` under `ruffle/patches/vello_cpu` exposing `RenderContext::fill_cached_strips` for cross-frame sparse-strip caching.

### wgpu (`wgpu`, `wgpu-core`, `wgpu-hal`, `naga`)
- **Upstream**: https://github.com/gfx-rs/wgpu
- **License**: Dual-licensed under **MIT** OR **Apache License, Version 2.0**
- **Copyright**: Copyright © The gfx-rs Developers
- **Notice of Modifications (Apache-2.0 §4(b))**: Grimlite Ri applies local AQW compatibility and memory-management patches to `wgpu-core` and `wgpu-hal` under `ruffle/patches/`.

### egui (`egui`, `eframe`, `epaint`, `egui-wgpu`, `egui-winit`, `egui_extras`)
- **Upstream**: https://github.com/emilk/egui
- **License**: Dual-licensed under **MIT** OR **Apache License, Version 2.0**
- **Copyright**: Copyright © Emil Ernerfeldt and egui contributors
- **Notice of Modifications (Apache-2.0 §4(b))**: Grimlite Ri applies a local patch to `egui-wgpu` under `ruffle/patches/egui-wgpu`.

### lyon (`lyon_path`, `lyon_algorithms`, `lyon_geom`, `lyon_tessellation`)
- **Upstream**: https://github.com/nical/lyon
- **License**: Dual-licensed under **MIT** OR **Apache License, Version 2.0**
- **Copyright**: Copyright © 2013–2026 Nicolas Silva and contributors
- **Notice of Modifications (Apache-2.0 §4(b))**: Grimlite Ri applies local patches to `lyon_path` and `lyon_algorithms` under `ruffle/patches/`.

### gc-arena
- **Upstream**: https://github.com/kyren/gc-arena
- **License**: **MIT**
- **Copyright**: Copyright © kyren and contributors
- **Notice of Modifications**: Grimlite Ri applies a local patch to `gc-arena` under `ruffle/patches/gc-arena`.

---

## Bot Engine, Scripting, Audio & System Libraries

### mlua & Lua 5.4
- **Upstream**: https://github.com/mlua-rs/mlua / https://www.lua.org
- **License**: **MIT**
- **Copyright**: Copyright © Aleksandr Orlenko and contributors; Lua Copyright © 1994–2025 Lua.org, PUC-Rio

### mimalloc (`mimalloc` Rust crate / Microsoft mimalloc)
- **Upstream**: https://github.com/microsoft/mimalloc
- **License**: **MIT**
- **Copyright**: Copyright © 2018–2025 Microsoft Corporation, Daan Leijen

### Cisco OpenH264 (Optional External Video Decoder)
- **Upstream**: https://github.com/cisco/openh264
- **License**: **BSD-2-Clause**
- **Copyright**: Copyright © Cisco Systems, Inc.
- **Full License Text**: See `app/assets/OpenH264-license.txt` (bundled as `licenses/OpenH264-license.txt` in release archives).

### Android Platform, TLS & Audio Libraries
- **Android Game SDK (`GameActivity`) & `android-activity` / `ndk` / `jni`**: Licensed under **Apache-2.0** (GameActivity) and **MIT OR Apache-2.0** (`android-activity`, `ndk` AAudio bindings, `jni`).
- **`rustls` & `rustls-platform-verifier`**: Dual/tri-licensed under **Apache-2.0 OR ISC OR MIT** (Copyright © rustls contributors), backed by **`ring`** (ISC-style / BoringSSL / OpenSSL license).
- **`symphonia`** (via Ruffle MP3/AAC audio decoders): Licensed under **MPL-2.0** (Copyright © The Project Symphonia Developers).

### Additional Rust Ecosystem Crates
Grimlite Ri also uses standard open-source Rust crates including `tokio` (MIT), `reqwest` (MIT OR Apache-2.0), `serde` / `serde_json` (MIT OR Apache-2.0), `winit` (Apache-2.0), `cpal` (Apache-2.0), `rayon` (MIT OR Apache-2.0), `image` (MIT OR Apache-2.0), `flate2` (MIT OR Apache-2.0), `zip` (MIT), `sha2` (MIT OR Apache-2.0), `chrono` (MIT OR Apache-2.0), `arboard` (MIT OR Apache-2.0), `bytemuck` (Zlib OR Apache-2.0 OR MIT), `anyhow` / `thiserror` (MIT OR Apache-2.0), `url` (MIT OR Apache-2.0), `rfd` (MIT), `tracing` (MIT), `clap` (MIT OR Apache-2.0), and `parking_lot` (MIT OR Apache-2.0). Full MIT and Apache License 2.0 texts are included in `ruffle/LICENSE.md` (`licenses/RUFFLE-LICENSE.md`).

---

## Upstream AQW Tooling Credits

- **Grimlite-Li** (https://github.com/Froztt13/Grimlite-Li) & **grimlite-li-swf** (https://github.com/Froztt13/grimlite-li-swf) — Base bot design, `.gbot` compatibility lineage (Grimoire / Grimlite-Li), and ActionScript 3 host SWF architecture adapted in `host/as3/`.
- **Mugetsu (`muktiarafi/ruffle-aqw`)** (https://github.com/muktiarafi/ruffle-aqw) — AQW Ruffle performance/compatibility patches and desktop graphics/menu helpers (MIT / Apache-2.0).

---

## Trademarks Disclaimer

*AdventureQuest Worlds* (AQW) and its assets are trademarks and copyrights of **Artix Entertainment, LLC**. Grimlite Ri is an independent, unofficial open-source project and is not affiliated with, endorsed by, or supported by Artix Entertainment, LLC.
