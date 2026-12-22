use crate::backends::{
    DesktopExternalInterfaceProvider, DesktopFSCommandProvider, DesktopNavigatorInterface,
    DesktopUiBackend, PathAllowList,
};
use crate::cli::FilesystemAccessMode;
use crate::cli::GameModePreference;
use crate::custom_event::RuffleEvent;
use crate::gui::{FilePicker, MovieView, MovieViewSoftwareTarget};
use crate::preferences::GlobalPreferences;
use crate::{CALLSTACK, RENDER_INFO, SWF_INFO};
use anyhow::anyhow;
use ruffle_core::backend::navigator::{OwnedFuture, SocketMode};
use ruffle_core::config::Letterbox;
use ruffle_core::events::{GamepadButton, KeyCode};
use ruffle_core::font::DefaultFont;
use ruffle_core::{LoadBehavior, Player, PlayerBuilder, PlayerEvent};
use ruffle_frontend_utils::backends::audio::CpalAudioBackend;
use ruffle_frontend_utils::backends::navigator::{ExternalNavigatorBackend, FutureSpawner};
use ruffle_frontend_utils::bundle::source::BundleSourceError;
use ruffle_frontend_utils::bundle::{Bundle, BundleError};
use ruffle_frontend_utils::content::{ContentDescriptor, PlayingContent};
use ruffle_frontend_utils::player_options::PlayerOptions;
use ruffle_frontend_utils::recents::Recent;
use ruffle_render::backend::RenderBackend;
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::clap::PowerPreference;
use ruffle_render_wgpu::descriptors::Descriptors;
use ruffle_render_wgpu::target::RenderTarget as _;
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use grimlite_frontend::gpu::TabPlayerGuard;
use url::Url;
use winit::event_loop::EventLoopProxy;
use winit::window::Window;

/// Options used when creating a Player (& passed through to a PlayerBuilder).
/// These may be primed by command line arguments.
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub player: PlayerOptions,
    pub proxy: Option<Url>,
    pub socket_allowed: HashSet<String>,
    pub tcp_connections: Option<SocketMode>,
    pub fullscreen: bool,
    pub save_directory: PathBuf,
    pub cache_directory: PathBuf,
    pub filesystem_access_mode: FilesystemAccessMode,
    pub gamepad_button_mapping: HashMap<GamepadButton, KeyCode>,
    pub avm2_early_binding_enabled: bool,
    pub avm2_dse_enabled: bool,
}

impl From<&GlobalPreferences> for LaunchOptions {
    fn from(value: &GlobalPreferences) -> Self {
        Self {
            player: PlayerOptions {
                parameters: value.cli.parameters().collect(),
                max_execution_duration: value.cli.max_execution_duration,
                base: value.cli.base.clone(),
                quality: value.cli.quality,
                align: value.cli.align,
                force_align: if value.cli.force_align {
                    Some(true)
                } else {
                    None
                },
                scale: value.cli.scale,
                force_scale: if value.cli.force_scale {
                    Some(true)
                } else {
                    None
                },
                upgrade_to_https: if value.cli.upgrade_to_https {
                    Some(true)
                } else {
                    None
                },
                load_behavior: value.cli.load_behavior,
                letterbox: value.cli.letterbox,
                spoof_url: value.cli.spoof_url.clone(),
                referer: value.cli.referer.clone(),
                cookie: value.cli.cookie.clone(),
                player_version: value.cli.player_version,
                player_runtime: value.cli.player_runtime,
                frame_rate: value.cli.frame_rate,
                dummy_external_interface: if value.cli.dummy_external_interface {
                    Some(true)
                } else {
                    None
                },
            },
            proxy: value.cli.proxy.clone(),
            fullscreen: value.cli.fullscreen,
            save_directory: value.cli.save_directory.clone(),
            cache_directory: value.cli.cache_directory.clone(),
            filesystem_access_mode: value.cli.filesystem_access_mode,
            socket_allowed: HashSet::from_iter(value.cli.socket_allow.iter().cloned()),
            tcp_connections: value.cli.tcp_connections,
            gamepad_button_mapping: HashMap::from_iter(value.cli.gamepad_button.iter().cloned()),
            avm2_early_binding_enabled: !value.cli.disable_avm2_early_binding,
            avm2_dse_enabled: !value.cli.disable_avm2_dse,
        }
    }
}

