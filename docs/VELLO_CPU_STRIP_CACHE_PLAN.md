# `vello_cpu` Cross-Frame Strip Cache Plan (`ruffle_render_software`)

## 1. Background & Motivation

On GPU-less environments (Windows 11 VMs with `Microsoft Basic Render Driver` / WARP, Linux `llvmpipe`, Android SwiftShader), Grimlite Ri now renders frames via `ruffle/render/software` powered by multi-threaded `vello_cpu 0.4.0`.

While this cut CPU and RAM usage dramatically compared to WARP DX12, CPU utilization in crowded AQW rooms is still higher than Artix's official client (`BattleOnEngine 9.3.0`). Comparing runtime behavior reveals the primary missing optimization in our software renderer: **cross-frame sparse-strip caching** (`strip_cache`).

Currently, every `submit_frame()` in `ruffle/render/software/src/lib.rs`:
1. Resets `vello_cpu::RenderContext`.
2. Re-executes the entire `CommandList` (`SceneExecutor`).
3. Re-flattens every Bézier fill and stroke path into line segments, re-bins tiles, and regenerates analytic anti-aliasing `Strip` + alpha coverage arrays for **every shape on screen**, even though 80–95% of shapes in AQW (map backgrounds, UI chrome, static icons, idle characters/equipment) keep the exact same geometry and scale across consecutive frames (or only translate by `(dx, dy)`).

Caching generated sparse strips across frames eliminates redundant flattening, tile binning, and analytic AA strip generation—leaving only cheap coarse bucketing and SIMD fine compositing for cache hits.

---

## 2. `vello_cpu 0.4.0` Architectural Constraints

Direct inspection of `vello_cpu 0.4.0` and `vello_common 0.4.0` shows:
- **`vello_common 0.4.0` (public)**:
  - `vello_common::strip::{Strip, StripFillSegment}` — includes `Strip::shift((dx, dy))` for zero-cost integer translation of pre-rasterized strips.
  - `vello_common::strip_generator::{StripGenerator, StripStorage, GenerationMode}` — directly exposes `generate_filled_path()` and `generate_stroked_path()` producing `(Vec<Strip>, Vec<u8> /* alphas */)`.
- **`vello_cpu 0.4.0` (crate-private)**:
  - `SingleThreadedDispatcher`, `MultiThreadedDispatcher`, `RecordedFill`, `CommandBucketer`, and `strip_storage` are `pub(crate)`.
  - `RenderContext` does **not** currently expose a public method to replay pre-generated `(strips, alphas)` directly into the active scene.

### Implementation Options

| Option | Approach | Pros | Cons |
|---|---|---|---|
| **Option A (Recommended)** | Add a minimal local `[patch.crates-io]` for `vello_cpu 0.4.0` inside `ruffle/Cargo.toml` (same pattern already used for `wgpu-core`, `wgpu-hal`, `lyon_path`, `egui-wgpu`) exposing `RenderContext::fill_cached_strips(strips, alphas, shift, paint, blend_mode, mask)`. | Zero-copy/low-copy replay straight into `vello_cpu`'s SIMD fine rasterizer; supports both single-threaded and multi-threaded dispatchers; preserves exact analytic AA and `Strip::shift` reuse for translating characters/camera. | Requires maintaining a small, well-isolated patch against `vello_cpu 0.4.x` on version upgrades. |
| **Option B (No `vello_cpu` patch)** | Cache static display-object subtrees / shapes as CPU `Pixmap`s at the `CommandList` level and composite via `ImageSource::Pixmap` (`fill_rect_fast`). | Zero upstream crate patches. | Wastes memory on bounding-box pixels for large sparse shapes; does not accelerate dynamic fills/recolors (`ColorTransform`) or overlapping translucent strokes cleanly; duplicates `cacheAsBitmap`. |

**Recommendation**: **Option A**. The `vello_cpu` patch is tiny (~80–120 LOC across `render.rs`, `dispatch/mod.rs`, `dispatch/single_threaded.rs`, and `dispatch/multi_threaded.rs`) and unlocks full strip-level reuse even when a shape's fill color, tint (`ColorTransform`), or integer screen position changes.

---

## 3. Detailed Design (Option A)

### 3.1 Strip Cache Key & Translation Reuse

Every `SoftwareShape` gets a monotonic `shape_id: u64` assigned on `register_shape()`. Each `SoftwareDraw` (`Fill` or `Stroke`) inside a shape has a `draw_index: u32`.

