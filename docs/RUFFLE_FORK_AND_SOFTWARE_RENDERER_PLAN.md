# Ruffle Fork Independence & Cross-Platform Performance Plan

This plan outlines how to decouple Grimlite Ri from Mugetsu (`muktiarafi/ruffle-aqw`) by syncing our own `ruffle` fork directly with upstream `ruffle-rs/ruffle`, improving CPU, RAM, and frame-pacing performance across **all supported platforms** (**Windows**, **macOS**, **Linux**, **Android**, and **Headless**), while closing the software-adapter gap on GPU-less VMs (`Microsoft Basic Render Driver` / WARP, Mesa `llvmpipe`, Android SwiftShader) relative to Artix's BattleOnEngine 9.3.0.

## Background & Current Baseline

- **Submodule**: `ruffle/` points to `https://github.com/Froztt13/ruffle-aqw.git` (branch `aqw`), currently forked from `muktiarafi/ruffle-aqw`.
- **Current upstream base**: `nightly-2026-11-10` (`f22d29d9c`) plus **86 AQW-specific commits** (`core`, `render/wgpu`, `frontend-utils`, and `patches/`).
- **Workspace patch coupling**: Root [Cargo.toml](../Cargo.toml) shares dependency versions with `ruffle/Cargo.toml` and overrides 6 crates via `[patch.crates-io]` (`wgpu-core`, `wgpu-hal`, `gc-arena`, `lyon_path`, `lyon_algorithms`, `egui-wgpu`) pointing into `ruffle/patches/`.
- **Why not switch to vanilla `ruffle-rs/ruffle`?**
  - Artix's BattleOnEngine 9.3.0 is a proprietary fork (with a custom `vello_cpu` software backend and dirty-rect uploader), not vanilla upstream Ruffle.
  - Dropping the 86 AQW commits would regress critical AQW requirements across `app/`, `android/`, `frontend/`, and `headless/`: socket capture hooks + TCP keepalive, `set_forgiving_removal`, `free_unused_libraries_now`, `lean-scripts`/`lean-frames`/`lean-render`, Flash-style AA, deferred shapes, shape eviction, `layer_cache`, `aqw_trim_memory`, `render_thread`, and Android GLES/Vulkan stability fixes.
- **Observed Windows VM baseline** (4 vCPU, 8 GB RAM, `Microsoft Basic Render Driver` / WARP):
  - Grimlite Ri (before `dev-windows` optimizations): **~73.5% CPU**, **~1,911 MB RAM**.
  - BattleOnEngine 9.3.0 (same VM): **~14.4% CPU**, **~385 MB RAM**.
  - Already landed on `dev-windows`: `PresentThread` backpressure/coalescing (`000b9d575`) and automatic app-level `DeviceType::Cpu` low-overhead mode (`d65151502`).

## Cross-Platform Impact Matrix

Syncing `Froztt13/ruffle-aqw` directly with upstream `ruffle-rs/ruffle` and landing the engine/app improvements benefits every target in the workspace:

| Platform / Crate | Benefits from Upstream Ruffle Sync (Phase 1) | Benefits from Engine & Cross-Platform Work (Phases 2–5) |
|---|---|---|
| **Windows (`app/`)** | AVM2/GC speedups, `wgpu` DX12/Vulkan fixes, Flash compatibility | Native `DeviceType::Cpu` WARP caps (Phase 2), optional `vello_cpu` backend (Phase 4) |
| **macOS (`app/`)** | AVM2/GC speedups, `wgpu` Metal shader/encoder & memory fixes | Unix Rayon worker QoS tuning, evaluate `render_thread` + bounded `PresentThread` on Metal (Phase 5) |
| **Linux (`app/`)** | AVM2/GC speedups, `wgpu` Vulkan/GLES fixes, Wayland/X11 fixes | Native `DeviceType::Cpu` caps for Mesa `llvmpipe` VMs (Phase 2), Unix worker priority & `render_thread` on Vulkan (Phase 5) |
| **Android (`android/`)** | AVM2/GC CPU reductions (less thermal throttling), `wgpu-hal` Vulkan/GLES fixes | Native `DeviceType::Cpu` caps for SwiftShader emulators, `BufferArena`/library trim parity for low-RAM devices (Phase 2 & 5) |
| **Headless (`headless/`)** | Pure AVM2, SWF parsing, and `gc-arena` CPU/RAM reductions | Periodic unused SWF library sweep & `mi_collect` for long multi-account sessions (Phase 5) |