/// Represents a current Player and any associated state with that player,
/// which may be lost when this Player is closed (dropped)
struct ActivePlayer {
    id: PlayerId,
    player: Arc<Mutex<Player>>,

    #[cfg(target_os = "linux")]
    _gamemode_session: crate::dbus::GameModeSession,
}

impl ActivePlayer {
    #[expect(clippy::too_many_arguments)]
    pub fn new(
        tab_id: u64,
        bot: Arc<grimlite_bot::Bot>,
        opt: &LaunchOptions,
        event_loop: EventLoopProxy<RuffleEvent>,
        content_descriptor: &ContentDescriptor,
        window: Arc<Window>,
        descriptors: Arc<Descriptors>,
        movie_view: MovieView,
        font_database: Rc<fontdb::Database>,
        preferences: GlobalPreferences,
        file_picker: FilePicker,
    ) -> Self {
        let player_id = PlayerId::new();
        let mut builder = PlayerBuilder::new();

        match CpalAudioBackend::new(preferences.output_device_name().as_deref()) {
            Ok(audio) => {
                builder = builder.with_audio(audio);
            }
            Err(e) => {
                tracing::error!("Unable to create audio device: {}", e);
            }
        };

        let mut content = PlayingContent::DirectFile(content_descriptor.clone());
        if content_descriptor.url.scheme() == "file"
            && let Ok(path) = content_descriptor.url.to_file_path()
        {
            match Bundle::from_path(&path) {
                Ok(bundle) => {
                    if bundle.warnings().is_empty() {
                        tracing::info!("Opening bundle at {path:?}");
                    } else {
                        // TODO: Show warnings to user (toast?)
                        tracing::warn!("Opening bundle at {path:?} with warnings");
                        for warning in bundle.warnings() {
                            tracing::warn!("{warning}");
                        }
                    }
                    content = PlayingContent::Bundle(content_descriptor.clone(), Box::new(bundle));
                }
                Err(
                    BundleError::BundleDoesntExist
                    | BundleError::InvalidSource(BundleSourceError::UnknownSource),
                ) => {
                    // Do nothing and carry on opening it as a swf - this likely isn't a bundle at all
                }
                Err(e) => {
                    // TODO: Visible popup when a bundle (or regular file) fails to open
                    tracing::error!("Couldn't open bundle at {path:?}: {e}");
                }
            }
        }

        let recent_limit = preferences.recent_limit();
        if let Err(e) = preferences.write_recents(|writer| {
            writer.push(
                Recent {
                    content_descriptor: content_descriptor.clone(),
                    name: content.name(),
                },
                recent_limit,
            )
        }) {
            tracing::warn!("Couldn't update recents: {e}");
        }

        let opt = match &content {
            PlayingContent::DirectFile(_) => Cow::Borrowed(opt),
            PlayingContent::Bundle(_, bundle) => {
                let player = opt.player.or(&bundle.information().player);

                Cow::Owned(LaunchOptions {
                    player,
                    proxy: opt.proxy.clone(),
                    socket_allowed: opt.socket_allowed.clone(),
                    tcp_connections: opt.tcp_connections,
                    fullscreen: opt.fullscreen,
                    save_directory: opt.save_directory.clone(),
                    cache_directory: opt.cache_directory.clone(),
                    filesystem_access_mode: opt.filesystem_access_mode,
                    gamepad_button_mapping: opt.gamepad_button_mapping.clone(),
                    avm2_early_binding_enabled: opt.avm2_early_binding_enabled,
                    avm2_dse_enabled: opt.avm2_dse_enabled,
                })
            }
        };

        let future_spawner = WinitExecutor {
            event_loop: event_loop.clone(),
            player_id,
        };
        let movie_url = content.initial_swf_url().clone();
        let readable_name = content.name();
        let initial_allow_list = PathAllowList::new(content_descriptor);
        let navigator = ExternalNavigatorBackend::new(
            opt.player
                .base
                .to_owned()
                .unwrap_or_else(|| movie_url.clone()),
            opt.player.referer.clone(),
            opt.player.cookie.clone(),
            future_spawner,
            opt.proxy.clone(),
            opt.player.upgrade_to_https.unwrap_or_default(),
            opt.socket_allowed.clone(),
            opt.tcp_connections.unwrap_or(SocketMode::Ask),
            Rc::new(content),
            DesktopNavigatorInterface::new(
                preferences.clone(),
                event_loop.clone(),
                initial_allow_list,
                opt.filesystem_access_mode,
            ),
        )
        .with_http_cache(grimlite_frontend::shared_http_cache(
            &opt.cache_directory.join("gamefiles"),
        ));

        if cfg!(feature = "external_video") && preferences.openh264_enabled() {
            #[cfg(feature = "external_video")]
            {
                use ruffle_video_external::{
                    backend::ExternalVideoBackend, decoder::openh264::OpenH264Codec,
                };
                let openh264 = tokio::task::block_in_place(|| {
                    OpenH264Codec::load(&opt.cache_directory.join("video"))
                });
                let backend = match openh264 {
                    Ok(codec) => ExternalVideoBackend::new_with_openh264(codec),
                    Err(e) => {
                        tracing::error!("Failed to load OpenH264: {}", e);
                        ExternalVideoBackend::new()
                    }
                };
                builder = builder.with_video(backend);
            }
        } else {
            #[cfg(feature = "software_video")]
            {
                builder =
                    builder.with_video(ruffle_video_software::backend::SoftwareVideoBackend::new());
            }
        }

        #[cfg_attr(not(target_os = "linux"), allow(unused))]
        let gamemode_enable = match preferences.gamemode_preference() {
            GameModePreference::Default => {
                preferences.graphics_power_preference() == PowerPreference::High
            }
            GameModePreference::On => {
                if cfg!(not(target_os = "linux")) {
                    tracing::warn!("Cannot enable GameMode, as it is supported only on Linux");
                }
                true
            }
            GameModePreference::Off => false,
        };

        let renderer: Box<dyn RenderBackend> = if crate::mugetsu::use_software_renderer() {
            // `vello_cpu` rasterizes exact curves with analytic AA at any scale/stretch, so
            // Lyon soft-edge skirts (`flash_aa`) are unnecessary and would otherwise multiply
            // `TessellationCache` entries and glyph re-registrations.
            ruffle_render::tessellator::set_flash_aa(false);
            ruffle_render::tessellator::set_edge_mode(ruffle_render::tessellator::EdgeMode::Off);
            let dims = ruffle_render::backend::ViewportDimensions {
                width: movie_view.width(),
                height: movie_view.height(),
                scale_factor: window.scale_factor(),
            };
            let target = MovieViewSoftwareTarget::new(movie_view, descriptors);
            let renderer = ruffle_render_software::SoftwareRenderBackend::new(target, dims);
            RENDER_INFO.with(|i| *i.borrow_mut() = Some(renderer.debug_info().to_string()));
            Box::new(renderer)
        } else {
            let renderer = WgpuRenderBackend::new(descriptors, movie_view)
                .map_err(|e| anyhow!(e.to_string()))
                .expect("Couldn't create wgpu rendering backend");
            RENDER_INFO.with(|i| *i.borrow_mut() = Some(renderer.debug_info().to_string()));
            // AQW build: with the render thread on, pictures are recorded there (see
            // `ruffle_render_wgpu::render_thread`).
            if ruffle_render_wgpu::render_thread::enabled() {
                Box::new(ruffle_render_wgpu::render_thread::ThreadedBackend::new(
                    renderer,
                ))
            } else {
                Box::new(renderer)
            }
        };

        if opt.player.dummy_external_interface.unwrap_or_default() {
            builder = builder.with_external_interface(Box::new(DesktopExternalInterfaceProvider {
                spoof_url: opt.player.spoof_url.clone(),
            }));
        } else {
            // Grimlite Ri: connect host SWF ExternalInterface to our Rust bot engine.
            builder = builder.with_external_interface(Box::new(
                grimlite_frontend::external::GrimliteExternalInterface::new(bot.clone()),
            ));
        }

        if !opt.gamepad_button_mapping.is_empty() {
            builder = builder.with_gamepad_button_mapping(opt.gamepad_button_mapping.clone());
        }

        let (notification_sender, notification_recv) = async_channel::unbounded();

        let event_loop2 = event_loop.clone();
        tokio::spawn(async move {
            while let Ok(notification) = notification_recv.recv().await {
                let event = RuffleEvent::PlayerNotification(notification);
                match event_loop2.send_event(event) {
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
        });

        let navigator = grimlite_frontend::capture::CaptureNavigator::new(
            navigator,
            Some(bot.capture.clone()),
        );

        builder = builder
            .with_navigator(navigator)
            .with_boxed_renderer(renderer)
            .with_storage(preferences.storage_backend().create_backend(&opt))
            .with_notification_sender(notification_sender)
            .with_fs_commands(Box::new(DesktopFSCommandProvider {
                event_loop: event_loop.clone(),
            }))
            .with_ui(
                DesktopUiBackend::new(
                    window.clone(),
                    event_loop.clone(),
                    font_database,
                    preferences,
                    file_picker,
                )
                .expect("Couldn't create ui backend"),
            )
            .with_autoplay(true)
            .with_letterbox(opt.player.letterbox.unwrap_or(Letterbox::On))
            .with_max_execution_duration(opt.player.max_execution_duration.unwrap_or(Duration::MAX))
            .with_quality(
                opt.player
                    .quality
                    .unwrap_or_else(crate::mugetsu::default_stage_quality),
            )
            .with_align(
                opt.player.align.unwrap_or_default(),
                opt.player.force_align.unwrap_or_default(),
            )
            .with_scale_mode(
                opt.player.scale.unwrap_or_default(),
                opt.player.force_scale.unwrap_or_default(),
            )
            .with_fullscreen(opt.fullscreen)
            .with_load_behavior(opt.player.load_behavior.unwrap_or(LoadBehavior::Streaming))
            .with_spoofed_url(opt.player.spoof_url.clone().map(|url| url.to_string()))
            .with_page_url(opt.player.spoof_url.clone().map(|url| url.to_string()))
            .with_player_version(opt.player.player_version)
            .with_player_runtime(opt.player.player_runtime.unwrap_or_default())
            .with_frame_rate(opt.player.frame_rate)
            .with_avm2_early_binding_enabled(opt.avm2_early_binding_enabled)
            .with_avm2_dse_enabled(opt.avm2_dse_enabled);
        let player = builder.build();

        // Grimlite Ri: connect Rust -> Flash marshalling onto this engine thread for this tab.
        let dispatch_loop = event_loop.clone();
        let flash_host = Arc::new(grimlite_frontend::ruffle_host::RuffleFlashHost::new(
            std::thread::current().id(),
            move |req| {
                dispatch_loop
                    .send_event(RuffleEvent::GrimliteFlashCall(tab_id, req))
                    .map_err(|_| "event loop closed".to_string())
            },
        ));
        bot.set_host(flash_host);

        window.set_title("Grimlite Ri");

        SWF_INFO.with(|i| *i.borrow_mut() = Some(readable_name));

        let on_metadata = move |swf_header: &ruffle_core::swf::HeaderExt| {
            let _ = event_loop.send_event(RuffleEvent::OnMetadata(swf_header.clone()));
        };

        {
            let mut player_lock = player.lock().expect("Player lock must be available");
            CALLSTACK.with(|callstack| {
                *callstack.borrow_mut() = Some(player_lock.callstack());
            });
            player_lock.fetch_root_movie(
                movie_url.to_string(),
                opt.player.parameters.to_owned(),
                Box::new(on_metadata),
            );

            player_lock.set_default_font(
                DefaultFont::Serif,
                vec![
                    "Times New Roman".into(),
                    "Tinos".into(),
                    "Liberation Serif".into(),
                    "DejaVu Serif".into(),
                ],
            );
            player_lock.set_default_font(
                DefaultFont::Sans,
                vec![
                    "Arial".into(),
                    "Arimo".into(),
                    "Liberation Sans".into(),
                    "DejaVu Sans".into(),
                ],
            );
            player_lock.set_default_font(
                DefaultFont::Typewriter,
                vec![
                    "Courier New".into(),
                    "Cousine".into(),
                    "Liberation Mono".into(),
                    "DejaVu Sans Mono".into(),
                ],
            );
            player_lock.set_default_font(
                DefaultFont::JapaneseGothic,
                vec![
                    "ヒラギノ角ゴ Pro W3".into(), // Mac with Japanese environment
                    "MS UI Gothic".into(),        // Windows
                    "Noto Sans CJK JP".into(),    // Linux
                    "Arial Unicode MS".into(),    // Mac fallback
                ],
            );
            player_lock.set_default_font(
                DefaultFont::JapaneseGothicMono,
                vec![
                    "Osaka－等幅".into(),      // Mac with Japanese environment
                    "MS Gothic".into(),        // Windows
                    "Noto Sans CJK JP".into(), // Linux
                    "Arial Unicode MS".into(), // Mac fallback
                ],
            );
            player_lock.set_default_font(
                DefaultFont::JapaneseMincho,
                vec![
                    "ヒラギノ明朝 Pro W3".into(), // Mac with Japanese environment
                    "MS PMincho".into(),          // Windows
                    "Noto Sans CJK JP".into(),    // Linux
                    "Arial Unicode MS".into(),    // Mac fallback
                ],
            );
        }

        Self {
            id: player_id,
            player,
            #[cfg(target_os = "linux")]
            _gamemode_session: crate::dbus::GameModeSession::new(gamemode_enable),
        }
    }
}

struct TabSession {
    tab_id: u64,
    bot: Arc<grimlite_bot::Bot>,
    active: ActivePlayer,
    segments: Mutex<Vec<wgpu::CommandEncoder>>,
    saved_volume: Cell<Option<f32>>,
    bg_accum_ms: Cell<f64>,
}

/// Owner of one or more Ruffle Players (one per account tab),
/// responsible for creating, switching, ticking background tabs, and destroying sessions.
pub struct PlayerController {
    tabs: Vec<TabSession>,
    active_index: usize,
    bg_cursor: Cell<usize>,
    next_tab_id: u64,
    last_opt: Option<LaunchOptions>,
    last_content: Option<ContentDescriptor>,
    cursor_in_window: Cell<bool>,
    window_focused: Cell<bool>,
    event_loop: EventLoopProxy<RuffleEvent>,
    window: Arc<Window>,
    descriptors: Arc<Descriptors>,
    font_database: Rc<fontdb::Database>,
    preferences: GlobalPreferences,
    file_picker: FilePicker,
}

impl PlayerController {
    pub fn new(
        event_loop: EventLoopProxy<RuffleEvent>,
        window: Arc<Window>,
        descriptors: Arc<Descriptors>,
        font_database: fontdb::Database,
        preferences: GlobalPreferences,
        file_picker: FilePicker,
    ) -> Self {
        Self {
            tabs: Vec::new(),
            active_index: 0,
            bg_cursor: Cell::new(0),
            next_tab_id: 1,
            last_opt: None,
            last_content: None,
            cursor_in_window: Cell::new(true),
            window_focused: Cell::new(true),
            event_loop,
            window,
            descriptors,
            font_database: Rc::new(font_database),
            preferences,
            file_picker,
        }
    }

    pub fn set_cursor_in_window(&self, in_window: bool) {
        self.cursor_in_window.set(in_window);
    }

    pub fn cursor_in_window(&self) -> bool {
        self.cursor_in_window.get()
    }

    pub fn set_window_focused(&self, focused: bool) {
        self.window_focused.set(focused);
    }

    pub fn create(
        &mut self,
        opt: &LaunchOptions,
        content_descriptor: &ContentDescriptor,
        movie_view: MovieView,
    ) -> (u64, Arc<grimlite_bot::Bot>) {
        self.last_opt = Some(opt.clone());
        self.last_content = Some(content_descriptor.clone());

        let tab_id = self.next_tab_id;
        self.next_tab_id += 1;
        let bot = grimlite_bot::Bot::new();
        let active = ActivePlayer::new(
            tab_id,
            bot.clone(),
            opt,
            self.event_loop.clone(),
            content_descriptor,
            self.window.clone(),
            self.descriptors.clone(),
            movie_view,
            self.font_database.clone(),
            self.preferences.clone(),
            self.file_picker.clone(),
        );
        // Any segments cut during `ActivePlayer::new` belong to this new tab.
        let initial_segments = ruffle_render_wgpu::segments::take_pending();
        self.tabs.push(TabSession {
            tab_id,
            bot: bot.clone(),
            active,
            segments: Mutex::new(initial_segments),
            saved_volume: Cell::new(None),
            bg_accum_ms: Cell::new(0.0),
        });
        self.active_index = self.tabs.len() - 1;
        self.sync_tab_activity_states();
        (tab_id, bot)
    }

    /// Spawns a new independent account tab using the initial launch options & host SWF.
    pub fn create_new_tab(
        &mut self,
        movie_view: MovieView,
    ) -> Option<(u64, Arc<grimlite_bot::Bot>)> {
        let opt = self.last_opt.clone()?;
        let content = self.last_content.clone()?;
        Some(self.create(&opt, &content, movie_view))
    }

    pub fn switch_tab(&mut self, tab_id: u64) -> bool {
        if let Some(idx) = self.tabs.iter().position(|t| t.tab_id == tab_id) {
            self.active_index = idx;
            self.sync_tab_activity_states();
            true
        } else {
            false
        }
    }

    /// Closes `tab_id` (refusing to close the last remaining tab) and returns the new active tab ID.
    pub fn close_tab(&mut self, tab_id: u64) -> Option<u64> {
        if self.tabs.len() <= 1 {
            return None;
        }
        let idx = self.tabs.iter().position(|t| t.tab_id == tab_id)?;
        let removed = self.tabs.remove(idx);
        removed.bot.stop_bot();
        removed.bot.auto_attack.stop(removed.bot.clone());
        removed.bot.maid.stop(&removed.bot);
        drop(removed);

        if self.active_index >= self.tabs.len() {
            self.active_index = self.tabs.len() - 1;
        }
        self.sync_tab_activity_states();
        Some(self.tabs[self.active_index].tab_id)
    }

    /// Parks mouse off-stage (avoiding expensive display-list `run_mouse_pick` hit-testing on hidden
    /// tabs) and mutes background tab audio, while restoring `mouse_in_stage`, stage focus, and audio
    /// on the newly active tab so Flash hit-testing works immediately without leaving/re-entering the window.
    fn sync_tab_activity_states(&self) {
        let cursor_in = self.cursor_in_window.get();
        let focused = self.window_focused.get();
        for (idx, tab) in self.tabs.iter().enumerate() {
            let is_active = idx == self.active_index;
            if let Some(mut p) = TabPlayerGuard::try_lock(&tab.active.player, &tab.segments) {
                if is_active {
                    if let Some(vol) = tab.saved_volume.take() {
                        p.set_volume(vol);
                    }
                    p.set_mouse_in_stage(cursor_in);
                    if focused {
                        p.handle_event(PlayerEvent::FocusGained);
                    }
                } else {
                    if p.mouse_in_stage() {
                        p.set_mouse_in_stage(false);
                        p.handle_event(PlayerEvent::MouseLeave);
                        p.handle_event(PlayerEvent::FocusLost);
                    }
                    if tab.saved_volume.get().is_none() {
                        tab.saved_volume.set(Some(p.volume()));
                        p.set_volume(0.0);
                    }
                }
            }
        }
    }

    pub fn destroy(&mut self) {
        for tab in self.tabs.drain(..) {
            tab.bot.stop_bot();
            tab.bot.auto_attack.stop(tab.bot.clone());
            tab.bot.maid.stop(&tab.bot);
        }
        self.active_index = 0;
    }

    pub fn get(&self) -> Option<TabPlayerGuard<'_>> {
        self.tabs.get(self.active_index).map(|tab| {
            TabPlayerGuard::try_lock(&tab.active.player, &tab.segments)
                .expect("Player lock must be available")
        })
    }

    pub fn get_by_tab_id(&self, tab_id: u64) -> Option<TabPlayerGuard<'_>> {
        self.tabs
            .iter()
            .find(|t| t.tab_id == tab_id)
            .map(|tab| {
                TabPlayerGuard::try_lock(&tab.active.player, &tab.segments)
                    .expect("Player lock must be available")
            })
    }

