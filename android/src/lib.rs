//! Grimlite Ri Android runtime (`cdylib`, `android-activity` GameActivity + wgpu + egui).
//!
//! Turu / Mugetsu parity mobile architecture:
//! - **Two-Level Frame-Paced Loop**: Matches `turu`'s `run_loop_paced` + `Screen::step` — ticks
//!   `Player` ONLY when `Instant::now() >= next_frame` (default 24 FPS = 41.67ms budget), while
//!   socket packets, HTTP chunks, FlashCalls, and touch/key input are processed in the inner loop
//!   without premature ticks or vsync-stealing UI presents.
//! - **Opaque Hardware `GpuBlit` (`BlendState::REPLACE`)**: Draws the game texture directly into
//!   the surface viewport with zero alpha-blending and zero `pow(2.4)` gamma shader overhead,
//!   followed by `egui` rendering only the left rail, top navbar, and open tool windows.
//! - **1 GB SWF `HttpCache` + `DiskStorageBackend` + Mobile Memory Cap**: Caches `Game.swf`, maps,
//!   monsters, and gear on disk (`cache/gamefiles`), persists AQW SharedObjects, and enables
//!   `ruffle_render_wgpu::set_memory_pressure(true)` (64 MB texture pool cap) + periodic shape
//!   eviction so mobile GPUs never thrash system swap RAM.

#[cfg(target_os = "android")]
mod adpf;
#[cfg(target_os = "android")]
mod audio;