## Architecture Principles

1. **Single Source of Truth (SSOT)**: Keep engine/renderer memory & adapter policies inside `ruffle/` and desktop runtime defaults in one canonical module in `app/` without duplicating thresholds.
2. **Clean Boundaries**: `bot/` remains engine-agnostic; `ruffle/` owns rendering and Flash runtime mechanics; `app/` owns windowing, UI, and user preferences.
3. **Incremental Verification**: Complete, test, and commit each phase independently before moving to the next.

---

## Phase 1 — Decouple from Mugetsu & Sync Directly with `ruffle-rs/ruffle`

**Goal**: Make `Froztt13/ruffle-aqw` a self-maintained fork that merges directly from `ruffle-rs/ruffle` upstream without depending on `muktiarafi/ruffle-aqw`.

### Steps
1. **Reconfigure remotes in `ruffle/`**:
   - Keep `origin` as `https://github.com/Froztt13/ruffle-aqw.git`.
   - Rename `upstream` (`muktiarafi/ruffle-aqw.git`) to `mugetsu` (read-only historical reference) or remove it.
   - Add `ruffle-upstream` pointing to `https://github.com/ruffle-rs/ruffle.git`.
2. **Create an integration branch & merge upstream**:
   - In `ruffle/`, branch `sync/upstream-YYYY-MM-DD` off `aqw`.
   - Fetch `ruffle-upstream` and inspect the diff between `nightly-2026-11-10` and the target upstream nightly tag/commit.
   - Merge the target upstream tag into `sync/upstream-YYYY-MM-DD` (avoid rebasing published history to keep `aqw` history linear/auditable).
3. **Audit & reconcile `[patch.crates-io]` and workspace dependencies**:
   - Check whether upstream bumped `wgpu`, `egui`, `tokio`, `gc-arena`, or `lyon_*`.
   - Re-verify all 6 crates in `ruffle/patches/` (`wgpu-core`, `wgpu-hal`, `gc-arena`, `lyon_path`, `lyon_algorithms`, `egui-wgpu`) against the updated versions in `ruffle/Cargo.lock`.
   - Sync `[workspace.dependencies]` in root [Cargo.toml](../Cargo.toml) to match `ruffle/Cargo.toml` (avoiding duplicate crate builds and trait-version mismatches).
   - Update any changed `ruffle_core` / `ruffle_render_wgpu` signatures in `app/`, `frontend/`, `headless/`, and `android/`.
4. **Document the sync workflow**:
   - Record the exact upstream sync & patch-check steps in `docs/` so future monthly/biweekly syncs are repeatable.

### Verification
- `cargo test -p grimlite-ri --no-default-features --features software_video,external_video,lzma,jpegxr,fontconfig-dlopen`
- `cargo test -p grimlite_bot`
- `cargo test -p grimlite-headless`
- `cargo check -p grimlite_egui`
- Smoke-test AQW login, room hopping, combat, and packet capture.

---

## Phase 2 — Native `DeviceType::Cpu` Memory & Allocation Fixes Inside `ruffle/render/wgpu`

**Goal**: Eliminate the root-cause software-adapter blind spots inside `ruffle/render/wgpu` itself so `DeviceType::Cpu` is treated as a first-class low-RAM, shared-memory target everywhere (Windows, Linux llvmpipe, Android emulators).