    /// Advances non-active account tabs at a throttled cadence (~12.5 FPS while loading,
    /// ~10 FPS while running Bot/AutoAttack/Maid, ~4 FPS when idle) with per-tab `SEGMENTS`
    /// isolation and zero GPU rendering.
    ///
    /// Passes the real accumulated wall-clock duration to `player.tick()` so Flash `Timer`s
    /// (such as respawn countdowns and skill cooldowns) stay at 1:1 real-time speed while
    /// `Player::tick` itself caps `run_frame()` via `max_frames_per_tick()`.
    pub fn tick_background_tabs(&self, dt: ruffle_core::FloatDuration, stagger: bool) {
        let len = self.tabs.len();
        if len <= 1 {
            return;
        }
        let delta_ms = dt.as_millis();
        for (idx, tab) in self.tabs.iter().enumerate() {
            if idx != self.active_index {
                tab.bg_accum_ms.set(tab.bg_accum_ms.get() + delta_ms);
            }
        }

        // When `stagger` is true (active tab rendering at normal cadence), tick at most ONE due
        // background tab per frame so multiple background tabs never pile up on the same rendered
        // frame. When false (active tab in Low Resource Mode ticking at ~5 Hz), tick all due tabs
        // so background tabs never starve each other.
        let start = self.bg_cursor.get() % len;
        for offset in 0..len {
            let idx = (start + offset) % len;
            if idx == self.active_index {
                continue;
            }
            let tab = &self.tabs[idx];
            let target_ms = if !tab.bot.is_logged_in() || tab.bot.is_auto_login_active() {
                80.0
            } else if tab.bot.runner.is_running()
                || tab.bot.auto_attack.is_running()
                || tab.bot.maid.is_running()
            {
                100.0
            } else {
                250.0
            };
            let accum = tab.bg_accum_ms.get();
            if accum < target_ms {
                continue;
            }
            if let Some(mut player) = TabPlayerGuard::try_lock(&tab.active.player, &tab.segments) {
                let step_ms = accum.min(1000.0);
                tab.bg_accum_ms.set((accum - step_ms).max(0.0));
                self.bg_cursor.set((idx + 1) % len);
                player.tick(ruffle_core::FloatDuration::from_millis(step_ms));
                if stagger {
                    break;
                }
            }
        }
    }