To maximize hit rates for moving characters, pets, projectiles, and scrolling camera views without losing subpixel crispness, factor each draw's `Affine` transform `[a, b, c, d, tx, ty]` into:
- **Integer pixel shift**: `dx = tx.floor() as i32`, `dy = ty.floor() as i32`.
- **Subpixel translation phase**: `fx = tx - dx as f64`, `fy = ty - dy as f64` quantized to **1/8 px** (`(fx * 8.0).round() as u8`, `0..8`).
- **Linear 2×2 matrix** `(a, b, c, d)`: quantized to fixed precision (e.g., `1/1024` or canonical `f32::to_bits()` after zeroing `-0.0` and rounding near-integers) so identical scales/rotations hash cleanly.

```rust
#[derive(Hash, PartialEq, Eq, Clone, Copy)]
struct StripCacheKey {
    shape_id: u64,
    draw_index: u32,
    /// Quantized (a, b, c, d) linear transform components.
    a_q: i32,
    b_q: i32,
    c_q: i32,
    d_q: i32,
    /// Subpixel phase quantized to 1/8 pixel (`0..=7`).
    sub_x: u8,
    sub_y: u8,
    /// Distinguishes device-space clamped hairline strokes (`width_px` in 1/16 px).
    stroke_width_q: u16,
}
```

Each cached entry stores:
```rust
struct CachedStripEntry {
    /// Strips generated at local origin `(sub_x / 8.0, sub_y / 8.0)` with zero clip.
    strips: Arc<[Strip]>,
    /// Packed 4x4 analytic alpha coverage bytes referenced by `strips`.
    alphas: Arc<[u8]>,
    /// Local bounding box in strip coordinates for fast viewport/clip culling.
    bbox: RectU16,
    /// Approximate memory footprint in bytes (`strips` + `alphas` + overhead).
    bytes: usize,
    /// Frame counter of the most recent hit (for LRU eviction).
    last_used_frame: u64,
}
```

**Why this key works so well for AQW**:
- **Static UI, buttons, icons, map art**: 100% hit rate on frame 2+.
- **Walking players, monsters, floating damage text**: Pure translation changes only `(dx, dy)` and `sub_x`/`sub_y` (at most 8 phases); hits reuse strips via `Strip::shift((dx, dy))` with **zero path flattening**.
- **Color flashes / alpha fades / hover highlights (`ColorTransform`)**: `ColorTransform` only affects `Paint`, **not** geometry strips—so damage flashes and hover tints still hit the strip cache!

### 3.2 Clip & Viewport Guard Rules

Strip generation inside `StripGenerator` bakes any active clip path into the output strips. Therefore:
1. **Unclipped draws** (the vast majority of AQW draws): eligible for `StripCache` lookup and insertion, generated in an unclipped `StripGenerator` sized to the shape's transformed bounding box (padded to tile boundaries), then shifted by `(dx, dy)` and viewport-culled on replay.
2. **Clipped draws** (inside `PushMask`/`ActivateMask` or `render_alpha_mask`): bypass `StripCache` initially and run through the normal `vello_cpu` path (can be extended later with rectangular clip fast-path if profiling warrants it).
3. **Oversized or degenerate transforms**: skip caching if the transformed bounding box exceeds the viewport or `MAX_CACHED_SHAPE_DIM` (e.g., `2048 px`) or has singular determinant (`|det| < 1e-6`).

### 3.3 Minimal `vello_cpu` Patch Surface

Add a local patched copy (or git patch) of `vello_cpu 0.4.0` under `ruffle/patches/vello_cpu` wired via `[patch.crates-io]` in `ruffle/Cargo.toml`:
1. Add `pub fn fill_cached_strips(&mut self, strips: &[Strip], alphas: &[u8], shift: (i32, i32))` on `RenderContext` (using current `paint`, `blend_mode`, and `mask` state, and respecting `paint_has_area()`).
2. On `Dispatcher` trait:
   - `SingleThreadedDispatcher::fill_cached_strips`: appends shifted, viewport-culled `Strip`s and alpha slice directly into `self.strip_storage` and pushes a `RecordedFill`.
   - `MultiThreadedDispatcher::fill_cached_strips`: appends shifted strips directly on the main thread (or batches them into a zero-flatten `RenderTaskType::CachedStrips` so draw order stays deterministic via `task_idx` without re-flattening Bézier paths on worker threads).
3. Keep the patch minimal and strictly additive so upgrading `vello_cpu` later is a clean rebase.

### 3.4 Memory Budget, Eviction & Lifecycle