### Problems to Fix in `ruffle/render/wgpu`
1. **`TexturePool` treats `DeviceType::Cpu` like a discrete GPU**:
   - `ruffle/render/wgpu/src/buffer_pool.rs` sets `INTEGRATED` using `device_type == wgpu::DeviceType::IntegratedGpu`, leaving `DeviceType::Cpu` on the 512 MB discrete-GPU idle budget unless `set_memory_pressure(true)` is forced externally.
2. **`LayerCache` & `BufferArena` retention on WARP**:
   - On WARP, every GPU texture, staging buffer, and vertex/index arena is backed directly by process RAM. Keeping large idle pools or deferred `BufferArena` releases inflates Task Manager Memory.
3. **MSAA / resolve & heavy passes on software adapters**:
   - Ensure software adapters never allocate 4×/8× MSAA targets by default even if Flash AA is disabled or a SWF requests higher quality.

### Changes
- Introduce a single helper `is_shared_memory_adapter(device_type: wgpu::DeviceType) -> bool` (true for `IntegratedGpu | Cpu`) and `is_software_adapter(device_type)` in `ruffle/render/wgpu`.
- Update `buffer_pool.rs` (`TexturePool::idle_budget`) to use `32 MB` for `DeviceType::Cpu`, `64 MB` for `IntegratedGpu`, and `512 MB` for `DiscreteGpu` (still overridable via `RUFFLE_POOL_IDLE_MB`).
- Update `layer_cache.rs` to apply `BUDGET_PRESSURE_MB` (32 MB) natively on `DeviceType::Cpu`.
- Cap `supported_sample_count` to `1` on `DeviceType::Cpu` unless `RUFFLE_TEST_SAMPLES` explicitly overrides it.
- Flush/trim `BufferArena` idle chunks more aggressively on `DeviceType::Cpu` during `aqw_trim_memory()` and periodic frame maintenance.
- Simplify `app/src/mugetsu.rs` comments/wiring where app-level workarounds are now guaranteed natively by `ruffle_render_wgpu`.

### Verification
- Add unit tests in `ruffle/render/wgpu` covering `DeviceType::Cpu`, `IntegratedGpu`, and `DiscreteGpu` pool budgets and sample-count clamping.
- Build Windows release binary and measure on the target VM (4 vCPU, 8 GB RAM, WARP):
  - Record idle & crowded-room **CPU %**, **Task Manager Private Working Set (MB)**, and **drawn FPS**.
  - Compare directly against the pre-fix baseline (`73.5% CPU / 1,911 MB RAM`) and BattleOnEngine 9.3.0 (`14.4% CPU / 385 MB RAM`).

---

## Phase 3 — Clean Up Legacy Mugetsu Coupling in `app/`

**Goal**: Remove dead Mugetsu-only code and warnings in `app/` while preserving backward compatibility with existing user settings files.

### Changes
- Audit `app/src/mugetsu.rs` and `app/src/main.rs` for unused updater/release constants and functions (`RELEASES_API`, `spawn_update_check`, `skipped_update`, `latest_release`, `UpdateReminders`, `AQW_LOADER_URL`, etc.) that currently trigger compiler `dead_code` warnings.
- Consolidate Grimlite Ri's active runtime policies (adapter tuning, memory limit, performance scaling, frame pacing, title notes) behind clean, well-scoped module boundaries while continuing to read legacy `mugetsu-*.txt` config filenames so existing users keep their preferences.
- Update stale comments in root [Cargo.toml](../Cargo.toml) and `app/` that still reference `muktiarafi/ruffle-aqw` as upstream.

### Verification
- `cargo clippy -p grimlite-ri --no-deps --no-default-features --features software_video,external_video,lzma,jpegxr,fontconfig-dlopen` shows zero dead-code warnings in `app/src/mugetsu.rs` and `app/src/main.rs`.
- All workspace unit tests pass.