    pub fn handle_event(&self, event: PlayerEvent) -> bool {
        if let Some(mut player) = self.get()
            && player.is_playing()
        {
            return player.handle_event(event);
        }

        false
    }

    pub fn poll(&self, task: PlayerRunnable) {
        // Route the async future to whichever tab owns its `PlayerId` (active or background),
        // isolating thread-local `SEGMENTS` around `task.0.run()`.
        let target_id = *task.0.metadata();
        if let Some(tab) = self.tabs.iter().find(|t| t.active.id == target_id) {
            let outer = ruffle_render_wgpu::segments::take_pending();
            let saved = std::mem::take(
                &mut *tab
                    .segments
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
            ruffle_render_wgpu::segments::restore(saved);
            task.0.run();
            let remaining = ruffle_render_wgpu::segments::take_pending();
            *tab.segments
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = remaining;
            if !outer.is_empty() {
                ruffle_render_wgpu::segments::restore(outer);
            }
        }
    }
}

/// A unique identifier for a given `Player` instance.
/// Used to track which player any currently executing future is bound to.
#[derive(Copy, Clone, Eq, PartialEq)]
struct PlayerId(i64);

impl PlayerId {
    fn new() -> Self {
        use std::sync::atomic::{AtomicI64, Ordering};

        static NEXT: AtomicI64 = AtomicI64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        assert!(id >= 0, "PlayerId overflowed!");
        Self(id)
    }
}

/// A `Player`-bound future that is currently running.
pub struct PlayerRunnable(async_task::Runnable<PlayerId>);

/// A bare-bones executor that schedules tasks on the winit event loop.
struct WinitExecutor {
    event_loop: EventLoopProxy<RuffleEvent>,
    player_id: PlayerId,
}

impl<E: std::error::Error + 'static> FutureSpawner<E> for WinitExecutor {
    fn spawn(&self, future: OwnedFuture<(), E>) {
        // Discard any errors.
        let future = async {
            if let Err(e) = future.await {
                tracing::error!("Async error: {}", e);
            }
        };

        let event_loop = self.event_loop.clone();
        let scheduler = move |task| {
            let event = RuffleEvent::TaskPoll(PlayerRunnable(task));
            if event_loop.send_event(event).is_err() {
                tracing::error!("Couldn't schedule task - event loop is closed");
            }
        };

        let (runnable, task) = async_task::Builder::new()
            .metadata(self.player_id)
            .spawn_local(|_| future, scheduler);

        // The future should run in the background.
        task.detach();
        // Immediately schedule the future to be polled for the first time.
        runnable.schedule();
    }
}
