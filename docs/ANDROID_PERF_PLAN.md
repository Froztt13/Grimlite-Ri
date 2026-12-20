# Android Performance Optimization Plan (`grimlite_android`)

## 1. Context & Problem Statement

Benchmarking Grimlite Ri on Android against the official **Artix Games Launcher / BattleOn Engine 9.3.0 Android APK** (which also embeds Ruffle via `libruffle_android.so`) shows a significant performance gap in crowded AQW rooms, combat with spell filters, and general frame-time smoothness.

Direct inspection of `libruffle_android.so` (BattleOn Engine 9.3.0) versus Grimlite Ri's current Android runtime ([`android/src/lib.rs`](../android/src/lib.rs), [`egui_ui/src/lib.rs`](../egui_ui/src/lib.rs), [`frontend/src/gpu.rs`](../frontend/src/gpu.rs)) reveals five concrete root causes:

1. **OpenGL ES Cross-Thread EGL Context Contention**:
   - `MobileGraphicsApi::Auto` in [`android/src/lib.rs`](../android/src/lib.rs) defaults to `[wgpu::Backends::GL, wgpu::Backends::VULKAN]` (OpenGL ES first).
   - Simultaneously, `DEFAULT_ON_SWITCHES` unconditionally sets `RUFFLE_RENDER_THREAD=1` and `RUFFLE_SHAPE_UPLOADS=1`.
   - Because an EGL context can only be current on one thread at a time, bouncing `wgpu_hal::gles` calls between `Grimlite Engine` (`DirectShapes`, `create_empty_texture`, `device.poll`) and `render_thread` (`submit_frame`, `Paint::run`) triggers repeated `eglMakeCurrent` switches and implicit GPU pipeline flushes/stalls on Adreno, Mali, and PowerVR drivers.
2. **Unconditional Per-Frame `egui` Layout, Tessellation & Buffer Upload**:
   - `draw_screen()` executes `egui_ctx.run_ui(...)`, `egui_ctx.tessellate(...)`, and `renderer.update_buffers(...)` on every single game frame (24–60 Hz) even when no touch events arrived, no flyouts/windows are open, and the left icon rail is completely static.
3. **Full-Resolution Offscreen Pass + Full-Screen Blit Every Frame**:
   - Default `MobileRenderPreset::Native` renders Flash into an offscreen `GpuTextureTarget` at full phone resolution (e.g., 2400×1080 = 2.6M pixels for a 960×550 AQW stage), writes it to DRAM, then `Paint::run` clears the swapchain, reads the entire offscreen texture back from DRAM for `GpuBlit`, and composites `egui` on top—doubling memory bandwidth on tile-based mobile GPUs (TBDR).
4. **No Android ADPF (`APerformanceHintManager`)**:
   - Because AQW runs at 24 FPS, Android's `schedutil` governor frequently schedules the `Grimlite Engine` thread onto low-clock LITTLE efficiency cores, causing severe frame spikes when entering crowded rooms or casting AoE skills. BattleOn Engine 9.3.0 explicitly uses `RUFFLE_ADPF` to keep rendering threads on performance cores.
5. **No Persistent Shader Pipeline Cache & No `vello_cpu` Fallback Path on Android**:
   - Without disk-backed `wgpu::PipelineCache` (Vulkan), shader/pipeline compilation causes frame hitches each session when new blends/filters appear.
   - Android does not yet expose `ruffle_render_software` (`vello_cpu 0.4.0` + `StripCache`) for devices with buggy/slow mobile GPU drivers or emulators.

---

## 2. Phased Implementation Plan

### Phase 1 — Eliminate EGL Contention & Per-Frame `egui` Overhead *(Implemented)*