#[cfg(target_os = "android")]
mod runtime {
    use android_activity::input::{InputEvent, KeyAction, KeyMapChar, Keycode, MotionAction};
    use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
    use egui::{Context, Pos2, RawInput, Rect};
    use grimlite_bot::Bot;
    use grimlite_bot::game::state::BotAlertKind;
    use grimlite_egui::{
        GrimliteUi, MOBILE_RAIL_WIDTH, MobileGraphicsApi, MobilePerfState, MobileRenderPreset,
        MobileVectorQuality, TabBarAction, TabDescriptor,
    };
    use grimlite_frontend::capture::CaptureNavigator;
    use grimlite_frontend::external::GrimliteExternalInterface;
    use grimlite_frontend::gpu::{GpuBlit, GpuTextureTarget, TabPlayerGuard};
    use grimlite_frontend::pacing::Pacing;
    use grimlite_frontend::ruffle_host::{FlashCallRequest, RuffleFlashHost, answer_flash_call};
    use ruffle_core::backend::navigator::{OwnedFuture, SocketMode};
    use ruffle_core::backend::ui::{
        DialogResultFuture, FileFilter, FontDefinition, FullscreenError, LanguageIdentifier,
        MouseCursor, MultiDialogResultFuture, NullUiBackend, UiBackend,
    };
    use ruffle_core::events::{
        KeyDescriptor, KeyLocation, LogicalKey, MouseButton, NamedKey, PhysicalKey, PlayerEvent,
        TextControlCode,
    };
    use ruffle_core::font::FontQuery;
    use ruffle_core::{FloatDuration, LoadBehavior, Player, PlayerBuilder, TextSelection};
    use ruffle_frontend_utils::backends::navigator::{
        ExternalNavigatorBackend, FutureSpawner, NavigatorInterface,
    };
    use ruffle_render_wgpu::target::RenderTarget as _;
    use ruffle_frontend_utils::backends::storage::DiskStorageBackend;
    use ruffle_frontend_utils::content::{ContentDescriptor, PlayingContent};
    use ruffle_render::backend::ViewportDimensions;
    use ruffle_render::quality::StageQuality;
    use ruffle_render_wgpu::backend::{
        WgpuRenderBackend, create_wgpu_instance, request_adapter_and_device,
    };
    use ruffle_render_wgpu::descriptors::Descriptors;
    use std::collections::HashSet;
    use std::fs::File;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, OnceLock, mpsc};
    use std::time::{Duration, Instant};
    use url::Url;

    const DOC_PICK_LAG_IMAGE: i32 = 1;
    const DOC_PICK_GBOT: i32 = 2;
    const DOC_SAVE_GBOT: i32 = 3;
    const DOC_PICK_MAID_JSON: i32 = 4;
    const DOC_SAVE_MAID_JSON: i32 = 5;
    const DOC_PICK_PLUGIN: i32 = 6;
    const DOC_PICK_BOTS_FOLDER: i32 = 7;

    static GLOBAL_ENGINE_TX: OnceLock<Mutex<Option<mpsc::Sender<EngineMsg>>>> = OnceLock::new();
    static PENDING_SHARED_FILES: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    pub(super) static SAFE_LEFT_PX: AtomicI32 = AtomicI32::new(0);
    pub(super) static REFRESH_MILLIHERTZ: AtomicU32 = AtomicU32::new(60_000);

    pub(super) fn enqueue_shared_file(path: PathBuf) {
        if !send_global_engine_msg(EngineMsg::SharedFile(path.clone()))
            && let Ok(mut guard) = PENDING_SHARED_FILES.get_or_init(|| Mutex::new(Vec::new())).lock()
        {
            guard.push(path);
        }
    }

    fn drain_pending_shared_files() -> Vec<PathBuf> {
        PENDING_SHARED_FILES
            .get()
            .and_then(|slot| slot.lock().ok())
            .map(|mut guard| std::mem::take(&mut *guard))
            .unwrap_or_default()
    }

    fn safe_left_dp(ppp: f32) -> f32 {
        (SAFE_LEFT_PX.load(Ordering::Relaxed).max(0) as f32) / ppp.max(1.0)
    }

    pub(super) fn send_global_engine_msg(msg: EngineMsg) -> bool {
        if let Some(slot) = GLOBAL_ENGINE_TX.get()
            && let Ok(guard) = slot.lock()
            && let Some(tx) = guard.as_ref()
        {
            return tx.send(msg).is_ok();
        }
        false
    }

    /// Backend-agnostic performance switches enabled before any worker threads start.
    ///
    /// Note: `RUFFLE_RENDER_THREAD`, `RUFFLE_SHAPE_UPLOADS`, and `RUFFLE_GL_WARM_UP` are configured
    /// AFTER GPU initialization in `configure_backend_switches()` so OpenGL ES stays strictly
    /// single-threaded (zero EGL context thrashing) while Vulkan uses threaded command recording.
    const DEFAULT_ON_SWITCHES: [&str; 7] = [
        "RUFFLE_LEAN_SCRIPTS",
        "RUFFLE_LEAN_FRAMES",
        "RUFFLE_LEAN_RENDER",
        "RUFFLE_PAGE_BLENDS",
        "RUFFLE_PICK_BOUNDS",
        "RUFFLE_SHARP_SNAPSHOTS",
        "RUFFLE_EARLY_SCRIPTS",
    ];

    /// Mobile-friendly `vello_cpu` strip cache cap (24 MB vs desktop's 64 MB).
    const ANDROID_STRIP_CACHE_BYTES: usize = 24 * 1024 * 1024;
    /// Healthy rendered frames required before clearing the Vulkan boot-trial sentinel.
    const VK_TRIAL_HEALTHY_FRAMES: u64 = 30;
    /// Rendered frames before performing the first disk flush of compiled Vulkan pipelines.
    const PIPELINE_CACHE_SAVE_AFTER_FRAMES: u64 = 120;

    /// Longest gap between drawn pictures when skipping behind frames.
    const MAX_DRAW_GAP: Duration = Duration::from_millis(250);
    /// Minimum interval between standalone UI-only draws (30 Hz).
    const UI_FRAME: Duration = Duration::from_millis(33);
    /// Unused vector shape eviction cadence (60s, evicts shapes idle for >5 min).
    const SHAPE_SWEEP_EVERY: Duration = Duration::from_secs(60);
    /// Periodic GPU non-blocking poll & `/proc/meminfo` check cadence.
    const GPU_MAINT_EVERY: Duration = Duration::from_secs(10);
    /// Minimum cooldown between automatic low-memory GPU trims.
    const LOW_MEM_TRIM_EVERY: Duration = Duration::from_secs(30);
    /// Trigger automatic GPU/shape trim when available phone RAM drops below 15%.
    const LOW_MEM_PERCENT: u64 = 15;
    /// Interval between Android frame-pacing performance summaries in logcat (`GrimliteRi` tag).
    const PERF_LOG_EVERY: Duration = Duration::from_secs(5);

    struct AsyncPaintStats {
        draw_count: AtomicU64,
        draw_us: AtomicU64,
        draw_max_us: AtomicU64,
        acquire_us: AtomicU64,
        present_us: AtomicU64,
    }

    impl AsyncPaintStats {
        fn new() -> Self {
            Self {
                draw_count: AtomicU64::new(0),
                draw_us: AtomicU64::new(0),
                draw_max_us: AtomicU64::new(0),
                acquire_us: AtomicU64::new(0),
                present_us: AtomicU64::new(0),
            }
        }

        fn record(&self, total: Duration, acquire: Duration, present: Duration) {
            let us = total.as_micros() as u64;
            self.draw_count.fetch_add(1, Ordering::Relaxed);
            self.draw_us.fetch_add(us, Ordering::Relaxed);
            self.draw_max_us.fetch_max(us, Ordering::Relaxed);
            self.acquire_us
                .fetch_add(acquire.as_micros() as u64, Ordering::Relaxed);
            self.present_us
                .fetch_add(present.as_micros() as u64, Ordering::Relaxed);
        }

        fn take(&self) -> (u64, u64, u64, u64, u64) {
            (
                self.draw_count.swap(0, Ordering::Relaxed),
                self.draw_us.swap(0, Ordering::Relaxed),
                self.draw_max_us.swap(0, Ordering::Relaxed),
                self.acquire_us.swap(0, Ordering::Relaxed),
                self.present_us.swap(0, Ordering::Relaxed),
            )
        }
    }

    struct PendingPaint(Arc<AtomicUsize>);

    impl PendingPaint {
        fn new(paints: &Arc<AtomicUsize>) -> Self {
            paints.fetch_add(1, Ordering::AcqRel);
            Self(paints.clone())
        }
    }

    impl Drop for PendingPaint {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::AcqRel);
        }
    }

    /// Waits for queued async paint jobs before reconfiguring or detaching a surface (bounded
    /// to 2 s so a lost GPU device cannot wedge window lifecycle callbacks).
    fn wait_for_paints(paints: &AtomicUsize) {
        let started = Instant::now();
        while paints.load(Ordering::Acquire) > 0 && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn pop_error_scope(scope: wgpu::ErrorScopeGuard) -> Option<wgpu::Error> {
        let future = std::pin::pin!(scope.pop());
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        match std::future::Future::poll(future, &mut context) {
            std::task::Poll::Ready(error) => error,
            std::task::Poll::Pending => None,
        }
    }

    /// Reconfigures the window surface inside error scopes while draining in-flight paints and
    /// blocking concurrent render-thread flushes.
    fn configure_surface(
        desc: &Descriptors,
        surf: &wgpu::Surface<'static>,
        cfg: &wgpu::SurfaceConfiguration,
        pending_paints: &AtomicUsize,
    ) -> bool {
        wait_for_paints(pending_paints);
        let _gate = ruffle_render_wgpu::render_thread::reconfiguring();
        let validation = desc.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = desc.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        surf.configure(&desc.device, cfg);
        let err = pop_error_scope(memory).or_else(|| pop_error_scope(validation));
        if let Some(ref e) = err {
            log::warn!(
                "Surface configure failed ({}x{}): {e}",
                cfg.width,
                cfg.height
            );
        }
        err.is_none()
    }

    struct FramePerf {
        window_start: Instant,
        fps_since: Instant,
        fps_renders: u32,
        last_frame_at: Option<Instant>,
        game_frames: u64,
        tick_count: u64,
        tick_us: u64,
        tick_max_us: u64,
        render_count: u64,
        render_us: u64,
        render_max_us: u64,
        skipped_behind: u64,
        draw_count: u64,
        draw_us: u64,
        draw_max_us: u64,
        ui_us: u64,
        acquire_us: u64,
        present_us: u64,
        hitches: u64,
        worst_gap_us: u64,
        coalesced_moves: u64,
    }

    impl FramePerf {
        fn new() -> Self {
            let now = Instant::now();
            Self {
                window_start: now,
                fps_since: now,
                fps_renders: 0,
                last_frame_at: None,
                game_frames: 0,
                tick_count: 0,
                tick_us: 0,
                tick_max_us: 0,
                render_count: 0,
                render_us: 0,
                render_max_us: 0,
                skipped_behind: 0,
                draw_count: 0,
                draw_us: 0,
                draw_max_us: 0,
                ui_us: 0,
                acquire_us: 0,
                present_us: 0,
                hitches: 0,
                worst_gap_us: 0,
                coalesced_moves: 0,
            }
        }

        fn record_frames(&mut self, frames: u64, took: Duration, frame_dur: Duration) {
            let us = took.as_micros() as u64;
            self.game_frames += frames;
            self.tick_count += 1;
            self.tick_us += us;
            self.tick_max_us = self.tick_max_us.max(us);

            let now = Instant::now();
            if let Some(prev) = self.last_frame_at.replace(now) {
                let gap = now.duration_since(prev);
                let gap_us = gap.as_micros() as u64;
                self.worst_gap_us = self.worst_gap_us.max(gap_us);
                if gap >= frame_dur * 3 / 2 {
                    self.hitches += 1;
                }
            }
        }

        fn record_render(&mut self, took: Duration, mobile_perf: &MobilePerfState) {
            let us = took.as_micros() as u64;
            self.render_count += 1;
            self.render_us += us;
            self.render_max_us = self.render_max_us.max(us);

            self.fps_renders += 1;
            let elapsed = self.fps_since.elapsed().as_secs_f32();
            if elapsed >= 1.0 {
                mobile_perf.set_rendered_fps(self.fps_renders as f32 / elapsed);
                self.fps_renders = 0;
                self.fps_since = Instant::now();
            }
        }

        fn record_ui(&mut self, ui: Duration) {
            self.ui_us += ui.as_micros() as u64;
        }

        fn maybe_log(&mut self, now: Instant, async_stats: &AsyncPaintStats) {
            let elapsed = now.duration_since(self.window_start);
            if elapsed < PERF_LOG_EVERY {
                return;
            }
            let (draw_count, draw_us, draw_max_us, acquire_us, present_us) = async_stats.take();
            self.draw_count += draw_count;
            self.draw_us += draw_us;
            self.draw_max_us = self.draw_max_us.max(draw_max_us);
            self.acquire_us += acquire_us;
            self.present_us += present_us;
            let secs = elapsed.as_secs_f64().max(0.001);
            if self.game_frames > 0 || self.draw_count > 0 {
                let avg = |us: u64, count: u64| -> f64 {
                    if count > 0 {
                        us as f64 / 1000.0 / count as f64
                    } else {
                        0.0
                    }
                };
                log::info!(
                    "perf: game {:.1} fps, rendered {:.1} fps ({} skipped behind), {} hitches (worst {:.0}ms) | \
                     tick {:.1}/{:.1}ms, render {:.1}/{:.1}ms, draw {:.1}/{:.1}ms (ui {:.1}, acq {:.1}, pres {:.1}ms) | \
                     moves coalesced {}",
                    self.game_frames as f64 / secs,
                    self.render_count as f64 / secs,
                    self.skipped_behind,
                    self.hitches,
                    self.worst_gap_us as f64 / 1000.0,
                    avg(self.tick_us, self.tick_count),
                    self.tick_max_us as f64 / 1000.0,
                    avg(self.render_us, self.render_count),
                    self.render_max_us as f64 / 1000.0,
                    avg(self.draw_us, self.draw_count),
                    self.draw_max_us as f64 / 1000.0,
                    avg(self.ui_us, self.draw_count),
                    avg(self.acquire_us, self.draw_count),
                    avg(self.present_us, self.draw_count),
                    self.coalesced_moves,
                );
            }
            self.window_start = now;
            self.game_frames = 0;
            self.tick_count = 0;
            self.tick_us = 0;
            self.tick_max_us = 0;
            self.render_count = 0;
            self.render_us = 0;
            self.render_max_us = 0;
            self.skipped_behind = 0;
            self.draw_count = 0;
            self.draw_us = 0;
            self.draw_max_us = 0;
            self.ui_us = 0;
            self.acquire_us = 0;
            self.present_us = 0;
            self.hitches = 0;
            self.worst_gap_us = 0;
            self.coalesced_moves = 0;
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) enum TouchKind {
        Down,
        Move,
        Up,
    }

    pub(super) enum EngineMsg {
        InitWindow,
        ResizeWindow,
        DetachWindow(mpsc::SyncSender<()>),
        Paused(bool),
        Destroy,
        Touch {
            kind: TouchKind,
            px: f32,
            py: f32,
        },
        TextDelta {
            backspaces: usize,
            inserted: String,
        },
        KeyBackspace,
        KeyEnter,
        KeyChar(char),
        Task(u64, async_task::Runnable),
        FlashCall(u64, FlashCallRequest),
        DocumentPicked {
            tab_id: u64,
            kind: i32,
            path: Option<String>,
        },
        DocumentSaved {
            tab_id: u64,
            kind: i32,
            name: Option<String>,
        },
        StopAllBots,
        TrimMemory(i32),
        FreeMemoryNow,
        RestartApp,
        GameFieldEdited {
            session_id: i32,
            text: String,
            start: usize,
            end: usize,
        },
        GameFieldEnter(i32),
        GameFieldClosed(i32),
        SafeLeftInset(i32),
        SharedFile(PathBuf),
    }

    struct AndroidTab {
        id: u64,
        bot: Arc<Bot>,
        player: Arc<Mutex<Player>>,
        segments: Mutex<Vec<wgpu::CommandEncoder>>,
        ui: GrimliteUi,
        bg_accum_ms: f64,
        was_logged_in: bool,
        was_bot_running: bool,
        last_username: String,
        last_bot_name: String,
        suppress_next_bot_stop_alert: bool,
    }

    struct LocalExecutor {
        tab_id: u64,
        tx: mpsc::Sender<EngineMsg>,
    }

    impl<E: std::error::Error + 'static> FutureSpawner<E> for LocalExecutor {
        fn spawn(&self, future: OwnedFuture<(), E>) {
            let future = async {
                if let Err(e) = future.await {
                    log::error!("Android navigator future error: {e}");
                }
            };
            let tab_id = self.tab_id;
            let tx = self.tx.clone();
            let schedule = move |task| {
                let _ = tx.send(EngineMsg::Task(tab_id, task));
            };
            let (runnable, task) = async_task::spawn_local(future, schedule);
            task.detach();
            runnable.schedule();
        }
    }

    #[derive(Clone, Default)]
    struct NoDialogs;

    impl NavigatorInterface for NoDialogs {
        fn navigate_to_website(&self, _url: Url) {}

        async fn open_file(&self, path: &Path) -> std::io::Result<File> {
            File::open(path)
        }

        async fn confirm_socket(&self, _host: &str, _port: u16) -> bool {
            true
        }
    }

    fn ensure_host_swf(data_dir: &Path) -> PathBuf {
        let _ = std::fs::create_dir_all(data_dir);
        let path = data_dir.join("grimlite.swf");
        let up_to_date = std::fs::read(&path).is_ok_and(|b| b == grimlite_bot::HOST_SWF);
        if !up_to_date {
            let _ = std::fs::write(&path, grimlite_bot::HOST_SWF);
        }
        path
    }

    struct AndroidUiBackend {
        app: AndroidApp,
        inner: NullUiBackend,
    }

    impl AndroidUiBackend {
        fn new(app: AndroidApp) -> Self {
            Self {
                app,
                inner: NullUiBackend::new(),
            }
        }
    }

    impl UiBackend for AndroidUiBackend {
        fn mouse_visible(&self) -> bool {
            self.inner.mouse_visible()
        }
        fn set_mouse_visible(&mut self, visible: bool) {
            self.inner.set_mouse_visible(visible);
        }
        fn set_mouse_cursor(&mut self, cursor: MouseCursor) {
            self.inner.set_mouse_cursor(cursor);
        }
        fn clipboard_content(&mut self) -> String {
            jni_read_clipboard(&self.app)
        }
        fn set_clipboard_content(&mut self, content: String) {
            jni_copy_text(&self.app, &content);
        }
        fn set_fullscreen(&mut self, is_full: bool) -> Result<(), FullscreenError> {
            self.inner.set_fullscreen(is_full)
        }
        fn display_root_movie_download_failed_message(
            &self,
            invalid_swf: bool,
            fetch_error: String,
        ) {
            self.inner
                .display_root_movie_download_failed_message(invalid_swf, fetch_error);
        }
        fn message(&self, message: &str) {
            self.inner.message(message);
        }
        fn open_virtual_keyboard(&self) {
            // Handled by `GameField::sync` -> native Android `NativeTextFieldBar` docked above keyboard.
        }
        fn close_virtual_keyboard(&self) {
            // Handled by `GameField::sync`.
        }
        fn supports_touch_events(&self) -> bool {
            true
        }
        fn language(&self) -> LanguageIdentifier {
            self.inner.language()
        }
        fn display_unsupported_video(&self, url: Url) {
            self.inner.display_unsupported_video(url);
        }
        fn load_device_font(
            &self,
            query: &FontQuery,
            register: &mut dyn FnMut(FontDefinition),
        ) {
            self.inner.load_device_font(query, register);
        }
        fn sort_device_fonts(
            &self,
            query: &FontQuery,
            register: &mut dyn FnMut(FontDefinition),
        ) -> Vec<FontQuery> {
            self.inner.sort_device_fonts(query, register)
        }
        fn display_file_open_dialog(&mut self, filters: Vec<FileFilter>) -> Option<DialogResultFuture> {
            self.inner.display_file_open_dialog(filters)
        }
        fn display_file_open_dialog_multiple(
            &mut self,
            filters: Vec<FileFilter>,
        ) -> Option<MultiDialogResultFuture> {
            self.inner.display_file_open_dialog_multiple(filters)
        }
        fn display_file_save_dialog(
            &mut self,
            file_name: String,
            title: String,
        ) -> Option<DialogResultFuture> {
            self.inner.display_file_save_dialog(file_name, title)
        }
        fn close_file_dialog(&mut self) {
            self.inner.close_file_dialog();
        }
    }

    /// Computes physical viewport rect `(left_px, raw_w, raw_h)` and scaled offscreen
    /// render dimensions `(drawn_w, drawn_h, render_scale)`.
    fn compute_game_layout(
        win_w: u32,
        win_h: u32,
        ppp: f32,
        rail_collapsed: bool,
        max_render_height: Option<u32>,
    ) -> (f32, u32, u32, u32, u32, f64) {
        let left_px = if rail_collapsed {
            0.0
        } else {
            (MOBILE_RAIL_WIDTH * ppp).round() + SAFE_LEFT_PX.load(Ordering::Relaxed).max(0) as f32
        };
        let raw_w = win_w.saturating_sub(left_px as u32).max(1);
        let raw_h = win_h.max(1);
        let render_scale = match max_render_height {
            Some(cap) if raw_h > cap => f64::from(cap) / f64::from(raw_h),
            _ => 1.0,
        };
        let drawn_w = ((f64::from(raw_w) * render_scale).round() as u32).max(1);
        let drawn_h = ((f64::from(raw_h) * render_scale).round() as u32).max(1);
        (left_px, raw_w, raw_h, drawn_w, drawn_h, render_scale)
    }

    const MAX_GAME_FIELD_CHARS: usize = 150;

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct GameFieldContents {
        text: String,
        start: usize,
        end: usize,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FocusedGameField {
        contents: GameFieldContents,
        password: bool,
    }

    #[derive(Clone, Debug)]
    enum ActiveInputTarget {
        Flash(FocusedGameField),
        Egui {
            id: egui::Id,
            text: String,
            password: bool,
            user_edited: bool,
        },
    }

    /// Synchronizes both Ruffle's focused Flash `EditText` and focused `egui::TextEdit` widgets
    /// with Kotlin's native `NativeTextFieldBar` docked directly above the soft keyboard.
    #[derive(Default)]
    struct GameField {
        next_session_id: i32,
        session_id: i32,
        shown: Option<ActiveInputTarget>,
    }

    impl GameField {
        fn alloc_session(&mut self) -> i32 {
            self.next_session_id = self.next_session_id.wrapping_add(1).max(1);
            self.session_id = self.next_session_id;
            self.session_id
        }

        fn is_egui_active(&self) -> bool {
            matches!(self.shown, Some(ActiveInputTarget::Egui { .. }))
        }

        fn sync_flash(&mut self, app: &AndroidApp, player: &mut Player, aside: bool) {
            if aside {
                if matches!(self.shown, Some(ActiveInputTarget::Flash(_))) {
                    self.hide(app);
                }
                return;
            }
            let focused = inspect_focused_flash_field(player);
            match (&self.shown, focused) {
                (None, Some(focused)) => {
                    let sid = self.alloc_session();
                    jni_show_game_field(
                        app,
                        sid,
                        &focused.contents,
                        focused.password,
                        MAX_GAME_FIELD_CHARS as i32,
                        "Type in the game",
                    );
                    self.shown = Some(ActiveInputTarget::Flash(focused));
                }
                (Some(ActiveInputTarget::Flash(shown)), Some(focused))
                    if shown.password != focused.password =>
                {
                    // Switched directly between plain text (e.g. username) and password field.
                    let sid = self.alloc_session();
                    jni_show_game_field(
                        app,
                        sid,
                        &focused.contents,
                        focused.password,
                        MAX_GAME_FIELD_CHARS as i32,
                        "Type in the game",
                    );
                    self.shown = Some(ActiveInputTarget::Flash(focused));
                }
                (Some(ActiveInputTarget::Flash(shown)), Some(focused))
                    if shown.contents != focused.contents =>
                {
                    jni_update_game_field(app, self.session_id, &focused.contents);
                    self.shown = Some(ActiveInputTarget::Flash(focused));
                }
                (Some(ActiveInputTarget::Flash(_)), None) => {
                    self.hide(app);
                }
                _ => {}
            }
        }

        fn sync_egui(
            &mut self,
            app: &AndroidApp,
            egui_ctx: &Context,
            platform_output: &egui::PlatformOutput,
        ) {
            let Some(ime) = platform_output.ime.as_ref() else {
                if matches!(self.shown, Some(ActiveInputTarget::Egui { .. })) {
                    self.hide(app);
                }
                return;
            };
            let Some(focused_id) = egui_ctx.memory(|m| m.focused()) else {
                if matches!(self.shown, Some(ActiveInputTarget::Egui { .. })) {
                    self.hide(app);
                }
                return;
            };
            let password = matches!(ime.purpose, egui::IMEPurpose::Password);

            if let Some(ActiveInputTarget::Egui {
                id,
                password: prev_pw,
                ..
            }) = &self.shown
                && *id == focused_id
                && *prev_pw == password
            {
                return;
            }

            let mut initial_text = String::new();
            let mut hint = String::new();
            for ev in &platform_output.events {
                let info = match ev {
                    egui::output::OutputEvent::Clicked(i)
                    | egui::output::OutputEvent::DoubleClicked(i)
                    | egui::output::OutputEvent::TripleClicked(i)
                    | egui::output::OutputEvent::FocusGained(i)
                    | egui::output::OutputEvent::ValueChanged(i)
                    | egui::output::OutputEvent::TextSelectionChanged(i) => i,
                };
                if info.typ == egui::WidgetType::TextEdit {
                    if let Some(val) = info.current_text_value.as_ref() {
                        initial_text = val.clone();
                    }
                    if let Some(lbl) = info.label.as_ref()
                        && !lbl.trim().is_empty()
                    {
                        hint = lbl.clone();
                    }
                }
            }

            // Password widget_info values are masked with bullets; start empty so tapping without
            // editing preserves the existing password while typing replaces it cleanly.
            let bar_text = if password { String::new() } else { initial_text };
            let utf16_len = bar_text.encode_utf16().count();
            let contents = GameFieldContents {
                text: bar_text.clone(),
                start: utf16_len,
                end: utf16_len,
            };
            let resolved_hint = if hint.is_empty() {
                if password {
                    "Enter password"
                } else {
                    "Type text"
                }
            } else {
                hint.as_str()
            };
            let sid = self.alloc_session();
            jni_show_game_field(app, sid, &contents, password, 0, resolved_hint);
            self.shown = Some(ActiveInputTarget::Egui {
                id: focused_id,
                text: bar_text,
                password,
                user_edited: false,
            });
        }

        fn hide(&mut self, app: &AndroidApp) {
            if self.shown.take().is_some() {
                jni_hide_game_field(app, self.session_id);
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn edited(
            &mut self,
            session_id: i32,
            text: String,
            start: usize,
            end: usize,
            active_tab: Option<&AndroidTab>,
            pending_egui_events: &mut Vec<egui::Event>,
            needs_game_render: &mut bool,
            ui_dirty: &mut bool,
        ) {
            if session_id != self.session_id {
                return;
            }
            match self.shown.as_mut() {
                Some(ActiveInputTarget::Flash(focused)) => {
                    if let Some(tab) = active_tab
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        p.mutate_with_update_context(|context| {
                            let Some(field) = context.focus_tracker.get_as_edit_text() else {
                                return;
                            };
                            if !field.is_editable() {
                                return;
                            }
                            let old: Vec<u16> = field.text().iter().collect();
                            let new: Vec<u16> = text.encode_utf16().collect();
                            if old != new {
                                let prefix =
                                    old.iter().zip(&new).take_while(|(a, b)| a == b).count();
                                let most = old.len().min(new.len()) - prefix;
                                let suffix = old
                                    .iter()
                                    .rev()
                                    .zip(new.iter().rev())
                                    .take(most)
                                    .take_while(|(a, b)| a == b)
                                    .count();
                                field.set_selection(Some(TextSelection::for_range(
                                    prefix,
                                    old.len() - suffix,
                                )));
                                let typed =
                                    String::from_utf16_lossy(&new[prefix..new.len() - suffix]);
                                if typed.is_empty() {
                                    field.text_control_input(TextControlCode::Backspace, context);
                                } else {
                                    field.text_input(typed, context);
                                }
                            }
                            field.set_selection(Some(TextSelection::for_range(start, end)));
                        });
                        focused.contents = GameFieldContents { text, start, end };
                        *needs_game_render = true;
                    }
                }
                Some(ActiveInputTarget::Egui {
                    text: prev_text,
                    password,
                    user_edited,
                    ..
                }) => {
                    if text == *prev_text && (*user_edited || !*password || text.is_empty()) {
                        return;
                    }
                    *prev_text = text.clone();
                    *user_edited = true;
                    pending_egui_events.push(egui::Event::Key {
                        key: egui::Key::A,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::COMMAND,
                    });
                    if text.is_empty() {
                        pending_egui_events.push(egui::Event::Key {
                            key: egui::Key::Backspace,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    } else {
                        pending_egui_events.push(egui::Event::Paste(text));
                    }
                    *ui_dirty = true;
                }
                None => {}
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn enter(
            &mut self,
            app: &AndroidApp,
            session_id: i32,
            active_tab: Option<&AndroidTab>,
            egui_ctx: &Context,
            pending_egui_events: &mut Vec<egui::Event>,
            needs_game_render: &mut bool,
            ui_dirty: &mut bool,
        ) {
            if session_id != self.session_id {
                return;
            }
            match &self.shown {
                Some(ActiveInputTarget::Flash(_)) => {
                    if let Some(tab) = active_tab
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        send_flash_enter(&mut p);
                        *needs_game_render = true;
                    }
                }
                Some(ActiveInputTarget::Egui { id, .. }) => {
                    let target_id = *id;
                    pending_egui_events.push(egui::Event::Key {
                        key: egui::Key::Enter,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                    self.hide(app);
                    egui_ctx.memory_mut(|mem| {
                        if mem.focused() == Some(target_id) {
                            mem.surrender_focus(target_id);
                        }
                    });
                    *ui_dirty = true;
                }
                None => {}
            }
        }

        fn closed(
            &mut self,
            session_id: i32,
            active_tab: Option<&AndroidTab>,
            egui_ctx: &Context,
            needs_game_render: &mut bool,
            ui_dirty: &mut bool,
        ) {
            if session_id != self.session_id {
                return;
            }
            match self.shown.take() {
                Some(ActiveInputTarget::Flash(_)) => {
                    if let Some(tab) = active_tab
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        p.mutate_with_update_context(|context| {
                            let tracker = context.focus_tracker;
                            tracker.set(None, context);
                        });
                        *needs_game_render = true;
                    }
                }
                Some(ActiveInputTarget::Egui { id, .. }) => {
                    egui_ctx.memory_mut(|mem| {
                        if mem.focused() == Some(id) {
                            mem.surrender_focus(id);
                        }
                    });
                    *ui_dirty = true;
                }
                None => {}
            }
        }
    }

    fn jni_show_game_field(
        app: &AndroidApp,
        session_id: i32,
        contents: &GameFieldContents,
        password: bool,
        max_chars: i32,
        hint: &str,
    ) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let jtext = jni::objects::JString::from_str(env, &contents.text)?;
            let jhint = jni::objects::JString::from_str(env, hint)?;
            env.call_method(
                &*activity,
                jni::jni_str!("showGameField"),
                jni::jni_sig!("(ILjava/lang/String;IIZILjava/lang/String;)V"),
                &[
                    jni::objects::JValue::Int(session_id),
                    jni::objects::JValue::Object(&jtext),
                    jni::objects::JValue::Int(contents.start as i32),
                    jni::objects::JValue::Int(contents.end as i32),
                    jni::objects::JValue::Bool(password),
                    jni::objects::JValue::Int(max_chars),
                    jni::objects::JValue::Object(&jhint),
                ],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI showGameField call failed: {e}");
        }
    }

    fn jni_update_game_field(app: &AndroidApp, session_id: i32, contents: &GameFieldContents) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let jtext = jni::objects::JString::from_str(env, &contents.text)?;
            env.call_method(
                &*activity,
                jni::jni_str!("updateGameField"),
                jni::jni_sig!("(ILjava/lang/String;II)V"),
                &[
                    jni::objects::JValue::Int(session_id),
                    jni::objects::JValue::Object(&jtext),
                    jni::objects::JValue::Int(contents.start as i32),
                    jni::objects::JValue::Int(contents.end as i32),
                ],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI updateGameField call failed: {e}");
        }
    }

    fn jni_hide_game_field(app: &AndroidApp, session_id: i32) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            env.call_method(
                &*activity,
                jni::jni_str!("hideGameField"),
                jni::jni_sig!("(I)V"),
                &[jni::objects::JValue::Int(session_id)],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI hideGameField call failed: {e}");
        }
    }

    /// Reads `MemAvailable` and `MemTotal` (in bytes) from `/proc/meminfo`.
    fn read_meminfo() -> Option<(u64, u64)> {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let field = |name: &str| -> Option<u64> {
            text.lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
                .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
                .map(|kb| kb * 1024)
        };
        Some((field("MemAvailable")?, field("MemTotal")?))
    }

    fn stage_quality_for_mobile(q: MobileVectorQuality) -> StageQuality {
        match q {
            MobileVectorQuality::High => StageQuality::High,
            MobileVectorQuality::Medium => StageQuality::Medium,
            MobileVectorQuality::Low => StageQuality::Low,
        }
    }

    fn mobile_software_threads() -> u16 {
        let cpus = std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(4);
        // Stay on big/mid cores to maximize throughput without thermal throttling on mobile SoCs.
        (cpus / 2).clamp(2, 4) as u16
    }

    /// Presents `ruffle_render_software` dirty row bands into a `wgpu` texture for `GpuBlit`.
    struct AndroidSoftwareTarget {
        descriptors: Arc<Descriptors>,
        blit: Arc<GpuBlit>,
        texture: wgpu::Texture,
        bind_group: wgpu::BindGroup,
        width: u32,
        height: u32,
    }

    impl AndroidSoftwareTarget {
        fn new(
            descriptors: Arc<Descriptors>,
            blit: Arc<GpuBlit>,
            width: u32,
            height: u32,
        ) -> Self {
            let (texture, bind_group) =
                Self::create_backing(&descriptors.device, &blit, width.max(1), height.max(1));
            Self {
                descriptors,
                blit,
                texture,
                bind_group,
                width: width.max(1),
                height: height.max(1),
            }
        }

        fn create_backing(
            device: &wgpu::Device,
            blit: &GpuBlit,
            width: u32,
            height: u32,
        ) -> (wgpu::Texture, wgpu::BindGroup) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("grimlite_android_software_fb"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = blit.bind_group(device, &view);
            (texture, bind_group)
        }
    }

    impl ruffle_render_software::SoftwareTarget for AndroidSoftwareTarget {
        fn resize(&mut self, width: u32, height: u32) {
            let w = width.max(1);
            let h = height.max(1);
            if (w, h) != (self.width, self.height) {
                let (texture, bind_group) =
                    Self::create_backing(&self.descriptors.device, &self.blit, w, h);
                self.texture = texture;
                self.bind_group = bind_group;
                self.width = w;
                self.height = h;
            }
        }

        fn present_rgba(
            &mut self,
            width: u32,
            height: u32,
            y_offset: u32,
            rows_height: u32,
            rgba_rows: &[u8],
        ) {
            if width != self.width || height != self.height {
                self.resize(width, height);
            }
            if rows_height == 0 || rgba_rows.is_empty() {
                return;
            }
            self.descriptors.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: y_offset,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                rgba_rows,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(rows_height),
                },
                wgpu::Extent3d {
                    width,
                    height: rows_height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Single Source of Truth for trimming either GPU or CPU renderer caches on a tab.
    fn trim_tab_renderer(player: &mut Player) {
        if ruffle_render_wgpu::render_thread::with_wgpu_backend::<GpuTextureTarget, _>(
            player.renderer_mut(),
            |r| r.aqw_trim_memory(),
        )
        .is_none()
            && let Some(soft) = (player.renderer_mut() as &mut dyn std::any::Any)
                .downcast_mut::<ruffle_render_software::SoftwareRenderBackend<AndroidSoftwareTarget>>()
        {
            soft.trim_memory();
        }
    }

    /// Frees unused shapes (>2 min), idle pooled GPU textures, and optionally unused SWF
    /// libraries across all tabs. Sweeping unused libraries during low-memory / background trims
    /// helps prevent Android LMK kills during long room-hopping farming sessions.
    fn trim_tabs_memory(tabs: &mut [AndroidTab], why: &str, sweep_libraries: bool) {
        let shapes = ruffle_core::evict_unused_shapes(120);
        let mut freed_libs = 0usize;
        for tab in tabs.iter_mut() {
            if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments) {
                if sweep_libraries {
                    let (libs, _) = p.free_unused_libraries_now();
                    freed_libs += libs;
                }
                trim_tab_renderer(&mut p);
            }
        }
        log::info!(
            "memory trim ({why}): freed {shapes} unused shapes, {freed_libs} unused SWFs, and spare renderer caches"
        );
    }

    /// On-demand aggressive trim (Game Options -> "Free Memory Now"): unloads unused SWF
    /// libraries, evicts shapes idle for >30 s, and flushes spare pooled GPU textures.
    fn free_tabs_memory_now(tabs: &mut [AndroidTab], mobile_perf: &MobilePerfState) {
        let mut total_libs = 0usize;
        let mut total_ms = 0.0f64;
        let shapes = ruffle_core::evict_unused_shapes(30);
        for tab in tabs.iter_mut() {
            if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments) {
                let (libs, took_ms) = p.free_unused_libraries_now();
                total_libs += libs;
                total_ms += took_ms;
                trim_tab_renderer(&mut p);
            }
        }
        let msg = format!(
            "Freed {total_libs} SWFs ({total_ms:.1}ms), {shapes} shapes & spare renderer caches"
        );
        log::info!("memory free now: {msg}");
        if let Some(tab) = tabs.first() {
            tab.bot.logs.push_debug(format!("[Memory] {msg}"));
        }
        mobile_perf.set_free_status(msg);
    }

    /// Reads the live text, UTF-16 selection, and password flag from Ruffle's focused `EditText`.
    fn inspect_focused_flash_field(player: &mut Player) -> Option<FocusedGameField> {
        player.mutate_with_update_context(|context| {
            let field = context.focus_tracker.get_as_edit_text()?;
            if !field.is_editable() {
                return None;
            }
            let text = field.text();
            let (start, end) = field
                .selection()
                .map_or((text.len(), text.len()), |s| (s.start(), s.end()));
            Some(FocusedGameField {
                contents: GameFieldContents {
                    text: text.to_utf8_lossy().into_owned(),
                    start,
                    end,
                },
                password: field.is_password(),
            })
        })
    }

    fn build_tab_player<
        R: ruffle_render::backend::RenderBackend + 'static,
        N: ruffle_core::backend::navigator::NavigatorBackend + 'static,
    >(
        app: &AndroidApp,
        renderer: R,
        navigator: N,
        shared_objects_dir: PathBuf,
        bot: &Arc<Bot>,
        quality: StageQuality,
    ) -> Arc<Mutex<Player>> {
        let mut builder = PlayerBuilder::new()
            .with_renderer(renderer)
            .with_navigator(navigator)
            .with_storage(Box::new(DiskStorageBackend::new(shared_objects_dir)))
            .with_ui(AndroidUiBackend::new(app.clone()))
            .with_external_interface(Box::new(GrimliteExternalInterface::new(bot.clone())))
            .with_letterbox(ruffle_core::config::Letterbox::On)
            .with_quality(quality)
            .with_max_execution_duration(Duration::MAX)
            .with_load_behavior(LoadBehavior::Streaming)
            .with_autoplay(true);
        match crate::audio::AndroidAudioBackend::new() {
            Ok(audio) => {
                builder = builder.with_audio(audio);
            }
            Err(err) => {
                log::error!(
                    "Failed to initialize Android AAudio backend ({err:?}); falling back to silent audio"
                );
            }
        }
        builder.build()
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_tab(
        app: &AndroidApp,
        data_dir: &Path,
        mobile_perf: Arc<MobilePerfState>,
        tab_id: u64,
        descriptors: Arc<Descriptors>,
        blit: Arc<GpuBlit>,
        surface_format: wgpu::TextureFormat,
        use_software_cpu: bool,
        swf_url: &Url,
        engine_tx: mpsc::Sender<EngineMsg>,
        win_w: u32,
        win_h: u32,
        ppp: f32,
        rail_collapsed: bool,
    ) -> AndroidTab {
        let bot = Bot::new();
        let max_h = mobile_perf.render_preset().max_render_height();
        let (_, _, _, drawn_w, drawn_h, render_scale) =
            compute_game_layout(win_w, win_h, ppp, rail_collapsed, max_h);
        let quality = stage_quality_for_mobile(mobile_perf.vector_quality());

        let content = PlayingContent::DirectFile(ContentDescriptor {
            url: swf_url.clone(),
            root_content_path: None,
        });
        let raw_nav = ExternalNavigatorBackend::new(
            swf_url.clone(),
            None,
            None,
            LocalExecutor {
                tab_id,
                tx: engine_tx.clone(),
            },
            None,
            false,
            HashSet::new(),
            SocketMode::Allow,
            Rc::new(content),
            NoDialogs,
        )
        .with_http_cache(grimlite_frontend::shared_http_cache(
            &data_dir.join("cache").join("gamefiles"),
        ));
        let navigator = CaptureNavigator::new(raw_nav, Some(bot.capture.clone()));

        let shared_objects_dir = data_dir.join("SharedObjects").join(format!("tab_{tab_id}"));
        let player = if use_software_cpu {
            let target = AndroidSoftwareTarget::new(descriptors, blit, drawn_w, drawn_h);
            let dims = ViewportDimensions {
                width: drawn_w,
                height: drawn_h,
                scale_factor: f64::from(ppp) * render_scale,
            };
            let renderer = ruffle_render_software::SoftwareRenderBackend::new_with_config(
                target,
                dims,
                mobile_software_threads(),
                ANDROID_STRIP_CACHE_BYTES,
            );
            build_tab_player(app, renderer, navigator, shared_objects_dir, &bot, quality)
        } else {
            let target = GpuTextureTarget::new_with_format(
                blit,
                &descriptors.device,
                drawn_w,
                drawn_h,
                surface_format,
            );
            let renderer = WgpuRenderBackend::new(descriptors, target)
                .expect("Android WgpuRenderBackend<GpuTextureTarget>");
            if ruffle_render_wgpu::render_thread::enabled() {
                build_tab_player(
                    app,
                    ruffle_render_wgpu::render_thread::ThreadedBackend::new(renderer),
                    navigator,
                    shared_objects_dir,
                    &bot,
                    quality,
                )
            } else {
                build_tab_player(app, renderer, navigator, shared_objects_dir, &bot, quality)
            }
        };

        let flash_tx = engine_tx;
        let host = Arc::new(RuffleFlashHost::new(
            std::thread::current().id(),
            move |req| {
                flash_tx
                    .send(EngineMsg::FlashCall(tab_id, req))
                    .map_err(|_| "android engine closed".to_string())
            },
        ));
        bot.set_host(host);

        let segments = Mutex::new(Vec::new());
        {
            let mut p = TabPlayerGuard::lock(&player, &segments);
            p.set_viewport_dimensions(ViewportDimensions {
                width: drawn_w,
                height: drawn_h,
                scale_factor: f64::from(ppp) * render_scale,
            });
            p.fetch_root_movie(swf_url.to_string(), vec![], Box::new(|_| {}));
        }

        let mut ui = build_android_grimlite_ui(app, tab_id, bot.clone(), mobile_perf);
        ui.set_mobile_left_inset(safe_left_dp(ppp));
        AndroidTab {
            id: tab_id,
            bot,
            player,
            segments,
            ui,
            bg_accum_ms: 0.0,
            was_logged_in: false,
            was_bot_running: false,
            last_username: String::new(),
            last_bot_name: String::new(),
            suppress_next_bot_stop_alert: false,
        }
    }

    fn build_android_grimlite_ui(
        app: &AndroidApp,
        tab_id: u64,
        bot: Arc<Bot>,
        mobile_perf: Arc<MobilePerfState>,
    ) -> GrimliteUi {
        let app_gbot_pick = app.clone();
        let pick_gbot: grimlite_egui::bot_managers::FileDialogFn = Box::new(move || {
            jni_open_document(
                &app_gbot_pick,
                tab_id,
                DOC_PICK_GBOT,
                "application/json\napplication/octet-stream\ntext/plain\n*/*",
            );
            None
        });

        let app_gbot_save = app.clone();
        let bot_gbot_save = bot.clone();
        let save_gbot: grimlite_egui::bot_managers::FileDialogFn = Box::new(move || {
            let cfg = bot_gbot_save.runner.config();
            if let Ok(json) = cfg.to_gbot_json() {
                jni_save_document(
                    &app_gbot_save,
                    tab_id,
                    DOC_SAVE_GBOT,
                    "application/x-gbot",
                    "bot.gbot",
                    &json,
                );
            }
            None
        });

        let app_maid_pick = app.clone();
        let pick_maid: grimlite_egui::bot_managers::FileDialogFn = Box::new(move || {
            jni_open_document(
                &app_maid_pick,
                tab_id,
                DOC_PICK_MAID_JSON,
                "application/json\ntext/plain\n*/*",
            );
            None
        });

        let app_maid_save = app.clone();
        let bot_maid_save = bot.clone();
        let save_maid: grimlite_egui::bot_managers::FileDialogFn = Box::new(move || {
            let cfg = bot_maid_save.maid.config();
            if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                jni_save_document(
                    &app_maid_save,
                    tab_id,
                    DOC_SAVE_MAID_JSON,
                    "application/json",
                    "maid.json",
                    &json,
                );
            }
            None
        });

        let app_img_pick = app.clone();
        let pick_img: grimlite_egui::bot_managers::FileDialogFn = Box::new(move || {
            jni_open_document(
                &app_img_pick,
                tab_id,
                DOC_PICK_LAG_IMAGE,
                "image/png\nimage/jpeg\nimage/webp",
            );
            None
        });

        let app_plugin_pick = app.clone();
        let pick_plugin: grimlite_egui::bot_managers::FileDialogFn = Box::new(move || {
            jni_open_document(
                &app_plugin_pick,
                tab_id,
                DOC_PICK_PLUGIN,
                "text/x-lua\ntext/plain\napplication/octet-stream\n*/*",
            );
            None
        });

        let app_bots_folder = app.clone();
        let pick_bots_folder: grimlite_egui::bot_managers::FileDialogFn = Box::new(move || {
            jni_open_document_tree(&app_bots_folder, tab_id, DOC_PICK_BOTS_FOLDER);
            None
        });

        GrimliteUi::new(bot, Some(pick_gbot), Some(save_gbot))
            .with_maid_dialogs(Some(pick_maid), Some(save_maid))
            .with_image_dialog(Some(pick_img))
            .with_plugin_dialog(Some(pick_plugin))
            .with_bots_folder_dialog(Some(pick_bots_folder))
            .with_mobile_perf(mobile_perf)
    }

    fn jni_open_document_tree(app: &AndroidApp, tab_id: u64, kind: i32) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            env.call_method(
                &*activity,
                jni::jni_str!("openDocumentTree"),
                jni::jni_sig!("(JI)V"),
                &[
                    jni::objects::JValue::Long(tab_id as i64),
                    jni::objects::JValue::Int(kind),
                ],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI openDocumentTree call failed: {e}");
        }
    }

    fn jni_open_document(app: &AndroidApp, tab_id: u64, kind: i32, mime_types: &str) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let jtypes = jni::objects::JString::from_str(env, mime_types)?;
            env.call_method(
                &*activity,
                jni::jni_str!("openDocument"),
                jni::jni_sig!("(JILjava/lang/String;)V"),
                &[
                    jni::objects::JValue::Long(tab_id as i64),
                    jni::objects::JValue::Int(kind),
                    jni::objects::JValue::Object(&jtypes),
                ],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI openDocument call failed: {e}");
        }
    }

    fn jni_save_document(
        app: &AndroidApp,
        tab_id: u64,
        kind: i32,
        mime_type: &str,
        file_name: &str,
        content: &str,
    ) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let jmime = jni::objects::JString::from_str(env, mime_type)?;
            let jname = jni::objects::JString::from_str(env, file_name)?;
            let jcontent = jni::objects::JString::from_str(env, content)?;
            env.call_method(
                &*activity,
                jni::jni_str!("saveDocument"),
                jni::jni_sig!("(JILjava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
                &[
                    jni::objects::JValue::Long(tab_id as i64),
                    jni::objects::JValue::Int(kind),
                    jni::objects::JValue::Object(&jmime),
                    jni::objects::JValue::Object(&jname),
                    jni::objects::JValue::Object(&jcontent),
                ],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI saveDocument call failed: {e}");
        }
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct ServiceNotificationState {
        active: bool,
        has_bots: bool,
        title: String,
        text: String,
    }

    fn jni_update_bot_service(
        app: &AndroidApp,
        active: bool,
        has_bots: bool,
        title: &str,
        text: &str,
    ) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let jtitle = jni::objects::JString::from_str(env, title)?;
            let jtext = jni::objects::JString::from_str(env, text)?;
            env.call_method(
                &*activity,
                jni::jni_str!("updateBotService"),
                jni::jni_sig!("(ZZLjava/lang/String;Ljava/lang/String;)V"),
                &[
                    jni::objects::JValue::Bool(active),
                    jni::objects::JValue::Bool(has_bots),
                    jni::objects::JValue::Object(&jtitle),
                    jni::objects::JValue::Object(&jtext),
                ],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI updateBotService call failed: {e}");
        }
    }

    fn jni_call_string_method(
        app: &AndroidApp,
        method: &jni::strings::JNIStr,
        label: &str,
        arg: &str,
    ) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let jarg = jni::objects::JString::from_str(env, arg)?;
            env.call_method(
                &*activity,
                method,
                jni::jni_sig!("(Ljava/lang/String;)V"),
                &[jni::objects::JValue::Object(&jarg)],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI {label} call failed: {e}");
        }
    }

    fn jni_open_url(app: &AndroidApp, url: &str) {
        jni_call_string_method(app, jni::jni_str!("openUrl"), "openUrl", url);
    }

    fn jni_copy_text(app: &AndroidApp, text: &str) {
        jni_call_string_method(app, jni::jni_str!("copyText"), "copyText", text);
    }

    fn jni_install_apk(app: &AndroidApp, apk_path: &str) {
        jni_call_string_method(app, jni::jni_str!("installApk"), "installApk", apk_path);
    }

    fn jni_read_clipboard(app: &AndroidApp) -> String {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<String> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let val = env.call_method(
                &*activity,
                jni::jni_str!("readClipboardText"),
                jni::jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            let obj = val.l()?;
            if obj.is_null() {
                return Ok(String::new());
            }
            let jstr = unsafe { jni::objects::JString::from_raw(env, obj.into_raw()) };
            jstr.try_to_string(env)
        });
        match res {
            Ok(s) => s,
            Err(e) => {
                log::warn!("JNI readClipboardText call failed: {e}");
                String::new()
            }
        }
    }

    fn jni_haptic_tap(app: &AndroidApp) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            env.call_method(
                &*activity,
                jni::jni_str!("performHapticTap"),
                jni::jni_sig!("()V"),
                &[],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI performHapticTap call failed: {e}");
        }
    }

    fn jni_restart_app(app: &AndroidApp) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            env.call_method(
                &*activity,
                jni::jni_str!("restartApp"),
                jni::jni_sig!("()V"),
                &[],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI restartApp call failed: {e}");
        }
    }

    fn jni_post_alert(app: &AndroidApp, title: &str, text: &str) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let jtitle = jni::objects::JString::from_str(env, title)?;
            let jtext = jni::objects::JString::from_str(env, text)?;
            env.call_method(
                &*activity,
                jni::jni_str!("postAlertNotification"),
                jni::jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                &[
                    jni::objects::JValue::Object(&jtitle),
                    jni::objects::JValue::Object(&jtext),
                ],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("JNI postAlertNotification call failed: {e}");
        }
    }

    fn poll_and_dispatch_alerts(
        app: &AndroidApp,
        tabs: &mut [AndroidTab],
        paused: bool,
        mobile_perf: &MobilePerfState,
    ) {
        let qol = mobile_perf.qol_settings();
        for tab in tabs.iter_mut() {
            let (logged_in, username) = tab
                .bot
                .read_player(|snap| (snap.logged_in, snap.username.clone()));
            let bot_running = tab.bot.runner.is_running();

            if logged_in && !username.trim().is_empty() {
                tab.last_username = username;
            }
            if bot_running {
                let loaded = tab.bot.runner.loaded_name();
                if !loaded.trim().is_empty() {
                    tab.last_bot_name = loaded;
                }
            }

            let who = if !tab.last_username.trim().is_empty() {
                tab.last_username.clone()
            } else {
                format!("Account #{}", tab.id)
            };

            for alert in tab.bot.drain_alerts() {
                match alert.kind {
                    BotAlertKind::StaffDetected if qol.alert_staff_detected => {
                        jni_post_alert(app, &alert.title, &alert.body);
                    }
                    BotAlertKind::Whisper if paused && qol.alert_whisper => {
                        jni_post_alert(app, &alert.title, &alert.body);
                    }
                    BotAlertKind::WhitelistDrop if paused && qol.alert_whitelist_drop => {
                        jni_post_alert(app, &format!("Drop · {who}"), &alert.body);
                    }
                    _ => {}
                }
            }

            if tab.was_logged_in && !logged_in && paused && qol.alert_disconnect {
                jni_post_alert(
                    app,
                    "Disconnected",
                    &format!("{who} disconnected from the game server."),
                );
            }

            if tab.was_bot_running && !bot_running {
                if tab.suppress_next_bot_stop_alert {
                    tab.suppress_next_bot_stop_alert = false;
                } else if paused && qol.alert_bot_stopped {
                    let bot_label = if tab.last_bot_name.trim().is_empty() {
                        "Bot"
                    } else {
                        tab.last_bot_name.as_str()
                    };
                    jni_post_alert(app, "Bot Stopped", &format!("{who} · {bot_label} stopped."));
                }
            }

            tab.was_logged_in = logged_in;
            tab.was_bot_running = bot_running;
        }
    }

    fn import_shared_file_into_active_tab(
        tabs: &mut [AndroidTab],
        active_idx: usize,
        path: &Path,
        ui_dirty: &mut bool,
    ) {
        if let Some(tab) = tabs.get_mut(active_idx) {
            tab.ui.apply_imported_file(path);
            *ui_dirty = true;
        }
        let _ = std::fs::remove_file(path);
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }

    fn summarize_service_status(tabs: &[AndroidTab]) -> ServiceNotificationState {
        let mut botting_lines: Vec<String> = Vec::new();
        let mut connected_entries: Vec<(String, String)> = Vec::new();

        for tab in tabs {
            let bot_on = tab.bot.runner.is_running();
            let maid_on = tab.bot.maid.is_running();
            let aa_on = tab.bot.auto_attack.is_running();
            let is_botting = bot_on || maid_on || aa_on;

            let (logged_in, username, map) = tab.bot.read_player(|snap| {
                if !is_botting && !snap.logged_in {
                    return (false, String::new(), String::new());
                }
                (snap.logged_in, snap.username.clone(), snap.map.clone())
            });
            if !is_botting && !logged_in {
                continue;
            }

            let who = if logged_in && !username.trim().is_empty() {
                username
            } else {
                format!("Account #{}", tab.id)
            };

            if is_botting {
                let mut modes = Vec::new();
                if bot_on {
                    modes.push("Bot");
                }
                if maid_on {
                    modes.push("Maid");
                }
                if aa_on {
                    modes.push("Auto");
                }
                let mode_str = modes.join(" + ");
                if !map.is_empty() {
                    botting_lines.push(format!("{who} · {map} [{mode_str}]"));
                } else {
                    botting_lines.push(format!("{who} [{mode_str}]"));
                }
            } else {
                connected_entries.push((who, map));
            }
        }

        let botting_count = botting_lines.len();
        let connected_count = connected_entries.len();
        if botting_count == 0 && connected_count == 0 {
            return ServiceNotificationState::default();
        }

        let has_bots = botting_count > 0;
        let title = if botting_count == 1 {
            "Grimlite Ri — Bot Running".to_string()
        } else if botting_count > 1 {
            format!("Grimlite Ri — {botting_count} Bots Running")
        } else if connected_count == 1 {
            "Grimlite Ri — Connected".to_string()
        } else {
            format!("Grimlite Ri — {connected_count} Accounts Connected")
        };

        let mut lines = botting_lines;
        for (who, map) in connected_entries {
            if has_bots {
                if !map.is_empty() {
                    lines.push(format!("{who} · {map} [Connected]"));
                } else {
                    lines.push(format!("{who} [Connected]"));
                }
            } else if !map.is_empty() {
                lines.push(format!("{who} · {map}"));
            } else {
                lines.push(format!("{who} · Session active"));
            }
        }

        ServiceNotificationState {
            active: true,
            has_bots,
            title,
            text: lines.join("\n"),
        }
    }

    fn sync_service_notification(
        app: &AndroidApp,
        tabs: &[AndroidTab],
        last_state: &mut ServiceNotificationState,
    ) {
        let desired = summarize_service_status(tabs);
        if desired != *last_state {
            jni_update_bot_service(
                app,
                desired.active,
                desired.has_bots,
                &desired.title,
                &desired.text,
            );
            *last_state = desired;
        }
    }

    fn resize_tab_viewport(
        tab: &AndroidTab,
        win_w: u32,
        win_h: u32,
        ppp: f32,
        rail_collapsed: bool,
        max_render_height: Option<u32>,
    ) {
        let (_, _, _, drawn_w, drawn_h, render_scale) =
            compute_game_layout(win_w, win_h, ppp, rail_collapsed, max_render_height);
        let mut p = TabPlayerGuard::lock(&tab.player, &tab.segments);
        p.set_viewport_dimensions(ViewportDimensions {
            width: drawn_w,
            height: drawn_h,
            scale_factor: f64::from(ppp) * render_scale,
        });
    }

    /// Suspends visual/GPU allocations for a tab that just lost focus: enables automatic Flash
    /// Lag Killer (once logged in), flushes pooled GPU textures, and shrinks its offscreen
    /// framebuffer + MSAA/depth attachments to a tiny 16x9 placeholder until refocused.
    fn suspend_inactive_tab(tab: &AndroidTab) {
        tab.bot.set_inactive_tab(true);
        if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments) {
            p.audio_mut().pause();
            p.set_mouse_in_stage(false);
            p.handle_event(PlayerEvent::MouseLeave);
            p.handle_event(PlayerEvent::FocusLost);
            trim_tab_renderer(&mut p);
            p.set_viewport_dimensions(ViewportDimensions {
                width: 16,
                height: 9,
                scale_factor: 1.0,
            });
        }
    }

    /// Restores full-resolution rendering and the user's Lag Killer preference when a tab becomes active.
    fn activate_tab(
        tab: &AndroidTab,
        win_w: u32,
        win_h: u32,
        ppp: f32,
        rail_collapsed: bool,
        max_render_height: Option<u32>,
    ) {
        tab.bot.set_inactive_tab(false);
        resize_tab_viewport(tab, win_w, win_h, ppp, rail_collapsed, max_render_height);
        if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments) {
            p.audio_mut().play();
            p.set_mouse_in_stage(true);
            p.handle_event(PlayerEvent::FocusGained);
        }
    }

    fn init_android_tls(app: &AndroidApp) {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let activity_raw = app.activity_as_ptr() as jni::sys::jobject;
        let res: Result<(), Box<dyn std::error::Error>> = vm.attach_current_thread(|env| {
            let activity = unsafe { env.as_cast_raw::<jni::objects::JObject>(&activity_raw) }?;
            let context = env.new_local_ref(&*activity)?;
            rustls_platform_verifier::android::init_with_env(env, context)?;
            Ok(())
        });
        if let Err(e) = res {
            log::error!("Failed to initialize Android TLS verifier: {e}");
        }
    }

    fn make_raw_surface<'a>(
        instance: &wgpu::Instance,
        native_win: &ndk::native_window::NativeWindow,
    ) -> Result<wgpu::Surface<'a>, wgpu::CreateSurfaceError> {
        let raw_window_handle = wgpu::rwh::RawWindowHandle::AndroidNdk(
            wgpu::rwh::AndroidNdkWindowHandle::new(native_win.ptr().cast()),
        );
        let raw_display_handle =
            wgpu::rwh::RawDisplayHandle::Android(wgpu::rwh::AndroidDisplayHandle::new());
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(raw_display_handle),
            raw_window_handle,
        };
        unsafe { instance.create_surface_unsafe(target) }
    }

    struct MobileGpuInit {
        descriptors: Arc<Descriptors>,
        blit: Arc<GpuBlit>,
        blit_pipeline: wgpu::RenderPipeline,
        surface: wgpu::Surface<'static>,
        surface_config: wgpu::SurfaceConfiguration,
        backend_name: &'static str,
        use_software_cpu: bool,
        vk_trial_active: bool,
    }

    fn is_modern_vulkan_gpu(info: &wgpu::AdapterInfo) -> bool {
        if info.device_type == wgpu::DeviceType::Cpu {
            return false;
        }
        let lower = info.name.to_ascii_lowercase();
        let legacy_or_buggy = lower.contains("powervr")
            || lower.contains("rogue")
            || lower.contains("adreno (tm) 5")
            || lower.contains("adreno 5")
            || lower.contains("mali-t")
            || lower.contains("swiftshader")
            || lower.contains("llvmpipe");
        !legacy_or_buggy
    }

    /// Configures Ruffle's backend-specific threading switches right after GPU selection and
    /// before any `WgpuRenderBackend` / `ThreadedBackend` is instantiated.
    fn configure_backend_switches(backend: wgpu::Backend, use_software_cpu: bool) {
        let single_thread_gl = backend == wgpu::Backend::Gl || use_software_cpu;
        if single_thread_gl {
            for (var, val) in [
                ("RUFFLE_RENDER_THREAD", "0"),
                ("RUFFLE_SHAPE_UPLOADS", "0"),
                ("RUFFLE_GL_WARM_UP", "0"),
            ] {
                if std::env::var_os(var).is_none() {
                    unsafe { std::env::set_var(var, val) };
                }
            }
            log::info!(
                "Backend {:?} (cpu_2d={use_software_cpu}): keeping Ruffle draw/uploads single-threaded (zero EGL context thrashing)",
                backend
            );
        } else {
            for (var, val) in [("RUFFLE_RENDER_THREAD", "1"), ("RUFFLE_SHAPE_UPLOADS", "1")] {
                if std::env::var_os(var).is_none() {
                    unsafe { std::env::set_var(var, val) };
                }
            }
            log::info!(
                "Backend {:?}: enabling threaded Ruffle command recording & background shape uploads",
                backend
            );
        }
    }

    fn create_mobile_gpu(
        native_win: &ndk::native_window::NativeWindow,
        preferred: MobileGraphicsApi,
        data_dir: &Path,
    ) -> Option<MobileGpuInit> {
        let w = native_win.width().max(1) as u32;
        let h = native_win.height().max(1) as u32;
        let version = env!("CARGO_PKG_VERSION");
        let trial_path = data_dir.join("vk_trial.flag");
        let fallback_path = data_dir.join("vk_fallback_gl.flag");

        let mut vk_blocked_by_crash = false;
        if preferred == MobileGraphicsApi::Auto {
            if trial_path.exists() {
                log::warn!(
                    "Previous Vulkan boot trial did not complete cleanly; falling back to OpenGL ES for v{version}"
                );
                let _ = std::fs::remove_file(&trial_path);
                let _ = std::fs::write(&fallback_path, format!("{version}\n"));
                vk_blocked_by_crash = true;
            } else if std::fs::read_to_string(&fallback_path)
                .is_ok_and(|s| s.trim() == version)
            {
                vk_blocked_by_crash = true;
            }
        }

        let want_software_cpu = preferred == MobileGraphicsApi::SoftwareCpu;
        let backends = match preferred {
            MobileGraphicsApi::Vulkan => [wgpu::Backends::VULKAN, wgpu::Backends::GL],
            MobileGraphicsApi::Auto if !vk_blocked_by_crash => {
                [wgpu::Backends::VULKAN, wgpu::Backends::GL]
            }
            MobileGraphicsApi::Auto | MobileGraphicsApi::Gl | MobileGraphicsApi::SoftwareCpu => {
                [wgpu::Backends::GL, wgpu::Backends::VULKAN]
            }
        };

        for backend in backends {
            let instance = create_wgpu_instance(backend, wgpu::BackendOptions::default(), None);
            let Ok(surf) = make_raw_surface(&instance, native_win) else {
                continue;
            };
            let Ok((adapter, device, queue)) =
                futures::executor::block_on(request_adapter_and_device(
                    backend,
                    &instance,
                    Some(&surf),
                    wgpu::PowerPreference::HighPerformance,
                ))
            else {
                continue;
            };
            let info = adapter.get_info();
            // In Auto mode, skip Vulkan on legacy/PowerVR/CPU adapters so we fall through to GLES
            // (or auto-enable vello_cpu on SwiftShader/CPU adapters).
            if preferred == MobileGraphicsApi::Auto
                && backend == wgpu::Backends::VULKAN
                && !is_modern_vulkan_gpu(&info)
            {
                log::info!(
                    "Auto mode skipping Vulkan on '{}' ({:?}); falling back to OpenGL ES",
                    info.name,
                    info.device_type
                );
                continue;
            }

            let use_software_cpu = want_software_cpu
                || (preferred == MobileGraphicsApi::Auto
                    && info.device_type == wgpu::DeviceType::Cpu);
            let vk_trial_active = preferred == MobileGraphicsApi::Auto
                && info.backend == wgpu::Backend::Vulkan
                && !use_software_cpu;
            if vk_trial_active {
                let _ = std::fs::write(&trial_path, format!("{version}\n"));
            }

            configure_backend_switches(info.backend, use_software_cpu);

            let backend_name = if use_software_cpu {
                "cpu (vello)"
            } else {
                info.backend.to_str()
            };
            log::info!(
                "Graphics initialized: {} (wgpu={}) on {} ({:?}) [preference: {:?}]",
                backend_name,
                info.backend.to_str(),
                info.name,
                info.device_type,
                preferred
            );
            let caps = surf.get_capabilities(&adapter);
            let format = [
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::TextureFormat::Bgra8Unorm,
            ]
            .into_iter()
            .find(|f| caps.formats.contains(f))
            .or_else(|| caps.formats.first().copied())
            .unwrap_or(wgpu::TextureFormat::Rgba8Unorm);
            let cfg = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                color_space: wgpu::SurfaceColorSpace::Auto,
                width: w,
                height: h,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: caps
                    .alpha_modes
                    .first()
                    .copied()
                    .unwrap_or(wgpu::CompositeAlphaMode::Auto),
                view_formats: vec![],
            };
            surf.configure(&device, &cfg);
            let blit = Arc::new(GpuBlit::new(&device));
            let blit_pipeline = blit.create_pipeline(&device, format);
            let cache_dir = data_dir.join("cache");
            let desc = Arc::new(Descriptors::new_with_pipeline_cache(
                instance,
                adapter,
                device,
                queue,
                Some(&cache_dir),
            ));
            return Some(MobileGpuInit {
                descriptors: desc,
                blit,
                blit_pipeline,
                surface: surf,
                surface_config: cfg,
                backend_name,
                use_software_cpu,
                vk_trial_active,
            });
        }
        log::error!("Failed to initialize both Vulkan and OpenGL ES backends on Android");
        None
    }

    fn send_flash_backspace(p: &mut Player) {
        let key = KeyDescriptor {
            physical_key: PhysicalKey::Backspace,
            logical_key: LogicalKey::Named(NamedKey::Backspace),
            key_location: KeyLocation::Standard,
        };
        p.handle_event(PlayerEvent::KeyDown { key });
        p.handle_event(PlayerEvent::TextControl {
            code: TextControlCode::Backspace,
        });
        p.handle_event(PlayerEvent::KeyUp { key });
    }

    fn send_flash_enter(p: &mut Player) {
        let key = KeyDescriptor {
            physical_key: PhysicalKey::Enter,
            logical_key: LogicalKey::Named(NamedKey::Enter),
            key_location: KeyLocation::Standard,
        };
        p.handle_event(PlayerEvent::KeyDown { key });
        p.handle_event(PlayerEvent::TextControl {
            code: TextControlCode::Enter,
        });
        p.handle_event(PlayerEvent::KeyUp { key });
    }

    fn push_egui_touch(events: &mut Vec<egui::Event>, kind: TouchKind, pos: Pos2) {
        let phase = match kind {
            TouchKind::Down => egui::TouchPhase::Start,
            TouchKind::Move => egui::TouchPhase::Move,
            TouchKind::Up => egui::TouchPhase::End,
        };
        events.push(egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos,
            force: None,
        });
        match kind {
            TouchKind::Down => {
                events.push(egui::Event::PointerMoved(pos));
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            TouchKind::Move => {
                events.push(egui::Event::PointerMoved(pos));
            }
            TouchKind::Up => {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                events.push(egui::Event::PointerGone);
            }
        }
    }

    /// Updates `buf` in-place from `tabs` without cloning `PlayerSnapshot` or reallocating
    /// unchanged tab labels on every frame.
    fn sync_tab_descriptors(tabs: &[AndroidTab], buf: &mut Vec<TabDescriptor>) {
        buf.truncate(tabs.len());
        for (i, t) in tabs.iter().enumerate() {
            let bot_running = t.bot.runner.is_running()
                || t.bot.auto_attack.is_running()
                || t.bot.maid.is_running();
            if let Some(entry) = buf.get_mut(i) {
                let id_changed = entry.id != t.id;
                entry.id = t.id;
                entry.bot_running = bot_running;
                entry.low_resource = t.bot.options.is_low_resource_mode();
                t.bot.read_player(|snap| {
                    let prev_logged_in = entry.logged_in;
                    entry.logged_in = snap.logged_in;
                    let trimmed = snap.username.trim();
                    if snap.logged_in && !trimmed.is_empty() {
                        if entry.label != trimmed {
                            entry.label.clear();
                            entry.label.push_str(trimmed);
                        }
                    } else if id_changed || prev_logged_in || entry.label.is_empty() {
                        use std::fmt::Write as _;
                        entry.label.clear();
                        let _ = write!(&mut entry.label, "Account #{}", t.id);
                    }
                });
            } else {
                let (logged_in, label) = t.bot.read_player(|snap| {
                    let trimmed = snap.username.trim();
                    let label = if snap.logged_in && !trimmed.is_empty() {
                        trimmed.to_string()
                    } else {
                        format!("Account #{}", t.id)
                    };
                    (snap.logged_in, label)
                });
                buf.push(TabDescriptor {
                    id: t.id,
                    label,
                    logged_in,
                    bot_running,
                    low_resource: t.bot.options.is_low_resource_mode(),
                });
            }
        }
    }

    struct CachedEguiFrame {
        primitives: Arc<Vec<egui::ClippedPrimitive>>,
        size_in_pixels: [u32; 2],
        pixels_per_point: f32,
        generation: u64,
        last_built: Instant,
        last_state_hash: u64,
    }

    struct EguiCacheState {
        cached: Option<CachedEguiFrame>,
        next_gen: u64,
        uploaded_gen: Arc<AtomicU64>,
    }

    impl EguiCacheState {
        fn new() -> Self {
            Self {
                cached: None,
                next_gen: 1,
                uploaded_gen: Arc::new(AtomicU64::new(0)),
            }
        }

        fn reset_for_new_renderer(&mut self) {
            self.cached = None;
            self.uploaded_gen.store(0, Ordering::Release);
        }
    }

    fn compute_ui_state_hash(
        cfg: &wgpu::SurfaceConfiguration,
        scale_factor: f32,
        active_idx: usize,
        rail_collapsed: bool,
        mobile_perf: &MobilePerfState,
        tab_descriptors: &[TabDescriptor],
        has_staff_alert: bool,
    ) -> u64 {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        cfg.width.hash(&mut h);
        cfg.height.hash(&mut h);
        scale_factor.to_bits().hash(&mut h);
        active_idx.hash(&mut h);
        rail_collapsed.hash(&mut h);
        mobile_perf.show_fps().hash(&mut h);
        (mobile_perf.render_preset() as u8).hash(&mut h);
        (mobile_perf.vector_quality() as u8).hash(&mut h);
        mobile_perf.frame_interpolation().hash(&mut h);
        has_staff_alert.hash(&mut h);
        tab_descriptors.len().hash(&mut h);
        for d in tab_descriptors {
            d.id.hash(&mut h);
            d.label.hash(&mut h);
            d.logged_in.hash(&mut h);
            d.bot_running.hash(&mut h);
            d.low_resource.hash(&mut h);
        }
        h.finish()
    }

    /// Swapchain texture acquired ahead of `p.render()` for zero-blit direct-to-swapchain drawing.
    struct DirectSwapchainFrame {
        texture: wgpu::SurfaceTexture,
        view: wgpu::TextureView,
        consumed: Arc<AtomicBool>,
        acquire_dur: Duration,
    }

    struct Paint {
        descriptors: Arc<Descriptors>,
        surface: Arc<wgpu::Surface<'static>>,
        egui_renderer: Arc<Mutex<egui_wgpu::Renderer>>,
        blit: Arc<GpuBlit>,
        blit_pipeline: Arc<wgpu::RenderPipeline>,
        movie: Option<(wgpu::BindGroup, [f32; 4])>,
        direct_frame: Option<DirectSwapchainFrame>,
        size: (u32, u32),
        primitives: Arc<Vec<egui::ClippedPrimitive>>,
        screen: egui_wgpu::ScreenDescriptor,
        textures: egui::TexturesDelta,
        ui_gen: u64,
        uploaded_ui_gen: Arc<AtomicU64>,
        surface_lost: Arc<AtomicBool>,
        pending: PendingPaint,
        stats: Arc<AsyncPaintStats>,
        started: Instant,
    }

    impl Paint {
        fn run(mut self) {
            let device = &self.descriptors.device;
            let queue = &self.descriptors.queue;
            let mut renderer = self
                .egui_renderer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for (id, deltas) in &self.textures.set {
                for delta in deltas {
                    renderer.update_texture(device, queue, *id, delta);
                }
            }

            let (frame, view, direct_rendered, acquire_dur) =
                if let Some(direct) = self.direct_frame.take() {
                    let direct_rendered = direct.consumed.load(Ordering::Acquire);
                    (
                        direct.texture,
                        direct.view,
                        direct_rendered,
                        direct.acquire_dur,
                    )
                } else {
                    let acquire_started = Instant::now();
                    let acquired = self.surface.get_current_texture();
                    let acquire_dur = acquire_started.elapsed();
                    let frame = match acquired {
                        wgpu::CurrentSurfaceTexture::Success(frame)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
                        wgpu::CurrentSurfaceTexture::Lost
                        | wgpu::CurrentSurfaceTexture::Outdated => {
                            self.surface_lost.store(true, Ordering::Release);
                            None
                        }
                        _ => None,
                    };
                    let Some(frame) = frame else {
                        for id in &self.textures.free {
                            renderer.free_texture(id);
                        }
                        self.textures.clear();
                        return;
                    };
                    let view = frame
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    (frame, view, false, acquire_dur)
                };

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("grimlite_android_present"),
            });
            let mut cmds = if self.uploaded_ui_gen.load(Ordering::Acquire) != self.ui_gen {
                let c = renderer.update_buffers(
                    device,
                    queue,
                    &mut encoder,
                    &self.primitives,
                    &self.screen,
                );
                self.uploaded_ui_gen.store(self.ui_gen, Ordering::Release);
                c
            } else {
                Vec::new()
            };
            {
                let mut pass = encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("grimlite_android_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                // Direct-to-swapchain already rendered Flash straight into `view`;
                                // preserve it on-chip with `LoadOp::Load` and skip the blit pass.
                                load: if direct_rendered {
                                    wgpu::LoadOp::Load
                                } else {
                                    wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                                },
                                store: wgpu::StoreOp::Store,
                            },
                            depth_slice: None,
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    })
                    .forget_lifetime();

                if !direct_rendered
                    && let Some((bind_group, [x, y, width, height])) = &self.movie
                {
                    pass.set_viewport(*x, *y, *width, *height, 0.0, 1.0);
                    self.blit.draw(&self.blit_pipeline, bind_group, &mut pass);
                    pass.set_viewport(0.0, 0.0, self.size.0 as f32, self.size.1 as f32, 0.0, 1.0);
                }

                renderer.render(&mut pass, &self.primitives, &self.screen);
            }
            cmds.push(encoder.finish());
            let present_started = Instant::now();
            queue.submit(cmds);
            for id in &self.textures.free {
                renderer.free_texture(id);
            }
            self.textures.clear();
            drop(renderer);
            queue.present(frame);
            self.stats
                .record(self.started.elapsed(), acquire_dur, present_started.elapsed());
            drop(self.pending);
        }
    }

    fn resolve_movie_bind_group(
        tab: &AndroidTab,
        cached_movie: &mut Option<(u64, Option<u64>, wgpu::BindGroup)>,
    ) -> Option<wgpu::BindGroup> {
        let mut p = TabPlayerGuard::try_lock(&tab.player, &tab.segments)?;
        let state = ruffle_render_wgpu::render_thread::target_state::<GpuTextureTarget>(p.renderer());
        if let (Some(state), Some((cached_tab, Some(cached_state), bg))) =
            (state, cached_movie.as_ref())
            && *cached_tab == tab.id
            && *cached_state == state
        {
            return Some(bg.clone());
        }
        if let Some(bg) = ruffle_render_wgpu::render_thread::with_wgpu_backend::<GpuTextureTarget, _>(
            p.renderer_mut(),
            |r| r.target().bind_group.clone(),
        ) {
            let new_state =
                ruffle_render_wgpu::render_thread::target_state::<GpuTextureTarget>(p.renderer());
            *cached_movie = Some((tab.id, new_state, bg.clone()));
            return Some(bg);
        }
        if let Some(soft) = (p.renderer() as &dyn std::any::Any)
            .downcast_ref::<ruffle_render_software::SoftwareRenderBackend<AndroidSoftwareTarget>>()
        {
            return Some(soft.target().bind_group.clone());
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_screen(
        app: &AndroidApp,
        data_dir: &Path,
        swf_url: &Url,
        engine_tx: &mpsc::Sender<EngineMsg>,
        ime_reset_flag: &Arc<AtomicBool>,
        egui_ctx: &Context,
        scale_factor: f32,
        started: Instant,
        desc: &Arc<Descriptors>,
        blit: &Arc<GpuBlit>,
        blit_pipeline: &Arc<wgpu::RenderPipeline>,
        use_software_cpu: bool,
        surf: &Arc<wgpu::Surface<'static>>,
        cfg: &wgpu::SurfaceConfiguration,
        renderer: &Arc<Mutex<egui_wgpu::Renderer>>,
        pending_paints: &Arc<AtomicUsize>,
        surface_lost: &Arc<AtomicBool>,
        surface_configured: &mut bool,
        retry_configure: &mut Instant,
        cached_movie: &mut Option<(u64, Option<u64>, wgpu::BindGroup)>,
        egui_cache: &mut EguiCacheState,
        force_ui_rebuild: bool,
        direct_frame: Option<DirectSwapchainFrame>,
        tabs: &mut Vec<AndroidTab>,
        tab_descriptors: &mut Vec<TabDescriptor>,
        active_idx: &mut usize,
        next_tab_id: &mut u64,
        rail_collapsed: &mut bool,
        egui_ime_active: &mut bool,
        game_field: &mut GameField,
        pending_egui_events: &mut Vec<egui::Event>,
        ui_due: &mut Option<Instant>,
        needs_game_render: &mut bool,
        mobile_perf: &Arc<MobilePerfState>,
        perf: &mut FramePerf,
        async_stats: &Arc<AsyncPaintStats>,
    ) {
        if ruffle_render_wgpu::device_lost().is_some() {
            return;
        }
        if surface_lost.swap(false, Ordering::AcqRel) {
            *surface_configured = configure_surface(desc, surf, cfg, pending_paints);
            if !*surface_configured {
                *retry_configure = Instant::now() + Duration::from_secs(1);
                return;
            }
        }
        if !*surface_configured {
            if Instant::now() < *retry_configure {
                return;
            }
            *surface_configured = configure_surface(desc, surf, cfg, pending_paints);
            if !*surface_configured {
                *retry_configure = Instant::now() + Duration::from_secs(1);
                return;
            }
        }
        let draw_started = Instant::now();
        sync_tab_descriptors(tabs, tab_descriptors);

        let (has_open_ui, has_staff_alert) = tabs.get(*active_idx).map_or((false, false), |t| {
            (
                t.ui.has_open_window() || t.bot.options.is_low_resource_mode(),
                t.bot.anti_mod.active_alert().is_some(),
            )
        });
        let state_hash = compute_ui_state_hash(
            cfg,
            scale_factor,
            *active_idx,
            *rail_collapsed,
            mobile_perf,
            tab_descriptors,
            has_staff_alert,
        );

        let need_egui_rebuild = match &egui_cache.cached {
            None => true,
            Some(cached) => {
                force_ui_rebuild
                    || !pending_egui_events.is_empty()
                    || ui_due.is_some_and(|d| draw_started >= d)
                    || cached.last_state_hash != state_hash
                    || (has_open_ui && cached.last_built.elapsed() >= Duration::from_millis(250))
                    || (!has_open_ui
                        && mobile_perf.show_fps()
                        && cached.last_built.elapsed() >= Duration::from_millis(500))
                    || cached.last_built.elapsed() >= Duration::from_secs(1)
            }
        };

        let (primitives, screen, textures, ui_gen) = if need_egui_rebuild {
            let ui_started = draw_started;
            let prev_collapsed = *rail_collapsed;
            let mut raw_input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(
                        cfg.width as f32 / scale_factor,
                        cfg.height as f32 / scale_factor,
                    ),
                )),
                time: Some(started.elapsed().as_secs_f64()),
                events: std::mem::take(pending_egui_events),
                max_texture_side: Some(desc.limits.max_texture_dimension_2d as usize),
                ..Default::default()
            };
            if let Some(vp) = raw_input.viewports.get_mut(&egui::ViewportId::ROOT) {
                vp.native_pixels_per_point = Some(scale_factor);
            }

            let mut tab_action = TabBarAction::None;
            let active_id = tabs.get(*active_idx).map(|t| t.id).unwrap_or(0);

            // Note: NO `CentralPanel` `ui.image` here — the game texture is blitted directly onto the
            // surface via `GpuBlit` (`BlendState::REPLACE`) underneath egui's chrome & windows!
            // Flash text input uses Kotlin's native `NativeTextFieldBar` docked directly above the
            // soft keyboard (`GameField::sync`), never taking space at the top of the Flash viewport.
            let mut full_output = egui_ctx.run_ui(raw_input, |ui| {
                if let Some(tab) = tabs.get_mut(*active_idx) {
                    tab_action = tab.ui.show_mobile(
                        egui_ctx,
                        ui,
                        tab_descriptors,
                        active_id,
                        rail_collapsed,
                    );
                }
            });

            let pending_key_actions = tabs
                .get_mut(*active_idx)
                .map(|tab| tab.ui.take_pending_key_actions())
                .unwrap_or_default();
            if !pending_key_actions.is_empty() {
                if pending_key_actions.iter().any(|a| {
                    matches!(
                        a.phase,
                        grimlite_bot::keys::KeyPressPhase::Down
                            | grimlite_bot::keys::KeyPressPhase::Tap
                    )
                }) {
                    jni_haptic_tap(app);
                }
                if let Some(tab) = tabs.get(*active_idx)
                    && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                {
                    for action in pending_key_actions {
                        grimlite_frontend::ruffle_host::dispatch_virtual_key(&mut p, action);
                    }
                    *needs_game_render = true;
                }
            }

            *ui_due = full_output
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .and_then(|vp| Instant::now().checked_add(vp.repaint_delay));

            game_field.sync_egui(app, egui_ctx, &full_output.platform_output);
            *egui_ime_active = game_field.is_egui_active();

            let max_render_h = mobile_perf.render_preset().max_render_height();
            if *rail_collapsed != prev_collapsed {
                *cached_movie = None;
                if let Some(active_tab) = tabs.get(*active_idx) {
                    resize_tab_viewport(
                        active_tab,
                        cfg.width,
                        cfg.height,
                        scale_factor,
                        *rail_collapsed,
                        max_render_h,
                    );
                }
                *needs_game_render = true;
            }

            let prev_active_idx = *active_idx;
            let mut tab_switched = false;
            match tab_action {
                TabBarAction::NewTab => {
                    if let Some(old_tab) = tabs.get(prev_active_idx) {
                        suspend_inactive_tab(old_tab);
                    }
                    let tab = spawn_tab(
                        app,
                        data_dir,
                        mobile_perf.clone(),
                        *next_tab_id,
                        desc.clone(),
                        blit.clone(),
                        cfg.format,
                        use_software_cpu,
                        swf_url,
                        engine_tx.clone(),
                        cfg.width,
                        cfg.height,
                        scale_factor,
                        *rail_collapsed,
                    );
                    *next_tab_id += 1;
                    tabs.push(tab);
                    *active_idx = tabs.len() - 1;
                    *needs_game_render = true;
                    tab_switched = true;
                }
                TabBarAction::Switch(id) => {
                    if let Some(idx) = tabs.iter().position(|t| t.id == id)
                        && idx != prev_active_idx
                    {
                        if let Some(old_tab) = tabs.get(prev_active_idx) {
                            suspend_inactive_tab(old_tab);
                        }
                        *active_idx = idx;
                        *needs_game_render = true;
                        tab_switched = true;
                    }
                }
                TabBarAction::Close(id) if tabs.len() > 1 => {
                    if let Some(idx) = tabs.iter().position(|t| t.id == id) {
                        let removed = tabs.remove(idx);
                        removed.bot.stop_bot();
                        removed.bot.auto_attack.stop(removed.bot.clone());
                        removed.bot.maid.stop(&removed.bot);
                        if idx < *active_idx {
                            *active_idx -= 1;
                        } else if idx == *active_idx {
                            if *active_idx >= tabs.len() {
                                *active_idx = tabs.len() - 1;
                            }
                            *needs_game_render = true;
                            tab_switched = true;
                        }
                    }
                }
                TabBarAction::ToggleLowResource(id) => {
                    if let Some(tab) = tabs.iter().find(|t| t.id == id) {
                        let cur = tab.bot.options.is_low_resource_mode();
                        tab.bot.set_low_resource_mode(!cur);
                        if cur {
                            *needs_game_render = true;
                        }
                    }
                }
                TabBarAction::LaunchAccounts(specs) => {
                    let mut reused_active = false;
                    for spec in specs {
                        if !reused_active
                            && let Some(cur_tab) = tabs.get(*active_idx)
                            && !cur_tab.bot.is_logged_in()
                        {
                            reused_active = true;
                            cur_tab
                                .bot
                                .spawn_auto_login(spec.username, spec.password, spec.server);
                        } else {
                            if let Some(old_tab) = tabs.get(*active_idx) {
                                suspend_inactive_tab(old_tab);
                            }
                            let tab = spawn_tab(
                                app,
                                data_dir,
                                mobile_perf.clone(),
                                *next_tab_id,
                                desc.clone(),
                                blit.clone(),
                                cfg.format,
                                use_software_cpu,
                                swf_url,
                                engine_tx.clone(),
                                cfg.width,
                                cfg.height,
                                scale_factor,
                                *rail_collapsed,
                            );
                            *next_tab_id += 1;
                            tab.bot
                                .spawn_auto_login(spec.username, spec.password, spec.server);
                            tabs.push(tab);
                            *active_idx = tabs.len() - 1;
                            *needs_game_render = true;
                            tab_switched = true;
                        }
                    }
                }
                _ => {}
            }

            if tab_switched {
                *cached_movie = None;
                egui_ctx.memory_mut(|mem| {
                    if let Some(focused) = mem.focused() {
                        mem.surrender_focus(focused);
                    }
                });
                game_field.hide(app);
                *egui_ime_active = false;
                ime_reset_flag.store(true, Ordering::Release);
                if let Some(active_tab) = tabs.get(*active_idx) {
                    activate_tab(
                        active_tab,
                        cfg.width,
                        cfg.height,
                        scale_factor,
                        *rail_collapsed,
                        max_render_h,
                    );
                }

                // Re-run egui immediately for the newly active tab so `egui_ctx.layer_id_at(...)`
                // drops the previous tab's flyout/window rectangles before the next touch arrives.
                let new_active_id = tabs.get(*active_idx).map(|t| t.id).unwrap_or(0);
                sync_tab_descriptors(tabs, tab_descriptors);
                let mut switched_input = RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Pos2::ZERO,
                        egui::vec2(
                            cfg.width as f32 / scale_factor,
                            cfg.height as f32 / scale_factor,
                        ),
                    )),
                    time: Some(started.elapsed().as_secs_f64()),
                    max_texture_side: Some(desc.limits.max_texture_dimension_2d as usize),
                    ..Default::default()
                };
                if let Some(vp) = switched_input.viewports.get_mut(&egui::ViewportId::ROOT) {
                    vp.native_pixels_per_point = Some(scale_factor);
                }
                let switched_output = egui_ctx.run_ui(switched_input, |ui| {
                    if let Some(tab) = tabs.get_mut(*active_idx) {
                        let _ = tab.ui.show_mobile(
                            egui_ctx,
                            ui,
                            tab_descriptors,
                            new_active_id,
                            rail_collapsed,
                        );
                    }
                });
                full_output
                    .textures_delta
                    .append(switched_output.textures_delta);
                full_output.shapes = switched_output.shapes;
                full_output.pixels_per_point = switched_output.pixels_per_point;
                let mut prev_commands = std::mem::take(&mut full_output.platform_output.commands);
                full_output.platform_output = switched_output.platform_output;
                prev_commands.append(&mut full_output.platform_output.commands);
                full_output.platform_output.commands = prev_commands;
                full_output.viewport_output = switched_output.viewport_output;
                *ui_due = full_output
                    .viewport_output
                    .get(&egui::ViewportId::ROOT)
                    .and_then(|vp| Instant::now().checked_add(vp.repaint_delay));
            }

            for cmd in &full_output.platform_output.commands {
                match cmd {
                    egui::OutputCommand::OpenUrl(open_url) => jni_open_url(app, &open_url.url),
                    egui::OutputCommand::CopyText(text) => jni_copy_text(app, text),
                    egui::OutputCommand::CopyImage(_) => {}
                }
            }

            let clipped = Arc::new(
                egui_ctx.tessellate(full_output.shapes, full_output.pixels_per_point),
            );
            let ui_dur = ui_started.elapsed();
            perf.record_ui(ui_dur);
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: [cfg.width, cfg.height],
                pixels_per_point: scale_factor,
            };
            let ui_gen = egui_cache.next_gen;
            egui_cache.next_gen = egui_cache.next_gen.wrapping_add(1).max(1);
            let post_hash = compute_ui_state_hash(
                cfg,
                scale_factor,
                *active_idx,
                *rail_collapsed,
                mobile_perf,
                tab_descriptors,
                tabs.get(*active_idx)
                    .is_some_and(|t| t.bot.anti_mod.active_alert().is_some()),
            );
            egui_cache.cached = Some(CachedEguiFrame {
                primitives: Arc::clone(&clipped),
                size_in_pixels: [cfg.width, cfg.height],
                pixels_per_point: scale_factor,
                generation: ui_gen,
                last_built: Instant::now(),
                last_state_hash: post_hash,
            });
            (clipped, screen, full_output.textures_delta, ui_gen)
        } else {
            let cached = egui_cache.cached.as_ref().expect("cached egui frame");
            (
                Arc::clone(&cached.primitives),
                egui_wgpu::ScreenDescriptor {
                    size_in_pixels: cached.size_in_pixels,
                    pixels_per_point: cached.pixels_per_point,
                },
                egui::TexturesDelta::default(),
                cached.generation,
            )
        };

        let movie = if let Some(tab) = tabs.get_mut(*active_idx)
            && !tab.bot.options.is_low_resource_mode()
        {
            resolve_movie_bind_group(tab, cached_movie).map(|bind_group| {
                let (left_px, raw_w, raw_h, _, _, _) = compute_game_layout(
                    cfg.width,
                    cfg.height,
                    scale_factor,
                    *rail_collapsed,
                    mobile_perf.render_preset().max_render_height(),
                );
                (bind_group, [left_px, 0.0, raw_w as f32, raw_h as f32])
            })
        } else {
            None
        };

        let paint = Paint {
            descriptors: desc.clone(),
            surface: surf.clone(),
            egui_renderer: renderer.clone(),
            blit: blit.clone(),
            blit_pipeline: blit_pipeline.clone(),
            movie,
            direct_frame,
            size: (cfg.width, cfg.height),
            primitives,
            screen,
            textures,
            ui_gen,
            uploaded_ui_gen: Arc::clone(&egui_cache.uploaded_gen),
            surface_lost: surface_lost.clone(),
            pending: PendingPaint::new(pending_paints),
            stats: async_stats.clone(),
            started: draw_started,
        };
        if !use_software_cpu
            && ruffle_render_wgpu::render_thread::enabled()
            && let Some(tab) = tabs.get_mut(*active_idx)
            && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
        {
            ruffle_render_wgpu::render_thread::run_after_picture::<GpuTextureTarget>(
                p.renderer_mut(),
                Box::new(move || paint.run()),
            );
        } else {
            paint.run();
        }
    }

    fn engine_loop(
        app: AndroidApp,
        data_dir: PathBuf,
        swf_url: Url,
        engine_tx: mpsc::Sender<EngineMsg>,
        engine_rx: mpsc::Receiver<EngineMsg>,
        ime_reset_flag: Arc<AtomicBool>,
    ) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let _rt_guard = rt.enter();

        // Thread-local Ruffle-AQW + mobile VRAM settings (matching Turu's `engine` + `memory::init`):
        ruffle_core::set_show_all_apis(true);
        ruffle_core::set_forgiving_removal(true);
        ruffle_core::set_shape_wait(Some(Duration::from_millis(12)));
        ruffle_render::tessellator::set_flash_aa(true);
        ruffle_render_wgpu::set_memory_pressure(true);

        let egui_ctx = Context::default();
        grimlite_egui::theme::apply(&egui_ctx);

        let scale_factor: f32 = app
            .config()
            .density()
            .map_or(2.0, |dpi| (dpi as f32 / 160.0).clamp(1.5, 3.0));

        // Declared BEFORE `surface` so local drop order drops `surface` first, then `held_window`.
        let mut held_window: Option<ndk::native_window::NativeWindow> = None;
        let mut descriptors: Option<Arc<Descriptors>> = None;
        let mut blit: Option<Arc<GpuBlit>> = None;
        let mut blit_pipeline: Option<Arc<wgpu::RenderPipeline>> = None;
        let mut surface: Option<Arc<wgpu::Surface<'static>>> = None;
        let mut surface_config: Option<wgpu::SurfaceConfiguration> = None;
        let mut egui_renderer: Option<Arc<Mutex<egui_wgpu::Renderer>>> = None;
        let pending_paints = Arc::new(AtomicUsize::new(0));
        let surface_lost = Arc::new(AtomicBool::new(false));
        let mut surface_configured = false;
        let mut retry_configure = Instant::now();
        let mut cached_movie: Option<(u64, Option<u64>, wgpu::BindGroup)> = None;
        let mut egui_cache = EguiCacheState::new();
        let mut use_software_cpu = false;
        let mut vk_trial_active = false;
        let mut pipeline_cache_dirty = false;
        let mut presented_frames: u64 = 0;
        let mut offscreen_stale = false;

        let mut tabs: Vec<AndroidTab> = Vec::new();
        let mut tab_descriptors: Vec<TabDescriptor> = Vec::new();
        let mut active_idx: usize = 0;
        let mut next_tab_id: u64 = 1;
        let mut rail_collapsed = false;
        let mut paused = false;
        let mut paused_since: Option<Instant> = None;
        let mut auto_headless_applied = false;
        const BACKGROUND_AUTO_HEADLESS_AFTER: Duration = Duration::from_secs(60);
        let mut egui_ime_active = false;
        let mut game_field = GameField::default();
        let mut needs_game_render = true;
        let mut ui_dirty = true;
        let mut ui_due: Option<Instant> = None;
        let mut pending_egui_events: Vec<egui::Event> = Vec::new();
        let started = Instant::now();
        let free_tx = engine_tx.clone();
        let restart_tx = engine_tx.clone();
        let mobile_perf = MobilePerfState::load(
            data_dir.clone(),
            Box::new(move || {
                let _ = free_tx.send(EngineMsg::FreeMemoryNow);
            }),
            Box::new(move || {
                let _ = restart_tx.send(EngineMsg::RestartApp);
            }),
        );
        let mut last_render_preset: MobileRenderPreset = mobile_perf.render_preset();
        let mut last_vector_quality: MobileVectorQuality = mobile_perf.vector_quality();
        let mut last_interpolation = mobile_perf.frame_interpolation();
        ruffle_core::frame_interpolation::set_enabled(last_interpolation);
        let mut adpf_session = crate::adpf::AdpfSession::for_current_thread(33_333_333);

        let mut last_tick = Instant::now();
        let mut last_tick_took = Duration::ZERO;
        let mut next_tick = last_tick;
        let mut next_interp_draw: Option<Instant> = None;
        let mut last_draw = Instant::now() - Duration::from_secs(1);
        let mut last_picture = Instant::now() - Duration::from_secs(1);
        let mut smooth_draw_cost = Duration::from_millis(2);
        let mut pacing = Pacing::new();
        let mut last_refresh_mhz: u32 = 0;
        let mut last_shape_sweep = Instant::now();
        let mut last_gpu_maint = Instant::now();
        let mut last_low_mem_trim: Option<Instant> = None;
        let mut last_notif_check = Instant::now() - Duration::from_secs(2);
        let mut last_notif_state = ServiceNotificationState::default();
        let mut touch_on_ui = false;
        let mut pending_game_move: Option<(f64, f64)> = None;
        let mut perf = FramePerf::new();
        let async_stats = Arc::new(AsyncPaintStats::new());

        #[allow(clippy::too_many_arguments)]
        fn handle_msg(
            msg: EngineMsg,
            app: &AndroidApp,
            data_dir: &Path,
            swf_url: &Url,
            engine_tx: &mpsc::Sender<EngineMsg>,
            mobile_perf: &Arc<MobilePerfState>,
            egui_ctx: &Context,
            scale_factor: f32,
            rail_collapsed: bool,
            egui_ime_active: bool,
            descriptors: &mut Option<Arc<Descriptors>>,
            blit: &mut Option<Arc<GpuBlit>>,
            blit_pipeline: &mut Option<Arc<wgpu::RenderPipeline>>,
            surface: &mut Option<Arc<wgpu::Surface<'static>>>,
            surface_config: &mut Option<wgpu::SurfaceConfiguration>,
            egui_renderer: &mut Option<Arc<Mutex<egui_wgpu::Renderer>>>,
            held_window: &mut Option<ndk::native_window::NativeWindow>,
            pending_paints: &Arc<AtomicUsize>,
            surface_lost: &Arc<AtomicBool>,
            surface_configured: &mut bool,
            retry_configure: &mut Instant,
            cached_movie: &mut Option<(u64, Option<u64>, wgpu::BindGroup)>,
            egui_cache: &mut EguiCacheState,
            use_software_cpu: &mut bool,
            vk_trial_active: &mut bool,
            pipeline_cache_dirty: &mut bool,
            tabs: &mut Vec<AndroidTab>,
            active_idx: &mut usize,
            next_tab_id: &mut u64,
            paused: &mut bool,
            needs_game_render: &mut bool,
            ui_dirty: &mut bool,
            pending_egui_events: &mut Vec<egui::Event>,
            game_field: &mut GameField,
            touch_on_ui: &mut bool,
            pending_game_move: &mut Option<(f64, f64)>,
            perf: &mut FramePerf,
            last_notif_state: &mut ServiceNotificationState,
        ) -> bool {
            match msg {
                EngineMsg::Destroy => {
                    wait_for_paints(pending_paints);
                    if *pipeline_cache_dirty
                        && let Some(desc) = descriptors.as_ref()
                    {
                        desc.save_pipeline_cache();
                        *pipeline_cache_dirty = false;
                    }
                    return true;
                }
                EngineMsg::Paused(p) => {
                    *paused = p;
                    if p {
                        for tab in tabs.iter() {
                            if let Some(mut pl) =
                                TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                            {
                                pl.audio_mut().pause();
                            }
                        }
                        if *pipeline_cache_dirty
                            && let Some(desc) = descriptors.as_ref()
                        {
                            desc.save_pipeline_cache();
                            *pipeline_cache_dirty = false;
                        }
                        *pending_game_move = None;
                        game_field.hide(app);
                        sync_service_notification(app, tabs, last_notif_state);
                    } else {
                        if let Some(active_tab) = tabs.get(*active_idx)
                            && let Some(mut pl) =
                                TabPlayerGuard::try_lock(&active_tab.player, &active_tab.segments)
                        {
                            pl.audio_mut().play();
                        }
                        *needs_game_render = true;
                        *ui_dirty = true;
                    }
                }
                EngineMsg::DetachWindow(done) => {
                    *pending_game_move = None;
                    *cached_movie = None;
                    *surface_configured = false;
                    game_field.hide(app);
                    wait_for_paints(pending_paints);
                    for tab in tabs.iter() {
                        if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments) {
                            ruffle_render_wgpu::render_thread::with_wgpu_backend::<
                                GpuTextureTarget,
                                _,
                            >(p.renderer_mut(), |r| r.target().clear_direct_view());
                        }
                    }
                    *surface = None;
                    *held_window = None;
                    let _ = done.send(());
                    trim_tabs_memory(tabs, "window detached", false);
                }
                EngineMsg::InitWindow => {
                    if let Some(native_win) = app.native_window() {
                        let w = native_win.width().max(1) as u32;
                        let h = native_win.height().max(1) as u32;
                        let max_h = mobile_perf.render_preset().max_render_height();
                        if let Some(desc) = descriptors.as_ref() {
                            *cached_movie = None;
                            wait_for_paints(pending_paints);
                            *surface = None;
                            if let Ok(surf) = make_raw_surface(&desc.wgpu_instance, &native_win) {
                                if let Some(cfg) = surface_config.as_mut() {
                                    cfg.width = w;
                                    cfg.height = h;
                                    *surface_configured =
                                        configure_surface(desc, &surf, cfg, pending_paints);
                                    if !*surface_configured {
                                        *retry_configure = Instant::now() + Duration::from_secs(1);
                                    }
                                    surface_lost.store(false, Ordering::Release);
                                }
                                if let Some(active_tab) = tabs.get(*active_idx) {
                                    resize_tab_viewport(
                                        active_tab,
                                        w,
                                        h,
                                        scale_factor,
                                        rail_collapsed,
                                        max_h,
                                    );
                                }
                                *surface = Some(Arc::new(surf));
                                *held_window = Some(native_win);
                                *needs_game_render = true;
                                *ui_dirty = true;
                            }
                        } else if let Some(gpu_init) =
                            create_mobile_gpu(&native_win, mobile_perf.graphics_api(), data_dir)
                        {
                            let desc = gpu_init.descriptors;
                            let gpu_blit = gpu_init.blit;
                            let pipe = gpu_init.blit_pipeline;
                            let surf = gpu_init.surface;
                            let cfg = gpu_init.surface_config;
                            *use_software_cpu = gpu_init.use_software_cpu;
                            *vk_trial_active = gpu_init.vk_trial_active;
                            *pipeline_cache_dirty = desc.pipeline_cache.is_some();
                            mobile_perf.set_active_backend(gpu_init.backend_name);
                            let renderer = egui_wgpu::Renderer::new(
                                &desc.device,
                                cfg.format,
                                egui_wgpu::RendererOptions {
                                    msaa_samples: 1,
                                    depth_stencil_format: None,
                                    dithering: false,
                                    predictable_texture_filtering: false,
                                },
                            );
                            egui_cache.reset_for_new_renderer();
                            if tabs.is_empty() {
                                let tab = spawn_tab(
                                    app,
                                    data_dir,
                                    mobile_perf.clone(),
                                    *next_tab_id,
                                    desc.clone(),
                                    gpu_blit.clone(),
                                    cfg.format,
                                    *use_software_cpu,
                                    swf_url,
                                    engine_tx.clone(),
                                    w,
                                    h,
                                    scale_factor,
                                    rail_collapsed,
                                );
                                *next_tab_id += 1;
                                tabs.push(tab);
                                *active_idx = 0;
                                for shared_path in drain_pending_shared_files() {
                                    import_shared_file_into_active_tab(
                                        tabs,
                                        *active_idx,
                                        &shared_path,
                                        ui_dirty,
                                    );
                                }
                            }
                            *descriptors = Some(desc);
                            *blit = Some(gpu_blit);
                            *blit_pipeline = Some(Arc::new(pipe));
                            *surface = Some(Arc::new(surf));
                            *surface_config = Some(cfg);
                            *egui_renderer = Some(Arc::new(Mutex::new(renderer)));
                            *held_window = Some(native_win);
                            *surface_configured = true;
                            surface_lost.store(false, Ordering::Release);
                            *cached_movie = None;
                            *needs_game_render = true;
                            *ui_dirty = true;
                        }
                    }
                }
                EngineMsg::ResizeWindow => {
                    if let (Some(native_win), Some(desc), Some(surf), Some(cfg)) = (
                        app.native_window(),
                        descriptors.as_ref(),
                        surface.as_ref(),
                        surface_config.as_mut(),
                    ) {
                        let w = native_win.width().max(1) as u32;
                        let h = native_win.height().max(1) as u32;
                        if (w, h) != (cfg.width, cfg.height) {
                            cfg.width = w;
                            cfg.height = h;
                            *surface_configured =
                                configure_surface(desc, surf, cfg, pending_paints);
                            if !*surface_configured {
                                *retry_configure = Instant::now() + Duration::from_secs(1);
                            }
                            surface_lost.store(false, Ordering::Release);
                            *cached_movie = None;
                            let max_h = mobile_perf.render_preset().max_render_height();
                            if let Some(active_tab) = tabs.get(*active_idx) {
                                resize_tab_viewport(
                                    active_tab,
                                    w,
                                    h,
                                    scale_factor,
                                    rail_collapsed,
                                    max_h,
                                );
                            }
                            *needs_game_render = true;
                            *ui_dirty = true;
                        }
                    }
                }
                EngineMsg::Touch { kind, px, py } => {
                    let logical = Pos2::new(px / scale_factor, py / scale_factor);
                    let rail_w = if rail_collapsed {
                        0.0
                    } else {
                        tabs.get(*active_idx)
                            .map_or(MOBILE_RAIL_WIDTH, |t| t.ui.effective_mobile_rail_width())
                    };
                    let flyout_open = tabs
                        .get(*active_idx)
                        .is_some_and(|t| t.ui.has_active_flyout());
                    if matches!(kind, TouchKind::Down) {
                        *touch_on_ui = px < rail_w * scale_factor
                            || flyout_open
                            || egui_ctx
                                .layer_id_at(logical)
                                .is_some_and(|l| l.order != egui::Order::Background);
                    }
                    if *touch_on_ui || !matches!(kind, TouchKind::Move) {
                        push_egui_touch(pending_egui_events, kind, logical);
                        if *touch_on_ui {
                            *ui_dirty = true;
                        }
                    }
                    if !*touch_on_ui {
                        let (win_w, win_h) = surface_config
                            .as_ref()
                            .map_or((1920, 1080), |c| (c.width, c.height));
                        let (left_px, _, _, _, _, render_scale) = compute_game_layout(
                            win_w,
                            win_h,
                            scale_factor,
                            rail_collapsed,
                            mobile_perf.render_preset().max_render_height(),
                        );
                        let gx = f64::from((px - left_px).max(0.0)) * render_scale;
                        let gy = f64::from(py.max(0.0)) * render_scale;
                        match kind {
                            TouchKind::Move => {
                                // Coalesce 60-240 Hz touch moves: flush at most once per game tick
                                // so Ruffle does not run full display-list hit-tests per touch sample.
                                if pending_game_move.replace((gx, gy)).is_some() {
                                    perf.coalesced_moves += 1;
                                }
                            }
                            TouchKind::Down => {
                                *pending_game_move = None;
                                if let Some(tab) = tabs.get(*active_idx)
                                    && let Some(mut p) =
                                        TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                                {
                                    p.set_mouse_in_stage(true);
                                    p.handle_event(PlayerEvent::MouseMove { x: gx, y: gy });
                                    p.handle_event(PlayerEvent::MouseDown {
                                        x: gx,
                                        y: gy,
                                        button: MouseButton::Left,
                                        index: None,
                                    });
                                }
                            }
                            TouchKind::Up => {
                                let had_move = pending_game_move.take().is_some();
                                if let Some(tab) = tabs.get(*active_idx)
                                    && let Some(mut p) =
                                        TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                                {
                                    if had_move {
                                        p.handle_event(PlayerEvent::MouseMove { x: gx, y: gy });
                                    }
                                    p.handle_event(PlayerEvent::MouseUp {
                                        x: gx,
                                        y: gy,
                                        button: MouseButton::Left,
                                    });
                                }
                            }
                        }
                    }
                }
                EngineMsg::TextDelta {
                    backspaces,
                    inserted,
                } => {
                    if egui_ime_active {
                        for _ in 0..backspaces {
                            pending_egui_events.push(egui::Event::Key {
                                key: egui::Key::Backspace,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                        if !inserted.is_empty() {
                            pending_egui_events.push(egui::Event::Text(inserted));
                        }
                        *ui_dirty = true;
                    } else if let Some(tab) = tabs.get(*active_idx)
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        for _ in 0..backspaces {
                            send_flash_backspace(&mut p);
                        }
                        for ch in inserted.chars() {
                            if ch == '\n' || ch == '\r' {
                                send_flash_enter(&mut p);
                            } else {
                                p.handle_event(PlayerEvent::TextInput { codepoint: ch });
                            }
                        }
                        *needs_game_render = true;
                    }
                }
                EngineMsg::KeyBackspace => {
                    if egui_ime_active {
                        pending_egui_events.push(egui::Event::Key {
                            key: egui::Key::Backspace,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                        *ui_dirty = true;
                    } else if let Some(tab) = tabs.get(*active_idx)
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        send_flash_backspace(&mut p);
                        *needs_game_render = true;
                    }
                }
                EngineMsg::KeyEnter => {
                    if egui_ime_active {
                        pending_egui_events.push(egui::Event::Key {
                            key: egui::Key::Enter,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                        *ui_dirty = true;
                    } else if let Some(tab) = tabs.get(*active_idx)
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        send_flash_enter(&mut p);
                        *needs_game_render = true;
                    }
                }
                EngineMsg::KeyChar(ch) => {
                    if egui_ime_active {
                        pending_egui_events.push(egui::Event::Text(ch.to_string()));
                        *ui_dirty = true;
                    } else if let Some(tab) = tabs.get(*active_idx)
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        p.handle_event(PlayerEvent::TextInput { codepoint: ch });
                        *needs_game_render = true;
                    }
                }
                EngineMsg::GameFieldEdited {
                    session_id,
                    text,
                    start,
                    end,
                } => {
                    game_field.edited(
                        session_id,
                        text,
                        start,
                        end,
                        tabs.get(*active_idx),
                        pending_egui_events,
                        needs_game_render,
                        ui_dirty,
                    );
                }
                EngineMsg::GameFieldEnter(session_id) => {
                    game_field.enter(
                        app,
                        session_id,
                        tabs.get(*active_idx),
                        egui_ctx,
                        pending_egui_events,
                        needs_game_render,
                        ui_dirty,
                    );
                }
                EngineMsg::GameFieldClosed(session_id) => {
                    game_field.closed(
                        session_id,
                        tabs.get(*active_idx),
                        egui_ctx,
                        needs_game_render,
                        ui_dirty,
                    );
                }
                EngineMsg::SharedFile(path) => {
                    if tabs.is_empty() {
                        if let Ok(mut guard) =
                            PENDING_SHARED_FILES.get_or_init(|| Mutex::new(Vec::new())).lock()
                        {
                            guard.push(path);
                        }
                    } else {
                        import_shared_file_into_active_tab(tabs, *active_idx, &path, ui_dirty);
                    }
                }
                EngineMsg::SafeLeftInset(left_px) => {
                    let clamped = left_px.max(0);
                    SAFE_LEFT_PX.store(clamped, Ordering::Relaxed);
                    let left_dp = safe_left_dp(scale_factor);
                    for tab in tabs.iter_mut() {
                        tab.ui.set_mobile_left_inset(left_dp);
                    }
                    if let Some(cfg) = surface_config.as_ref() {
                        let max_h = mobile_perf.render_preset().max_render_height();
                        if let Some(active_tab) = tabs.get(*active_idx) {
                            resize_tab_viewport(
                                active_tab,
                                cfg.width,
                                cfg.height,
                                scale_factor,
                                rail_collapsed,
                                max_h,
                            );
                        }
                        *cached_movie = None;
                        *needs_game_render = true;
                    }
                    *ui_dirty = true;
                }
                EngineMsg::Task(tab_id, task) => {
                    if let Some(tab) = tabs.iter().find(|t| t.id == tab_id) {
                        let outer = ruffle_render_wgpu::segments::take_pending();
                        let saved = std::mem::take(
                            &mut *tab
                                .segments
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner()),
                        );
                        ruffle_render_wgpu::segments::restore(saved);
                        task.run();
                        *tab.segments
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                            ruffle_render_wgpu::segments::take_pending();
                        if !outer.is_empty() {
                            ruffle_render_wgpu::segments::restore(outer);
                        }
                    }
                }
                EngineMsg::FlashCall(tab_id, req) => {
                    if let Some(tab) = tabs.iter().find(|t| t.id == tab_id) {
                        let mut p = TabPlayerGuard::try_lock(&tab.player, &tab.segments);
                        answer_flash_call(p.as_deref_mut(), req);
                    } else {
                        answer_flash_call(None, req);
                    }
                }
                EngineMsg::DocumentPicked { tab_id, kind, path } => {
                    if let Some(raw_path) = path {
                        let picked = PathBuf::from(&raw_path);
                        if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                            match kind {
                                DOC_PICK_LAG_IMAGE => tab.ui.apply_picked_lag_killer_image(&picked),
                                DOC_PICK_GBOT => tab.ui.apply_picked_gbot(&picked),
                                DOC_PICK_MAID_JSON => tab.ui.apply_picked_maid_json(&picked),
                                DOC_PICK_PLUGIN => tab.ui.apply_picked_plugin(&picked),
                                DOC_PICK_BOTS_FOLDER => tab.ui.apply_picked_bots_folder(&picked),
                                _ => {}
                            }
                            *ui_dirty = true;
                        }
                        if picked.is_dir() {
                            let _ = std::fs::remove_dir_all(&picked);
                        } else {
                            let _ = std::fs::remove_file(&picked);
                            if let Some(parent) = picked.parent() {
                                let _ = std::fs::remove_dir(parent);
                            }
                        }
                    }
                }
                EngineMsg::DocumentSaved { tab_id, kind, name } => {
                    if let Some(saved_name) = name
                        && let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id)
                    {
                        match kind {
                            DOC_SAVE_GBOT => tab.ui.notify_saved_gbot(&saved_name),
                            DOC_SAVE_MAID_JSON => tab.ui.notify_saved_maid_json(&saved_name),
                            _ => {}
                        }
                        *ui_dirty = true;
                    }
                }
                EngineMsg::StopAllBots => {
                    for tab in tabs.iter_mut() {
                        tab.suppress_next_bot_stop_alert = true;
                        tab.bot.stop_bot();
                        tab.bot.auto_attack.stop(tab.bot.clone());
                        tab.bot.maid.stop(&tab.bot);
                    }
                    sync_service_notification(app, tabs, last_notif_state);
                    *ui_dirty = true;
                }
                EngineMsg::TrimMemory(level) => {
                    trim_tabs_memory(tabs, &format!("Android onTrimMemory({level})"), true);
                }
                EngineMsg::FreeMemoryNow => {
                    free_tabs_memory_now(tabs, mobile_perf);
                    *ui_dirty = true;
                }
                EngineMsg::RestartApp => {
                    log::info!("Restarting Grimlite Ri to apply newly selected Graphics API");
                    if *pipeline_cache_dirty
                        && let Some(desc) = descriptors.as_ref()
                    {
                        desc.save_pipeline_cache();
                        *pipeline_cache_dirty = false;
                    }
                    jni_restart_app(app);
                    return true;
                }
            }
            false
        }

        // Outer loop: ticks SWF ONLY when a game frame is due, while interpolated refreshes or
        // standalone UI repaints run at display cadence without triggering premature ticks.
        loop {
            while let Ok(msg) = engine_rx.try_recv() {
                if handle_msg(
                    msg,
                    &app,
                    &data_dir,
                    &swf_url,
                    &engine_tx,
                    &mobile_perf,
                    &egui_ctx,
                    scale_factor,
                    rail_collapsed,
                    egui_ime_active,
                    &mut descriptors,
                    &mut blit,
                    &mut blit_pipeline,
                    &mut surface,
                    &mut surface_config,
                    &mut egui_renderer,
                    &mut held_window,
                    &pending_paints,
                    &surface_lost,
                    &mut surface_configured,
                    &mut retry_configure,
                    &mut cached_movie,
                    &mut egui_cache,
                    &mut use_software_cpu,
                    &mut vk_trial_active,
                    &mut pipeline_cache_dirty,
                    &mut tabs,
                    &mut active_idx,
                    &mut next_tab_id,
                    &mut paused,
                    &mut needs_game_render,
                    &mut ui_dirty,
                    &mut pending_egui_events,
                    &mut game_field,
                    &mut touch_on_ui,
                    &mut pending_game_move,
                    &mut perf,
                    &mut last_notif_state,
                ) {
                    return;
                }
            }
            let now = Instant::now();
            perf.maybe_log(now, &async_stats);

            let current_interp = mobile_perf.frame_interpolation();
            if current_interp != last_interpolation {
                last_interpolation = current_interp;
                ruffle_core::frame_interpolation::set_enabled(current_interp);
                next_interp_draw = None;
                needs_game_render = true;
                ui_dirty = true;
                log::info!(
                    "Frame interpolation switched {}",
                    if current_interp { "on" } else { "off" }
                );
            }

            let mhz = REFRESH_MILLIHERTZ.load(Ordering::Relaxed);
            if mhz != last_refresh_mhz {
                last_refresh_mhz = mhz;
                if pacing.set_refresh_rate(mhz) {
                    log::info!(
                        "Display refresh rate updated to {:.1} Hz",
                        f64::from(mhz) / 1000.0
                    );
                }
            }

            // Apply live Render Scale preset changes immediately without requiring a restart.
            let current_preset = mobile_perf.render_preset();
            if current_preset != last_render_preset {
                last_render_preset = current_preset;
                if let Some(cfg) = surface_config.as_ref() {
                    let max_h = current_preset.max_render_height();
                    if let Some(active_tab) = tabs.get(active_idx) {
                        resize_tab_viewport(
                            active_tab,
                            cfg.width,
                            cfg.height,
                            scale_factor,
                            rail_collapsed,
                            max_h,
                        );
                    }
                    cached_movie = None;
                    needs_game_render = true;
                    ui_dirty = true;
                    log::info!(
                        "Render preset switched to {:?} (max height: {:?})",
                        current_preset,
                        max_h
                    );
                }
            }

            // Apply live Vector Quality changes immediately across all tabs.
            let current_quality = mobile_perf.vector_quality();
            if current_quality != last_vector_quality {
                last_vector_quality = current_quality;
                let stage_q = stage_quality_for_mobile(current_quality);
                for tab in tabs.iter() {
                    if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments) {
                        p.set_quality(stage_q);
                    }
                }
                needs_game_render = true;
                ui_dirty = true;
                log::info!("Vector quality switched to {:?}", current_quality);
            }

            // Periodic 10s GPU poll (releases finished command buffers even when idle/background)
            // + `/proc/meminfo` low-memory check.
            if now.duration_since(last_gpu_maint) >= GPU_MAINT_EVERY {
                last_gpu_maint = now;
                if ruffle_render_wgpu::device_lost().is_none()
                    && let Some(desc) = descriptors.as_ref()
                {
                    let mut polled_via_backend = false;
                    if let Some(tab) = tabs.get_mut(active_idx)
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        ruffle_render_wgpu::render_thread::with_wgpu_backend::<GpuTextureTarget, _>(
                            p.renderer_mut(),
                            |r| {
                                let _ = r.descriptors().device.poll(wgpu::PollType::Poll);
                            },
                        );
                        polled_via_backend = true;
                    }
                    if !polled_via_backend {
                        let _ = desc.device.poll(wgpu::PollType::Poll);
                    }
                }
                if let Some((available, total)) = read_meminfo()
                    && available * 100 < total * LOW_MEM_PERCENT
                    && last_low_mem_trim
                        .is_none_or(|t| now.duration_since(t) >= LOW_MEM_TRIM_EVERY)
                {
                    last_low_mem_trim = Some(now);
                    trim_tabs_memory(
                        &mut tabs,
                        &format!(
                            "low phone memory ({}/{} MB available)",
                            available >> 20,
                            total >> 20
                        ),
                        true,
                    );
                }
            }

            if now.duration_since(last_notif_check) >= Duration::from_secs(1) {
                last_notif_check = now;
                sync_service_notification(&app, &tabs, &mut last_notif_state);
                poll_and_dispatch_alerts(&app, &mut tabs, paused, &mobile_perf);
            }

            if paused {
                next_interp_draw = None;
                let since = *paused_since.get_or_insert(now);
                if !auto_headless_applied
                    && now.duration_since(since) >= BACKGROUND_AUTO_HEADLESS_AFTER
                {
                    auto_headless_applied = true;
                    let mut changed = false;
                    for tab in tabs.iter() {
                        if !tab.bot.options.is_low_resource_mode() {
                            tab.bot.set_low_resource_mode(true);
                            changed = true;
                        }
                    }
                    if changed {
                        trim_tabs_memory(&mut tabs, "background 60s auto-headless", true);
                        ui_dirty = true;
                    }
                }
            } else {
                paused_since = None;
                auto_headless_applied = false;
            }

            if !paused {
                let tick_due = now >= next_tick;
                let mut tick_ran_frames = 0u64;
                let mut tick_dt_ms = 0.0f64;

                if tick_due {
                    let dt = FloatDuration::from_std(now.duration_since(last_tick));
                    tick_dt_ms = dt.as_millis();
                    last_tick = now;
                    // Default wakeup when no tab exists yet (e.g., waiting on InitWindow) or active tab is busy.
                    next_tick = now + Duration::from_millis(33);

                    if now.duration_since(last_shape_sweep) >= SHAPE_SWEEP_EVERY {
                        last_shape_sweep = now;
                        let _ = ruffle_core::evict_unused_shapes(300);
                    }

                    for (idx, tab) in tabs.iter_mut().enumerate() {
                        if idx == active_idx {
                            if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                            {
                                if let Some((gx, gy)) = pending_game_move.take() {
                                    p.handle_event(PlayerEvent::MouseMove { x: gx, y: gy });
                                }
                                let before = p.frames_run();
                                let tick_started = Instant::now();
                                p.tick(dt);
                                let ran_frames = p.frames_run().saturating_sub(before);
                                let frame_dur =
                                    Duration::from_secs_f64(1.0 / p.frame_rate().max(1.0));
                                if ran_frames > 0 {
                                    let tick_took = tick_started.elapsed();
                                    last_tick_took = tick_took;
                                    perf.record_frames(ran_frames, tick_took, frame_dur);
                                    pacing.record_frame(tick_took.as_secs_f64() * 1000.0);
                                }
                                tick_ran_frames = ran_frames;
                                game_field.sync_flash(&app, &mut p, egui_ime_active);

                                // Anchor `next_tick` to `now` (START of tick), NOT post-render time,
                                // so draw handoff latency never drifts subsequent frame cadence.
                                next_tick = now + p.time_til_next_frame();
                            }
                        } else {
                            let busy = !tab.bot.is_game_loaded()
                                || tab.bot.is_auto_login_active()
                                || tab.bot.runner.is_running()
                                || tab.bot.auto_attack.is_running()
                                || tab.bot.maid.is_running();
                            let target_ms = if busy {
                                100.0
                            } else if tab.bot.is_logged_in() {
                                500.0
                            } else {
                                1000.0
                            };
                            tab.bg_accum_ms += tick_dt_ms;
                            if tab.bg_accum_ms >= target_ms {
                                let step_ms = tab.bg_accum_ms.min(target_ms);
                                tab.bg_accum_ms = 0.0;
                                if let Some(mut p) =
                                    TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                                {
                                    if p.mouse_in_stage() {
                                        p.set_mouse_in_stage(false);
                                        p.handle_event(PlayerEvent::MouseLeave);
                                    }
                                    p.tick(FloatDuration::from_millis(step_ms));
                                }
                            }
                        }
                    }
                }

                let active_info = tabs.get(active_idx).and_then(|tab| {
                    TabPlayerGuard::try_lock(&tab.player, &tab.segments).map(|p| {
                        (
                            tab.bot.options.is_low_resource_mode(),
                            p.is_playing(),
                            p.frame_rate().max(1.0),
                            p.needs_render(),
                            p.time_til_next_frame(),
                            p.time_til_next_timer(),
                        )
                    })
                });

                let can_interpolate = surface.is_some()
                    && active_info.is_some_and(|(low_resource, playing, frame_rate, _, _, _)| {
                        !low_resource
                            && playing
                            && ruffle_core::frame_interpolation::enabled()
                            && pacing.plan(now, frame_rate)
                    });

                let mut should_present = false;
                let mut skipped_this_tick = false;
                let mut rendered_picture_dur: Option<Duration> = None;
                let mut direct_frame: Option<DirectSwapchainFrame> = None;

                if can_interpolate {
                    let interp_due = needs_game_render
                        || ui_dirty
                        || next_interp_draw.is_none_or(|due| now >= due);
                    if interp_due {
                        let new_picture_due =
                            needs_game_render || offscreen_stale || pacing.new_picture_due(now);
                        if new_picture_due
                            && let Some(tab) = tabs.get(active_idx)
                            && let Some(mut p) =
                                TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                        {
                            let render_started = Instant::now();
                            p.render();
                            let took = render_started.elapsed();
                            perf.record_render(took, &mobile_perf);
                            pacing.record_draw(took.as_secs_f64() * 1000.0);
                            if let Some(us) =
                                ruffle_render_wgpu::render_thread::picture_micros::<
                                    GpuTextureTarget,
                                >(p.renderer())
                            {
                                pacing.record_thread(us as f64 / 1000.0);
                            }
                            last_picture = Instant::now();
                            needs_game_render = false;
                            offscreen_stale = false;
                            rendered_picture_dur = Some(took);
                        }
                        should_present = true;
                        next_interp_draw = Some(now + pacing.refresh_interval() / 2);
                    }
                } else {
                    next_interp_draw = None;
                    if let Some((
                        low_resource,
                        playing,
                        frame_rate,
                        needs_render,
                        til_next,
                        timer_ms,
                    )) = active_info
                        && !low_resource
                        && ((tick_ran_frames > 0 && needs_render) || needs_game_render)
                    {
                        let refresh = pacing.refresh_interval();
                        let too_soon =
                            !needs_game_render && last_picture.elapsed() < refresh.mul_f32(0.75);
                        if !too_soon {
                            let frame_dur = Duration::from_secs_f64(1.0 / frame_rate);
                            let clamped_by_timer = timer_ms.is_some_and(|ms| {
                                ms >= 0.0 && ms <= til_next.as_secs_f64() * 1000.0 + 0.5
                            });
                            let behind = playing
                                && !needs_game_render
                                && last_picture.elapsed() < MAX_DRAW_GAP
                                && if clamped_by_timer {
                                    tick_due && tick_dt_ms >= frame_dur.as_secs_f64() * 1250.0
                                } else {
                                    til_next < smooth_draw_cost
                                };
                            if behind {
                                perf.skipped_behind += 1;
                                skipped_this_tick = true;
                            } else if let (Some(surf), Some(cfg)) =
                                (surface.as_ref(), surface_config.as_ref())
                                && let Some(tab) = tabs.get(active_idx)
                                && let Some(mut p) =
                                    TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                            {
                                // Phase 4.1: zero-blit direct-to-swapchain fast path when the
                                // rail is collapsed, Native preset is active, no egui overlays are
                                // open, and the surface format is non-sRGB.
                                let direct_eligible = !use_software_cpu
                                    && surface_configured
                                    && !surface_lost.load(Ordering::Acquire)
                                    && rail_collapsed
                                    && mobile_perf.render_preset() == MobileRenderPreset::Native
                                    && !tab.ui.has_open_window()
                                    && !cfg.format.is_srgb();
                                if direct_eligible {
                                    let acquire_started = Instant::now();
                                    match surf.get_current_texture() {
                                        wgpu::CurrentSurfaceTexture::Success(frame)
                                        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                                            let acquire_dur = acquire_started.elapsed();
                                            let view = frame
                                                .texture
                                                .create_view(&wgpu::TextureViewDescriptor::default());
                                            let consumed = Arc::new(AtomicBool::new(false));
                                            let armed = ruffle_render_wgpu::render_thread::with_wgpu_backend::<GpuTextureTarget, _>(
                                                p.renderer_mut(),
                                                |r| {
                                                    let t = r.target();
                                                    if t.width() == cfg.width
                                                        && t.height() == cfg.height
                                                        && t.format() == cfg.format
                                                    {
                                                        t.set_direct_view(
                                                            view.clone(),
                                                            Arc::clone(&consumed),
                                                        );
                                                        true
                                                    } else {
                                                        false
                                                    }
                                                },
                                            )
                                            .unwrap_or(false);
                                            if armed {
                                                direct_frame = Some(DirectSwapchainFrame {
                                                    texture: frame,
                                                    view,
                                                    consumed,
                                                    acquire_dur,
                                                });
                                            }
                                        }
                                        wgpu::CurrentSurfaceTexture::Lost
                                        | wgpu::CurrentSurfaceTexture::Outdated => {
                                            surface_lost.store(true, Ordering::Release);
                                        }
                                        _ => {}
                                    }
                                }

                                let render_started = Instant::now();
                                p.render();
                                let took = render_started.elapsed();
                                perf.record_render(took, &mobile_perf);
                                pacing.record_draw(took.as_secs_f64() * 1000.0);
                                if let Some(us) =
                                    ruffle_render_wgpu::render_thread::picture_micros::<
                                        GpuTextureTarget,
                                    >(p.renderer())
                                {
                                    pacing.record_thread(us as f64 / 1000.0);
                                }
                                last_picture = Instant::now();
                                needs_game_render = false;
                                offscreen_stale = direct_frame.is_some();
                                should_present = true;
                                rendered_picture_dur = Some(took);
                            }
                        }
                    } else if (needs_game_render || ui_dirty) && surface.is_some() {
                        if offscreen_stale
                            && let Some(tab) = tabs.get(active_idx)
                            && !tab.bot.options.is_low_resource_mode()
                            && let Some(mut p) =
                                TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                        {
                            p.render();
                            offscreen_stale = false;
                        }
                        should_present = true;
                        needs_game_render = false;
                    }
                }

                if should_present
                    && let (
                        Some(desc),
                        Some(gpu_blit),
                        Some(pipe),
                        Some(surf),
                        Some(cfg),
                        Some(renderer),
                    ) = (
                        descriptors.as_ref(),
                        blit.as_ref(),
                        blit_pipeline.as_ref(),
                        surface.as_ref(),
                        surface_config.as_ref(),
                        egui_renderer.as_ref(),
                    )
                {
                    let active_before = active_idx;
                    let force_ui_rebuild = ui_dirty;
                    ui_dirty = false;
                    last_draw = Instant::now();
                    let handoff_started = last_draw;
                    draw_screen(
                        &app,
                        &data_dir,
                        &swf_url,
                        &engine_tx,
                        &ime_reset_flag,
                        &egui_ctx,
                        scale_factor,
                        started,
                        desc,
                        gpu_blit,
                        pipe,
                        use_software_cpu,
                        surf,
                        cfg,
                        renderer,
                        &pending_paints,
                        &surface_lost,
                        &mut surface_configured,
                        &mut retry_configure,
                        &mut cached_movie,
                        &mut egui_cache,
                        force_ui_rebuild,
                        direct_frame,
                        &mut tabs,
                        &mut tab_descriptors,
                        &mut active_idx,
                        &mut next_tab_id,
                        &mut rail_collapsed,
                        &mut egui_ime_active,
                        &mut game_field,
                        &mut pending_egui_events,
                        &mut ui_due,
                        &mut needs_game_render,
                        &mobile_perf,
                        &mut perf,
                        &async_stats,
                    );
                    presented_frames = presented_frames.saturating_add(1);
                    if vk_trial_active && presented_frames >= VK_TRIAL_HEALTHY_FRAMES {
                        vk_trial_active = false;
                        let _ = std::fs::remove_file(data_dir.join("vk_trial.flag"));
                        log::info!(
                            "Vulkan boot trial succeeded ({VK_TRIAL_HEALTHY_FRAMES} healthy frames)"
                        );
                    }
                    if pipeline_cache_dirty && presented_frames == PIPELINE_CACHE_SAVE_AFTER_FRAMES
                    {
                        desc.save_pipeline_cache();
                    }
                    if let Some(pic_dur) = rendered_picture_dur {
                        let cost = pic_dur + handoff_started.elapsed();
                        smooth_draw_cost = (smooth_draw_cost * 3 + cost) / 4;
                        if let Some(ref mut adpf) = adpf_session {
                            let target_ns = if can_interpolate {
                                16_666_666
                            } else {
                                active_info.map_or(33_333_333, |(_, _, fps, _, _, _)| {
                                    (1_000_000_000.0 / fps.clamp(20.0, 60.0)) as i64
                                })
                            };
                            adpf.update_target_ns(target_ns);
                            adpf.report_actual_work_ns(
                                (last_tick_took + cost).as_nanos().min(i64::MAX as u128) as i64,
                            );
                        }
                    }
                    if active_idx != active_before {
                        pending_game_move = None;
                    }
                }
                if skipped_this_tick {
                    // Don't let a standalone UI repaint fire right after a skipped game frame.
                    last_draw = Instant::now();
                }
            } else {
                // App is minimized or screen is off: zero GPU rendering, while keeping active
                // bots/Maid/AutoAttack ticking at a lean 10 FPS headless cadence (protected by
                // GrimliteService's foreground notification + PARTIAL_WAKE_LOCK).
                let dt = FloatDuration::from_std(
                    now.duration_since(last_tick).min(Duration::from_millis(250)),
                );
                last_tick = now;

                let mut any_botting = false;
                for tab in tabs.iter_mut() {
                    let bot_busy = !tab.bot.is_game_loaded()
                        || tab.bot.is_auto_login_active()
                        || tab.bot.runner.is_running()
                        || tab.bot.auto_attack.is_running()
                        || tab.bot.maid.is_running();
                    if bot_busy {
                        any_botting = true;
                        if let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments) {
                            if p.mouse_in_stage() {
                                p.set_mouse_in_stage(false);
                                p.handle_event(PlayerEvent::MouseLeave);
                            }
                            p.tick(dt);
                        }
                    } else if tab.bot.is_logged_in() {
                        tab.bg_accum_ms += dt.as_millis();
                        if tab.bg_accum_ms >= 500.0 {
                            let step_ms = tab.bg_accum_ms.min(500.0);
                            tab.bg_accum_ms = 0.0;
                            if let Some(mut p) =
                                TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                            {
                                p.tick(FloatDuration::from_millis(step_ms));
                            }
                        }
                    }
                }
                next_tick = now
                    + if any_botting {
                        Duration::from_millis(100)
                    } else {
                        Duration::from_millis(500)
                    };
            }

            // Inner loop: drains async tasks, FlashCalls, and touch/key events UNTIL the next tick
            // or interpolated draw without running premature SWF ticks.
            loop {
                let now = Instant::now();
                if now >= next_tick || next_interp_draw.is_some_and(|due| now >= due) {
                    break;
                }
                let interp_active = next_interp_draw.is_some();
                let ui_wake = if !paused && !interp_active && (ui_dirty || ui_due.is_some()) {
                    let earliest = last_draw + UI_FRAME;
                    Some(ui_due.map_or(earliest, |d| d.max(earliest)))
                } else {
                    None
                };
                let mut wake = next_tick;
                if let Some(d) = next_interp_draw {
                    wake = wake.min(d);
                }
                if let Some(u) = ui_wake {
                    wake = wake.min(u);
                }
                let wait = wake.saturating_duration_since(now);

                let prev_tabs_len = tabs.len();
                let prev_active = active_idx;

                match engine_rx.recv_timeout(wait) {
                    Ok(first) => {
                        if handle_msg(
                            first,
                            &app,
                            &data_dir,
                            &swf_url,
                            &engine_tx,
                            &mobile_perf,
                            &egui_ctx,
                            scale_factor,
                            rail_collapsed,
                            egui_ime_active,
                            &mut descriptors,
                            &mut blit,
                            &mut blit_pipeline,
                            &mut surface,
                            &mut surface_config,
                            &mut egui_renderer,
                            &mut held_window,
                            &pending_paints,
                            &surface_lost,
                            &mut surface_configured,
                            &mut retry_configure,
                            &mut cached_movie,
                            &mut egui_cache,
                            &mut use_software_cpu,
                            &mut vk_trial_active,
                            &mut pipeline_cache_dirty,
                            &mut tabs,
                            &mut active_idx,
                            &mut next_tab_id,
                            &mut paused,
                            &mut needs_game_render,
                            &mut ui_dirty,
                            &mut pending_egui_events,
                            &mut game_field,
                            &mut touch_on_ui,
                            &mut pending_game_move,
                            &mut perf,
                            &mut last_notif_state,
                        ) {
                            return;
                        }
                        while let Ok(msg) = engine_rx.try_recv() {
                            if handle_msg(
                                msg,
                                &app,
                                &data_dir,
                                &swf_url,
                                &engine_tx,
                                &mobile_perf,
                                &egui_ctx,
                                scale_factor,
                                rail_collapsed,
                                egui_ime_active,
                                &mut descriptors,
                                &mut blit,
                                &mut blit_pipeline,
                                &mut surface,
                                &mut surface_config,
                                &mut egui_renderer,
                                &mut held_window,
                                &pending_paints,
                                &surface_lost,
                                &mut surface_configured,
                                &mut retry_configure,
                                &mut cached_movie,
                                &mut egui_cache,
                                &mut use_software_cpu,
                                &mut vk_trial_active,
                                &mut pipeline_cache_dirty,
                                &mut tabs,
                                &mut active_idx,
                                &mut next_tab_id,
                                &mut paused,
                                &mut needs_game_render,
                                &mut ui_dirty,
                                &mut pending_egui_events,
                                &mut game_field,
                                &mut touch_on_ui,
                                &mut pending_game_move,
                                &mut perf,
                                &mut last_notif_state,
                            ) {
                                return;
                            }
                        }
                        if tabs.len() != prev_tabs_len
                            || active_idx != prev_active
                            || needs_game_render
                            || (interp_active && ui_dirty)
                        {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        wait_for_paints(&pending_paints);
                        return;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }

                let now = Instant::now();
                if now >= next_tick || next_interp_draw.is_some_and(|due| now >= due) {
                    break;
                }

                // Standalone UI-only draw between game frames when not interpolating (only when
                // >=16ms away from next SWF frame so it never steals the game frame's vsync slot).
                let ui_ready = next_interp_draw.is_none()
                    && (ui_dirty || ui_due.is_some_and(|d| now >= d))
                    && last_draw.elapsed() >= UI_FRAME
                    && next_tick.saturating_duration_since(now) >= Duration::from_millis(16);
                if !paused
                    && ui_ready
                    && let (
                        Some(desc),
                        Some(gpu_blit),
                        Some(pipe),
                        Some(surf),
                        Some(cfg),
                        Some(renderer),
                    ) = (
                        descriptors.as_ref(),
                        blit.as_ref(),
                        blit_pipeline.as_ref(),
                        surface.as_ref(),
                        surface_config.as_ref(),
                        egui_renderer.as_ref(),
                    )
                {
                    let active_before = active_idx;
                    let force_ui_rebuild = ui_dirty;
                    ui_dirty = false;
                    last_draw = now;
                    if offscreen_stale
                        && let Some(tab) = tabs.get(active_idx)
                        && !tab.bot.options.is_low_resource_mode()
                        && let Some(mut p) = TabPlayerGuard::try_lock(&tab.player, &tab.segments)
                    {
                        p.render();
                        offscreen_stale = false;
                    }
                    draw_screen(
                        &app,
                        &data_dir,
                        &swf_url,
                        &engine_tx,
                        &ime_reset_flag,
                        &egui_ctx,
                        scale_factor,
                        started,
                        desc,
                        gpu_blit,
                        pipe,
                        use_software_cpu,
                        surf,
                        cfg,
                        renderer,
                        &pending_paints,
                        &surface_lost,
                        &mut surface_configured,
                        &mut retry_configure,
                        &mut cached_movie,
                        &mut egui_cache,
                        force_ui_rebuild,
                        None,
                        &mut tabs,
                        &mut tab_descriptors,
                        &mut active_idx,
                        &mut next_tab_id,
                        &mut rail_collapsed,
                        &mut egui_ime_active,
                        &mut game_field,
                        &mut pending_egui_events,
                        &mut ui_due,
                        &mut needs_game_render,
                        &mobile_perf,
                        &mut perf,
                        &async_stats,
                    );
                    if active_idx != active_before {
                        pending_game_move = None;
                    }
                }
            }
        }
    }

    pub fn run(app: AndroidApp) {
        android_logger::init_once(
            android_logger::Config::default()
                .with_max_level(log::LevelFilter::Info)
                .with_tag("GrimliteRi")
                .with_filter(
                    android_logger::FilterBuilder::new()
                        .parse("warn,grimlite_android=info,grimlite_bot=info,ruffle_aqw_perf=info,ruffle_core::avm2=off,ruffle_core::stub=off,avm_trace=off,symphonia_bundle_mp3=error")
                        .build(),
                ),
        );
        let _ = rustls::crypto::ring::default_provider().install_default();
        init_android_tls(&app);

        for var in DEFAULT_ON_SWITCHES {
            if std::env::var_os(var).is_none() {
                unsafe { std::env::set_var(var, "1") };
            }
        }

        let worker_threads = std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(4);
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(worker_threads)
            .thread_name(|i| format!("grimlite-rayon-{i}"))
            .build_global();
        log::info!("Grimlite Ri Android starting ({worker_threads} Rayon worker threads)");

        let data_dir = app
            .internal_data_path()
            .unwrap_or_else(|| PathBuf::from("/data/local/tmp/grimlite-ri"));
        grimlite_bot::options::set_cache_dir(data_dir.join("cache"));
        {
            let update_app = app.clone();
            grimlite_bot::updater::set_apk_install_hook(move |apk_path| {
                let path_str = apk_path
                    .to_str()
                    .ok_or_else(|| "Invalid UTF-8 path for downloaded APK".to_string())?;
                jni_install_apk(&update_app, path_str);
                Ok(())
            });
        }
        let swf_path = ensure_host_swf(&data_dir);
        let swf_url = Url::from_file_path(&swf_path).expect("host swf file url");

        let (engine_tx, engine_rx) = mpsc::channel::<EngineMsg>();
        if let Ok(mut slot) = GLOBAL_ENGINE_TX.get_or_init(|| Mutex::new(None)).lock() {
            *slot = Some(engine_tx.clone());
        }
        let ime_reset_flag = Arc::new(AtomicBool::new(false));

        let engine_app = app.clone();
        let engine_tx_clone = engine_tx.clone();
        let engine_ime_reset = ime_reset_flag.clone();
        let engine_handle = std::thread::Builder::new()
            .name("Grimlite Engine".into())
            .stack_size(8 << 20)
            .spawn(move || {
                engine_loop(
                    engine_app,
                    data_dir,
                    swf_url,
                    engine_tx_clone,
                    engine_rx,
                    engine_ime_reset,
                )
            })
            .expect("spawn Grimlite Engine thread");

        let mut should_exit = false;
        let mut last_ime_chars: Vec<char> = Vec::new();

        while !should_exit {
            app.poll_events(None, |event| match event {
                PollEvent::Main(MainEvent::Destroy) => {
                    let _ = engine_tx.send(EngineMsg::Destroy);
                    should_exit = true;
                }
                PollEvent::Main(MainEvent::Pause | MainEvent::Stop) => {
                    let _ = engine_tx.send(EngineMsg::Paused(true));
                }
                PollEvent::Main(MainEvent::Resume { .. } | MainEvent::Start) => {
                    let _ = engine_tx.send(EngineMsg::Paused(false));
                }
                PollEvent::Main(MainEvent::InitWindow { .. }) => {
                    let _ = engine_tx.send(EngineMsg::InitWindow);
                }
                PollEvent::Main(
                    MainEvent::WindowResized { .. } | MainEvent::ContentRectChanged { .. },
                ) => {
                    let _ = engine_tx.send(EngineMsg::ResizeWindow);
                }
                PollEvent::Main(MainEvent::TerminateWindow { .. }) => {
                    let (done_tx, done_rx) = mpsc::sync_channel(1);
                    if engine_tx.send(EngineMsg::DetachWindow(done_tx)).is_ok() {
                        let _ = done_rx.recv_timeout(Duration::from_millis(250));
                    }
                }
                PollEvent::Main(MainEvent::InputAvailable) => {
                    if ime_reset_flag.swap(false, Ordering::AcqRel) {
                        last_ime_chars.clear();
                    }
                    if let Ok(mut iter) = app.input_events_iter() {
                        while iter.next(|input| match input {
                            InputEvent::MotionEvent(motion) => {
                                if let Some(pointer) = motion.pointers().next() {
                                    let kind = match motion.action() {
                                        MotionAction::Down | MotionAction::PointerDown => {
                                            Some(TouchKind::Down)
                                        }
                                        MotionAction::Move => Some(TouchKind::Move),
                                        MotionAction::Up
                                        | MotionAction::PointerUp
                                        | MotionAction::Cancel => Some(TouchKind::Up),
                                        _ => None,
                                    };
                                    if let Some(kind) = kind {
                                        let _ = engine_tx.send(EngineMsg::Touch {
                                            kind,
                                            px: pointer.x(),
                                            py: pointer.y(),
                                        });
                                    }
                                }
                                InputStatus::Handled
                            }
                            InputEvent::TextEvent(state) => {
                                if ime_reset_flag.swap(false, Ordering::AcqRel) {
                                    last_ime_chars.clear();
                                }
                                let new_chars: Vec<char> = state.text.chars().collect();
                                let common = last_ime_chars
                                    .iter()
                                    .zip(&new_chars)
                                    .take_while(|(a, b)| a == b)
                                    .count();
                                let backspaces = last_ime_chars.len().saturating_sub(common);
                                let inserted: String = new_chars[common..].iter().collect();
                                last_ime_chars = new_chars;
                                if backspaces > 0 || !inserted.is_empty() {
                                    let _ = engine_tx.send(EngineMsg::TextDelta {
                                        backspaces,
                                        inserted,
                                    });
                                }
                                InputStatus::Handled
                            }
                            InputEvent::KeyEvent(ke) => match ke.key_code() {
                                Keycode::Back
                                | Keycode::VolumeUp
                                | Keycode::VolumeDown
                                | Keycode::VolumeMute => InputStatus::Unhandled,
                                Keycode::Del => {
                                    if ke.action() == KeyAction::Down {
                                        last_ime_chars.pop();
                                        let _ = engine_tx.send(EngineMsg::KeyBackspace);
                                    }
                                    InputStatus::Handled
                                }
                                Keycode::Enter | Keycode::NumpadEnter => {
                                    if ke.action() == KeyAction::Down {
                                        last_ime_chars.clear();
                                        let _ = engine_tx.send(EngineMsg::KeyEnter);
                                    }
                                    InputStatus::Handled
                                }
                                _ => {
                                    if ke.action() == KeyAction::Down
                                        && let Ok(cmap) =
                                            app.device_key_character_map(ke.device_id())
                                        && let Ok(KeyMapChar::Unicode(ch)) =
                                            cmap.get(ke.key_code(), ke.meta_state())
                                        && !ch.is_control()
                                    {
                                        let _ = engine_tx.send(EngineMsg::KeyChar(ch));
                                    }
                                    InputStatus::Handled
                                }
                            },
                            _ => InputStatus::Unhandled,
                        }) {}
                    }
                }
                _ => {}
            });
        }

        let _ = engine_handle.join();
        if let Some(slot) = GLOBAL_ENGINE_TX.get()
            && let Ok(mut guard) = slot.lock()
        {
            *guard = None;
        }
        jni_update_bot_service(&app, false, false, "", "");
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: android_activity::AndroidApp) {
    runtime::run(app);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeOnDocumentPicked<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    tab_id: jni::sys::jlong,
    kind: jni::sys::jint,
    path: jni::objects::JString<'local>,
) {
    let resolved = unowned_env
        .with_env(|env| -> jni::errors::Result<Option<String>> {
            if path.is_null() {
                return Ok(None);
            }
            Ok(Some(path.try_to_string(env)?))
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    runtime::send_global_engine_msg(runtime::EngineMsg::DocumentPicked {
        tab_id: tab_id as u64,
        kind,
        path: resolved,
    });
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeOnDocumentSaved<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    tab_id: jni::sys::jlong,
    kind: jni::sys::jint,
    name: jni::objects::JString<'local>,
) {
    let resolved = unowned_env
        .with_env(|env| -> jni::errors::Result<Option<String>> {
            if name.is_null() {
                return Ok(None);
            }
            Ok(Some(name.try_to_string(env)?))
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    runtime::send_global_engine_msg(runtime::EngineMsg::DocumentSaved {
        tab_id: tab_id as u64,
        kind,
        name: resolved,
    });
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeStopAllBots(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
) -> jni::sys::jboolean {
    jni::sys::jboolean::from(runtime::send_global_engine_msg(
        runtime::EngineMsg::StopAllBots,
    ))
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeTrimMemory(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    level: jni::sys::jint,
) {
    runtime::send_global_engine_msg(runtime::EngineMsg::TrimMemory(level));
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeOnGameFieldEdited<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    session_id: jni::sys::jint,
    text: jni::objects::JString<'local>,
    start: jni::sys::jint,
    end: jni::sys::jint,
) {
    let resolved = unowned_env
        .with_env(|env| -> jni::errors::Result<String> {
            if text.is_null() {
                return Ok(String::new());
            }
            text.try_to_string(env)
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    runtime::send_global_engine_msg(runtime::EngineMsg::GameFieldEdited {
        session_id,
        text: resolved,
        start: start.max(0) as usize,
        end: end.max(0) as usize,
    });
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeOnGameFieldEnter(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    session_id: jni::sys::jint,
) {
    runtime::send_global_engine_msg(runtime::EngineMsg::GameFieldEnter(session_id));
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeOnGameFieldClosed(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    session_id: jni::sys::jint,
) {
    runtime::send_global_engine_msg(runtime::EngineMsg::GameFieldClosed(session_id));
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeOnSharedFile<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    path: jni::objects::JString<'local>,
) {
    let resolved = unowned_env
        .with_env(|env| -> jni::errors::Result<Option<String>> {
            if path.is_null() {
                return Ok(None);
            }
            Ok(Some(path.try_to_string(env)?))
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    if let Some(p) = resolved.filter(|s| !s.is_empty()) {
        runtime::enqueue_shared_file(std::path::PathBuf::from(p));
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeSetSafeLeftInset(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    left_px: jni::sys::jint,
) {
    runtime::SAFE_LEFT_PX.store(left_px.max(0), std::sync::atomic::Ordering::Relaxed);
    runtime::send_global_engine_msg(runtime::EngineMsg::SafeLeftInset(left_px));
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeOnUpdateInstallResult<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    success: jni::sys::jboolean,
    error_message: jni::objects::JString<'local>,
) {
    let resolved = unowned_env
        .with_env(|env| -> jni::errors::Result<Option<String>> {
            if error_message.is_null() {
                return Ok(None);
            }
            Ok(Some(error_message.try_to_string(env)?))
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    grimlite_bot::updater::report_external_install_result(success, resolved);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_grimlite_ri_MainActivity_nativeSetRefreshMillihertz(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    millihertz: jni::sys::jint,
) {
    if millihertz > 0 {
        runtime::REFRESH_MILLIHERTZ.store(
            millihertz as u32,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}