---

## Phase 4 — Dedicated 2D CPU Software Renderer (`vello_cpu`) for `DeviceType::Cpu` (Go / No-Go After Phase 2 Benchmark)

**Decision Gate**: Run this phase **only if** Phase 2 benchmarks on the Windows VM still show unacceptable CPU (> ~35%) or RAM (> ~700 MB) under Microsoft WARP, because WARP emulates a full 3D DX12 pipeline on the CPU.

### Target Architecture (BattleOnEngine Parity)
```mermaid
flowchart LR
    Player["ruffle_core::Player"] --> Select{"Adapter Type?"}
    Select -->|"DiscreteGpu / IntegratedGpu"| Wgpu["WgpuRenderBackend (Hardware GPU)"]
    Select -->|"DeviceType::Cpu (WARP)"| Soft["SoftwareRenderBackend (vello_cpu, N-1 threads)"]
    Soft -->|"Dirty-rect queue.write_texture"| MovieTex["MovieView wgpu::Texture"]
    Wgpu --> MovieTex
    MovieTex --> Present["MovieViewRenderer + egui PresentThread"]
```

### Scope
1. **New crate `ruffle/render/software`**:
   - Implements `ruffle_render::backend::RenderBackend` using `vello_cpu` on `min(max(cpus - 1, 1), 8)` worker threads (leaving 1 core free for AVM2/UI/bot threads).
   - Maintains a CPU RGBA8 framebuffer + tile/dirty-rect damage tracker so unchanged regions are skipped and only damaged rects are uploaded to the `MovieView` texture via `wgpu::Queue::write_texture`.
   - Strict RAM ceilings modeled on our VM budget: bounded shape strip cache (≤ 64 MB) and scratch buffers released under memory pressure.
2. **Feature coverage & safe fallback**:
   - Milestone 4a: Solid/gradient/bitmap fills, strokes, transforms, clipping/masks, standard alpha & blend modes, text/glyphs, `BitmapData` sync.
   - Milestone 4b: Filters (blur, drop shadow, glow, color matrix) and cached bitmap surfaces.
   - Escape hatch: `RUFFLE_SOFTWARE_RENDERER=cpu|wgpu` env override (default `cpu` on `DeviceType::Cpu`, `wgpu` on hardware GPUs) so users can always fall back immediately if a specific SWF renders incorrectly.

### Verification
- Visual diff test suite against `WgpuRenderBackend` on representative AQW scenes (login, Battleon, Yulgar, combat animations, UI/icons).
- Windows VM benchmark target: **< 25% CPU** and **< 550 MB RAM** on 4 vCPU WARP VM.

---

## Phase 5 — Cross-Platform Performance Parity (macOS, Linux, Android, Headless)

**Goal**: Bring the architectural performance improvements beyond Windows so macOS, Linux, Android, and Headless all benefit symmetrically without platform-specific regressions.

### 5A. macOS & Linux Desktop (`app/`)
1. **Background Worker Thread Priority (Unix Parity)**:
   - Mirror the Windows Rayon worker lowering (`app/src/windows.rs::lower_worker_thread_priority`) on Unix platforms:
     - **macOS**: Set `QOS_CLASS_UTILITY` (`pthread_set_qos_class_self_np`) in the Rayon `start_handler` so Apple Silicon E-cores handle background tessellation while P-cores stay dedicated to the main frame, AVM2, and audio threads.
     - **Linux**: Lower Rayon worker thread nice value (or `SCHED_BATCH` / `setpriority`) safely inside `start_handler` with graceful fallback if unprivileged.
2. **Evaluate `RENDER_THREAD` & Bounded `PresentThread` on Linux Vulkan & macOS Metal**:
   - Currently `app/src/mugetsu.rs` enables `RUFFLE_RENDER_THREAD` with frame interpolation only when `cfg!(windows)`.
   - Benchmark `RUFFLE_RENDER_THREAD=1` on Linux Vulkan and macOS Metal (with our `PresentBackpressure` coalescing from commit `000b9d575`); enable on verified backends where frame pacing improves without surface/Metal lock contention.