#### 1.1 Backend-Aware Threading & Smart `MobileGraphicsApi::Auto`
- **Files**: [`android/src/lib.rs`](../android/src/lib.rs), [`egui_ui/src/lib.rs`](../egui_ui/src/lib.rs)
- **Changes**:
  - Stop forcing `RUFFLE_RENDER_THREAD` and `RUFFLE_SHAPE_UPLOADS` globally when the active backend is `wgpu::Backend::Gl`.
  - Check `desc.adapter.get_info().backend` after GPU initialization:
    - **If `wgpu::Backend::Gl` (OpenGL ES)**:
      - Construct `Player` directly with `WgpuRenderBackend` (skip `ThreadedBackend` wrapper) and run `paint.run()` inline on the `Grimlite Engine` thread so 100% of GLES calls stay on a single thread with zero `eglMakeCurrent` thrashing.
      - Ensure `RUFFLE_SHAPE_UPLOADS` direct-upload path is disabled on GLES so background/engine threads never contend on the GL lock.
    - **If `wgpu::Backend::Vulkan`**:
      - Keep `ThreadedBackend` + `RUFFLE_SHAPE_UPLOADS` active to overlap AVM2 ticking with Vulkan command encoding.
  - Upgrade `MobileGraphicsApi::Auto` backend selection:
    - Prefer **Vulkan** first on known-solid modern mobile GPUs (Adreno 6xx/7xx, Mali-G6x/G7x/Immortalis, Xclipse) with automatic fallback to GLES if surface/device creation fails.
    - Keep **GLES** first on known-problematic Vulkan drivers (PowerVR, legacy Adreno 5xx / Mali-T) and add a lightweight boot-crash sentinel file (`<data_dir>/vk_trial.flag`, removed after 30 healthy frames) so any driver crash on first Vulkan launch automatically falls back to GLES on the next start.

#### 1.2 Retained `egui` Primitive Cache (Skip Idle `run_ui` / `tessellate`)
- **Files**: [`android/src/lib.rs`](../android/src/lib.rs)
- **Changes**:
  - Introduce a `CachedEguiFrame` state struct holding:
    - `primitives: Arc<Vec<egui::ClippedPrimitive>>`
    - `screen: egui_wgpu::ScreenDescriptor`
    - `last_built: Instant`
    - `last_state_hash: u64` (hash of active tab id, tab count, `rail_collapsed`, logged-in/bot-running flags, `cfg.width`/`cfg.height`, open tool windows/flyout state)
  - Rebuild `egui` (`run_ui` + `tessellate` + `textures_delta` + `update_buffers`) **only** when:
    - `ui_dirty == true` or `!pending_egui_events.is_empty()`
    - `ui_due.is_some_and(|d| now >= d)` (active `egui` animation/repaint request)
    - `state_hash != last_state_hash` (e.g., tab status or bot indicator changed)
    - An interactive window/flyout is open AND `last_built.elapsed() >= 250ms` (4 Hz live updates for logs/bot status instead of 24–60 Hz)
    - Pure idle rail (no windows open): heartbeat every `1000ms` (1 Hz) to refresh badges/FPS.
  - On cache hit (most gameplay frames): skip `egui_ctx.run_ui(...)`, `egui_ctx.tessellate(...)`, and `renderer.update_texture(...)`, and pass the retained `Arc<Vec<ClippedPrimitive>>` straight to `Paint::run` (avoiding re-tessellation and per-frame heap allocations; also skip `renderer.update_buffers(...)` when the cached primitives & screen descriptor have not changed and `egui_wgpu::Renderer` already holds the uploaded GPU buffers).

---

### Phase 2 — Android ADPF Performance Hints & Mobile Resolution Tuning *(Implemented)*

#### 2.1 Dynamic Android ADPF (`APerformanceHintManager`, API 31+)
- **Files**: new [`android/src/adpf.rs`](../android/src/adpf.rs), [`android/src/lib.rs`](../android/src/lib.rs)
- **Changes**:
  - Implement a zero-dependency runtime loader using `libc::dlsym` on `libandroid.so` for:
    - `APerformanceHint_getManager`
    - `APerformanceHint_createSession`
    - `APerformanceHint_updateTargetWorkDuration`
    - `APerformanceHint_reportActualWorkDuration`
    - `APerformanceHint_closeSession`
  - Because symbols are resolved dynamically at runtime, `libgrimlite_android.so` keeps strict `minSdk = 26` compatibility and silently no-ops on Android 8–11 while enabling ADPF on Android 12+ (API 31+).
  - Create a session for the `Grimlite Engine` thread (`libc::gettid()`) with target duration matching the active Flash frame budget (e.g., `33_333_333 ns` for 24–30 FPS, or `16_666_666 ns` when frame interpolation is active).
  - Report actual `(tick + render)` work duration each rendered frame; pause/skip reporting while backgrounded (`EngineMsg::Paused(true)`) so Android can reclaim power while minimized.