Mirror the bounded-memory discipline already established across `ruffle_render_wgpu` and `app/src/mugetsu.rs`:
- **Default budget**: `DEFAULT_STRIP_CACHE_MB = 64` MB (overridable via `RUFFLE_STRIP_CACHE_MB`, `0` disables caching for A/B testing).
- **Entry count cap**: `MAX_STRIP_CACHE_ENTRIES = 65_536` (prevents hashmap bloat from tiny 1-strip shapes).
- **Eviction policy**:
  - At the end of `submit_frame()`, if `total_bytes > max_bytes` or `entries.len() > max_entries`, evict entries with the oldest `last_used_frame` until usage drops below 75% of budget (hysteresis avoids per-frame thrashing).
  - Evict entries unused for `> 300` frames (~12 seconds at 24 FPS) during periodic sweeps (matches room-change turnover when players leave Battleon).
- **Explicit memory pressure**: `SoftwareRenderBackend::trim_memory()` clears the entire `StripCache` immediately (in addition to `offscreen_ctx` and `prev_framebuffer`).
- **Shape teardown**: When a `SoftwareShape` is dropped (`Drop` impl), optionally record its `shape_id` in a shared `AtomicU64`/lock-free tombstone queue so dead SWF library shapes are reclaimed proactively.

---

## 4. Implementation Phases

### Phase 1 — `vello_cpu` Patch & Single-Draw Replay Primitive
- Vendor minimal `vello_cpu 0.4.0` patch under `ruffle/patches/vello_cpu` and wire `[patch.crates-io]` in `ruffle/Cargo.toml` (and root `Cargo.toml` if needed for workspace unification).
- Implement `RenderContext::fill_cached_strips` for both `SingleThreadedDispatcher` and `MultiThreadedDispatcher` with integer `(dx, dy)` strip shifting and viewport bounds clipping.
- Add unit tests inside `vello_cpu` verifying pixel-identical output between `fill_path` and `fill_cached_strips` (including partial offscreen clipping and negative/positive shifts).

### Phase 2 — `StripCache` Module in `ruffle/render/software`
- Add `ruffle/render/software/src/strip_cache.rs` implementing:
  - `StripCacheKey` quantization (`a, b, c, d`, `sub_x, sub_y`, `stroke_width_q`).
  - Offscreen `StripGenerator` scratch buffer (reused across cache misses to avoid allocations).
  - Byte-bounded LRU store with frame-age eviction and `trim_memory()` hook.
  - Telemetry counters (`hits`, `misses`, `bypassed`, `evictions`, `cached_bytes`).
- Assign monotonic `shape_id` to `SoftwareShape` in `shape.rs`.
- Integrate cache lookup/populate into `SceneExecutor::render_shape` in `scene.rs` for unclipped fills and strokes.

### Phase 3 — Telemetry, Diagnostics & A/B Benchmarking
- Expose cache stats in `SoftwareRenderBackend::debug_info()` and periodic debug logs (`hit rate %`, `entries`, `MB used`).
- Support `RUFFLE_STRIP_CACHE_MB=0` for clean A/B comparison on the Windows 11 WARP VM.
- Benchmark in crowded `battleon-1` (24 FPS):
  - Measure CPU % (Task Manager) with `RUFFLE_STRIP_CACHE_MB=0` vs `64`.
  - Measure steady-state RAM (private working set) across 5 room hops to verify eviction keeps memory flat.

---

## 5. Verification Checklist

- [ ] **Pixel parity test**: Render complex curved fills, 1-twip hairline strokes, gradients, and `ColorTransform` tints with `strip_cache` ON vs OFF (`RUFFLE_STRIP_CACHE_MB=0`) and assert **zero pixel difference** (0 max channel delta).
- [ ] **Translation shift test**: Render the same shape shifted by `(+13.0, -7.0)` px and assert a cache hit with pixel-identical output vs direct rasterization.
- [ ] **Clip bypass test**: Verify shapes inside `PushMask`/`ActivateMask` render identically and never pollute unclipped cache entries.
- [ ] **Memory cap & trim test**: Populate past `max_bytes`, verify automatic LRU eviction below 75% budget, and verify `trim_memory()` resets `cached_bytes == 0`.
- [ ] **Clippy & workspace tests**:
  - `cargo clippy --manifest-path ruffle/Cargo.toml -p ruffle_render_software --no-deps -- -D warnings`
  - `cargo test --manifest-path ruffle/Cargo.toml -p ruffle_render_software --lib`
  - `cargo test -p grimlite-ri --no-default-features --features software_video,external_video,lzma,jpegxr,fontconfig-dlopen`