3. **Linux Software Adapter (`llvmpipe` / `lavapipe`) Validation**:
   - Confirm Mesa software adapters report `wgpu::DeviceType::Cpu` and receive the exact same Phase 2 memory ceilings and `Performance::Fast` defaults as Windows WARP.

### 5B. Android (`android/`)
1. **Verify Upstream Sync Compatibility**:
   - Re-verify `android/src/lib.rs` against merged upstream `ruffle_core` / `ruffle_render_wgpu` / `wgpu-hal` (especially GLES command-buffer sharing, EGL teardown guards, and Vulkan surface recreation on pause/resume).
2. **Low-RAM & Thermal Throttling Optimizations**:
   - Align Android's periodic memory trimming in `android/src/lib.rs` with Phase 2's native `BufferArena` flushing and verify SwiftShader emulators automatically receive `DeviceType::Cpu` caps.
   - Audit periodic `evict_unused_shapes` and `free_unused_libraries_now` intervals during map transitions to prevent Android LMK (Low Memory Killer) kills during long farming sessions on 3–4 GB RAM devices.

### 5C. Headless Multi-Account Runner (`headless/`)
1. **Long-Session RAM Stability**:
   - Combine `mimalloc` (added in `000b9d575`) with periodic `free_unused_libraries_now()` (on map-change idle windows) and `mi_collect(false)` / background `mi_collect(true)` in `headless/` so 5–10+ concurrent bot accounts maintain flat RSS over overnight runs.
2. **Idle Tick Efficiency**:
   - Audit `headless/` frame tick pacing when `NullRenderer` is active to confirm zero unnecessary display-list or tessellation work occurs between 2 FPS ticks.

### Verification (Phase 5)
- **macOS**: `cargo test -p grimlite-ri --no-default-features --features software_video,external_video,lzma,jpegxr,fontconfig-dlopen` + measure crowded Yulgar CPU %, frame pacing, and P-core/E-core utilization.
- **Linux**: Verify Vulkan hardware + `llvmpipe` software adapter logs & RSS.
- **Android**: `cargo check` / NDK build for `aarch64-linux-android` + smoke test pause/resume and room-hopping RSS.
- **Headless**: `cargo test -p grimlite-headless` + multi-account RSS stability test over repeated map joins.

---

## Suggested Execution Order (Tomorrow)

1. **First**: Test the already-committed `dev-windows` build (`000b9d575` + `d65151502`) on the Windows VM to measure the immediate CPU/RAM drop from our app-level fixes.
2. **Phase 1**: Re-point `ruffle/` upstream to `ruffle-rs/ruffle`, merge latest upstream nightly, sync `Cargo.toml` & `ruffle/patches/`, and verify all workspace tests (gains immediately apply to **Windows, macOS, Linux, Android, and Headless**).
3. **Phase 2**: Land native `DeviceType::Cpu` fixes in `ruffle/render/wgpu` (`buffer_pool.rs`, `layer_cache.rs`, sample-count cap, arena trimming), then re-benchmark on Windows WARP (and Linux `llvmpipe` if available).
4. **Phase 3**: Clean up dead Mugetsu code and warnings in `app/`.
5. **Phase 5**: Roll out cross-platform performance parity for **macOS** (Apple Silicon QoS + Metal `render_thread` evaluation), **Linux** (worker nice + Vulkan `render_thread` + `llvmpipe`), **Android** (NDK build check + low-RAM/LMK trimming), and **Headless** (overnight multi-account RSS stabilization).
6. **Decision Gate (Phase 4)**: Evaluate the Phase 2 VM numbers — if WARP is still too heavy for your target VM workload, begin Phase 4 (`vello_cpu` software backend).