#### 2.2 Smarter Mobile Resolution & Edge-Smoothing Defaults
- **Files**: [`egui_ui/src/lib.rs`](../egui_ui/src/lib.rs), [`android/src/lib.rs`](../android/src/lib.rs), [`egui_ui/src/mobile.rs`](../egui_ui/src/mobile.rs)
- **Changes**:
  - Change the default `MobileRenderPreset` on fresh Android installs (when `render_preset.txt` does not exist) from `Native` to `Balanced660p` (660p max height—still sharper than AQW's native 960×550 stage while cutting mobile GPU fillrate and TBDR bandwidth by 2.5–4× on 1080p–1440p screens). Existing users who saved `Native` keep their choice.
  - Add an optional **Vector Quality** toggle (`High` / `Medium` / `Low`) in Android Performance settings wired to `p.set_quality(...)` so players on mid/low-end phones can drop from `EdgeMode::Soft` to `EdgeMode::Outlines` (`Medium`) in 20-player ultra-boss rooms to reduce vertex tessellation cost.
  - Evaluate enabling `mimalloc` as `#[global_allocator]` on `aarch64-linux-android` (matching desktop [`app/Cargo.toml`](../app/Cargo.toml)) and benchmark AVM2 GC/frame-time vs Android's default `scudo` allocator before committing it.

---

### Phase 3 — Persistent Vulkan Pipeline Cache & Optional `vello_cpu` Backend *(Implemented)*

#### 3.1 Disk-Backed `wgpu::PipelineCache` (Vulkan)
- **Files**: [`ruffle/render/wgpu/src/pipelines.rs`](../ruffle/render/wgpu/src/pipelines.rs), [`ruffle/render/wgpu/src/descriptors.rs`](../ruffle/render/wgpu/src/descriptors.rs), [`android/src/lib.rs`](../android/src/lib.rs)
- **Changes**:
  - Request `wgpu::Features::PIPELINE_CACHE` when supported by the adapter.
  - Load cached pipeline bytes from `<data_dir>/cache/wgpu_pipeline_cache_<adapter_hash>.bin` at device creation and pass `cache: Some(&pipeline_cache)` to `create_render_pipeline` / `create_compute_pipeline`.
  - Flush updated cache bytes to disk asynchronously after initial room load and on `EngineMsg::Paused(true)` (bounded to a few MB) to eliminate repeat shader-compilation hitches across launches.

#### 3.2 `ruffle_render_software` (`vello_cpu` + `StripCache`) Option on Android
- **Files**: [`android/Cargo.toml`](../android/Cargo.toml), [`android/src/lib.rs`](../android/src/lib.rs), [`egui_ui/src/lib.rs`](../egui_ui/src/lib.rs), [`egui_ui/src/mobile.rs`](../egui_ui/src/mobile.rs)
- **Changes**:
  - Add `ruffle_render_software` as an Android dependency and add `MobileGraphicsApi::SoftwareCpu` (plus automatic selection if `adapter.get_info().device_type == DeviceType::Cpu`, e.g., Android emulators / SwiftShader).
  - Configure `SoftwareRenderBackend::new_with_config(target, dims, mobile_threads, 24 * 1024 * 1024)`:
    - Mobile-tuned **24 MB** strip cache cap (instead of desktop's 64 MB) to stay friendly to 4 GB RAM devices.
    - Cap raster worker threads to `(cpus / 2).clamp(2, 4)` to stay on big/mid cores without thermal throttling.
    - Hook `soft.trim_memory()` into `trim_tabs_memory()` and `MainActivity.onTrimMemory`.
  - Present via dirty row-band `queue.write_texture(...)` into the existing `GpuTextureTarget` texture, reusing `GpuBlit` with zero new shaders.

---

### Phase 4 — Zero-Blit Direct-to-Swapchain Fast Path & Partial Redraw *(Implemented)*

#### 4.1 Direct-to-Swapchain Gameplay Pass
- **Files**: [`android/src/lib.rs`](../android/src/lib.rs), [`frontend/src/gpu.rs`](../frontend/src/gpu.rs)
- **Changes**:
  - Added format-aware `GpuTextureTarget::new_with_format(...)`, `set_direct_view(...)`, and `clear_direct_view()` so `RenderTarget::get_next_texture()` can render Ruffle's stage directly onto a borrowed swapchain `TextureView` without allocating or copying an intermediate offscreen surface.
  - On Android, when `*rail_collapsed`, `MobileRenderPreset::Native`, `!use_software_cpu`, `!can_interpolate`, `!ui.has_open_window()`, and the swapchain format is non-sRGB, `engine_loop` acquires the swapchain frame once, arms `direct_view` for `p.render()`, and skips `GpuBlit` (rendering the collapsed rail handle directly over the stage via `wgpu::LoadOp::Load`).
  - Tracks `offscreen_stale` per tab so expanding the rail, opening a flyout/window, or repainting standalone UI cleanly refreshes the offscreen `GpuTextureTarget` before falling back to `GpuBlit`.

#### 4.2 Dirty-Rect Partial Redraw for `vello_cpu`
- **Files**: [`ruffle/render/software/src/dirty.rs`](../ruffle/render/software/src/dirty.rs), [`ruffle/render/software/src/scene.rs`](../ruffle/render/software/src/scene.rs), [`ruffle/render/software/src/lib.rs`](../ruffle/render/software/src/lib.rs), [`ruffle/render/software/src/shape.rs`](../ruffle/render/software/src/shape.rs), [`ruffle/render/software/src/bitmap.rs`](../ruffle/render/software/src/bitmap.rs)
- **Changes**:
  - Added cross-frame `DirtyTracker` fingerprinting top-level Ruffle `CommandList` draws (shape IDs, live `SoftwareTexture` ID + atomic mutation `generation`, transforms, `ColorTransform`, blend modes, and grouped `PushMask..PopMask` blocks) and precomputed conservative shape bounds on `SoftwareShape`.
  - **Clean-frame skip (`DirtyPlan::Clean`)**: Identical frames skip rasterization and texture upload completely (0 ms CPU render).
  - **Tile-aligned partial redraw (`DirtyPlan::Partial(DirtyRect)`)**: Culls unaffected draws in `SceneExecutor`, rasterizes only the changed 4px tile-aligned rectangle into a reusable scratch `Pixmap` via `vello_cpu`'s `RasterizerSettings::offset`, copies it into the persistent framebuffer, and scans/uploads only changed rows within `dirty.y0..dirty.y1` (enabled by default; disable with `RUFFLE_PARTIAL_REDRAW=0`).

---

## 3. Verification & Benchmarking Strategy

Measure before and after each phase on a real Android device using existing `GrimliteRi` 5-second `FramePerf` logcat summaries (`adb logcat -s GrimliteRi`) and Android memory stats (`adb shell dumpsys meminfo com.grimlite.ri`):

| Benchmark Scene | Target Metrics |
|---|---|
| **`/join battleon` (crowded, 10–20 players)** | Sustained ≥22–24 FPS, `ui_ms < 0.3 ms` when idle, `draw_ms < 4 ms`, zero multi-second stalls |
| **Combat with AoE skill filters (`/join icestormarena` or Ultra Boss)** | Minimal `skipped_behind` frames, no shader-compile freeze on repeat casts |
| **Idle `/join yulgar` (collapsed rail vs open rail)** | Low CPU usage, zero unnecessary `egui` tessellations, stable thermals & PSS RAM |
| **Lifecycle & Audio Regression Check** | Multi-tab switching, background/resume, headphone/Bluetooth hotplug, and `onTrimMemory` stay crash-free with continuous AAudio playback |

### Implementation Status
1. **Milestone A — Done**: Phase 1 (`1.1` GLES single-thread + Vulkan-first `Auto` with `vk_trial.flag` fallback + `1.2` retained `egui` cache) and Phase 2 (`2.1` dynamic ADPF + `2.2` `Balanced660p` default & live `Vector Quality` toggle).
2. **Milestone B — Done**: Phase 3 (`3.1` disk-backed Vulkan `wgpu::PipelineCache` + `3.2` Android `vello_cpu` / 24 MB `StripCache` backend option).
3. **Milestone C — Done**: Phase 4 (`4.1` zero-blit direct-to-swapchain fast path + `4.2` `vello_cpu` dirty-rect partial redraw & clean-frame skipping). Ready for on-device benchmarking.
