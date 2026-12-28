//! Grimlite Ri core bot engine (no Ruffle or UI dependencies).

pub mod commands;
pub mod engine;
pub mod game;
pub mod keys;
pub mod log;
pub mod network;
pub mod plugins;
pub mod updater;

// Convenience re-exports for clean crate-root imports
pub use engine::{auto_attack, gbot, maid, options, runner, smart_combat};
pub use game::{flash, grabber, host, state};
pub use network::{capture, handlers, spammer, tamper};

use crate::auto_attack::AutoAttack;
use crate::capture::CaptureProxy;
use crate::commands::quest::QuestCoordinator;
use crate::flash::Flash;
use crate::gbot::BotConfig;
use crate::handlers::{AntiCounterHandler, AntiModHandler, MaidPacketRouter, SpecialHandlerManager, StaffAlert};
use crate::host::{FlashArg, FlashHost};
use crate::log::LogBuffer;
use crate::maid::MaidEngine;
use crate::options::{BotOptions, OptionsStore};
use crate::plugins::PluginManager;
use crate::runner::BotRunner;
use crate::spammer::PacketSpammer;
use crate::state::{GameState, PlayerSnapshot, StatePacketInterceptor};
use crate::tamper::TamperEngine;
use parking_lot::{Mutex, RwLock};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Embedded host SWF compiled from `host/as3/` via `cargo run -p grimlite_host`.
pub const HOST_SWF: &[u8] = include_bytes!("../assets/grimlite.swf");

/// Shared handle to a single Grimlite Ri bot instance.
pub struct Bot {
    host: RwLock<Option<Arc<dyn FlashHost>>>,
    pub capture: Arc<CaptureProxy>,
    pub logs: Arc<LogBuffer>,
    pub state: Arc<GameState>,
    pub options: Arc<OptionsStore>,
    pub tamper: Arc<TamperEngine>,
    pub spammer: Arc<PacketSpammer>,
    pub runner: Arc<BotRunner>,
    pub quest_coordinator: Arc<QuestCoordinator>,
    pub auto_attack: Arc<AutoAttack>,
    pub maid: Arc<MaidEngine>,
    pub plugins: Arc<PluginManager>,
    pub anti_counter: Arc<AntiCounterHandler>,
    pub anti_mod: Arc<AntiModHandler>,
    pub special_handler: Arc<SpecialHandlerManager>,
    pub smart_combat: Mutex<smart_combat::SmartCombatState>,
    pub smart_combat_store: Arc<smart_combat::SmartCombatStore>,
    game_loaded: AtomicBool,
    auto_login_active: AtomicBool,
    worker_started: AtomicBool,
    inv_syncing: AtomicBool,
    hide_players_from_game: AtomicBool,
    jump_gen: std::sync::atomic::AtomicU64,
    /// Single persistent worker executing fire-and-forget Flash actions in order.
    action_tx: Sender<(&'static str, Vec<FlashArg>)>,
}

impl Bot {
    pub fn new() -> Arc<Self> {
        let capture = Arc::new(CaptureProxy::default());
        let logs = Arc::new(LogBuffer::default());
        let state = Arc::new(GameState::default());
        let tamper = Arc::new(TamperEngine::default());
        let anti_counter = Arc::new(AntiCounterHandler::new(logs.clone()));
        let anti_mod = Arc::new(AntiModHandler::new(logs.clone()));
        let special_handler = Arc::new(SpecialHandlerManager::new(logs.clone()));
        let maid_router = Arc::new(MaidPacketRouter::default());
        let plugins = Arc::new(PluginManager::default());

        capture.add_interceptor(Arc::new(StatePacketInterceptor::new(
            state.clone(),
            logs.clone(),
        )));
        capture.add_interceptor(anti_counter.clone());
        capture.add_interceptor(anti_mod.clone());
        capture.add_interceptor(special_handler.clone());
        capture.add_interceptor(maid_router.clone());
        capture.add_interceptor(plugins.clone());
        capture.add_interceptor(tamper.clone());
        capture.start();

        let (action_tx, action_rx) = mpsc::channel::<(&'static str, Vec<FlashArg>)>();

        let bot = Arc::new(Self {
            host: RwLock::new(None),
            capture,
            logs,
            state,
            options: Arc::new(OptionsStore::default()),
            tamper,
            spammer: Arc::new(PacketSpammer::default()),
            runner: Arc::new(BotRunner::default()),
            quest_coordinator: Arc::new(QuestCoordinator::default()),
            auto_attack: Arc::new(AutoAttack::default()),
            maid: Arc::new(MaidEngine::default()),
            plugins,
            anti_counter: anti_counter.clone(),
            anti_mod: anti_mod.clone(),
            special_handler: special_handler.clone(),
            smart_combat: Mutex::new(smart_combat::SmartCombatState::default()),
            smart_combat_store: Arc::new(smart_combat::SmartCombatStore::default()),
            game_loaded: AtomicBool::new(false),
            auto_login_active: AtomicBool::new(false),
            worker_started: AtomicBool::new(false),
            inv_syncing: AtomicBool::new(false),
            hide_players_from_game: AtomicBool::new(false),
            jump_gen: std::sync::atomic::AtomicU64::new(0),
            action_tx,
        });

        let weak_bot = Arc::downgrade(&bot);
        {
            let worker_bot: Weak<Bot> = weak_bot.clone();
            let _ = std::thread::Builder::new()
                .name("grimlite-action".into())
                .spawn(move || {
                    while let Ok((name, args)) = action_rx.recv() {
                        let Some(bot) = worker_bot.upgrade() else {
                            break;
                        };
                        if let Some(flash) = bot.flash()
                            && let Err(e) = flash.call_str(name, &args)
                        {
                            bot.logs.push_debug(format!("[Action {name}] {e}"));
                        }
                    }
                });
        }
        special_handler.attach_bot(weak_bot.clone());
        maid_router.attach_bot(weak_bot.clone());
        {
            let weak_counter = weak_bot.clone();
            anti_counter.set_on_counter_active(Arc::new(move || {
                if let Some(b) = weak_counter.upgrade() {
                    let enabled = b.auto_attack.is_running()
                        || b.options.get().anti_counter
                        || (b.runner.is_running() && b.runner.config().anti_counter);
                    if enabled {
                        b.spawn_flash_action("cancelTarget", vec![]);
                    }
                }
            }));
        }
        {
            let weak_mod = weak_bot.clone();
            anti_mod.set_on_staff_detected(Arc::new(move |username, access_level, color| {
                let Some(b) = weak_mod.upgrade() else {
                    return;
                };
                let bot_running = b.runner.is_running()
                    || b.auto_attack.is_running()
                    || b.maid.is_running();
                if !bot_running {
                    return;
                }
                let (is_self, map) = b.read_player(|snap| {
                    let self_match = !snap.username.trim().is_empty()
                        && snap.username.trim().eq_ignore_ascii_case(username);
                    (self_match, snap.map.clone())
                });
                if is_self {
                    return;
                }

                b.logs.push_debug(format!(
                    "[AntiMod] Game Staff detected ({username}, Access {access_level}/{color}) while botting — stopping bot, disabling auto-relogin & logging out!"
                ));
                b.runner.disable_auto_relogin();
                b.stop_bot();
                b.auto_attack.stop(b.clone());
                b.maid.stop(&b);
                b.plugins.unload_all();
                b.spawn_flash_action("logout", vec![]);
                b.anti_mod.set_alert(StaffAlert {
                    username: username.to_string(),
                    access_level,
                    color,
                    map: map.clone(),
                    timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
                });
                b.state.push_alert(crate::game::state::BotAlert {
                    kind: crate::game::state::BotAlertKind::StaffDetected,
                    title: "Game Staff Detected".to_string(),
                    body: format!(
                        "{username} (Access {access_level}) in {map} — bots stopped & logged out"
                    ),
                });
            }));
        }

        #[cfg(not(test))]
        bot.plugins.load_all_installed(bot.clone());

        bot
    }

    /// Queues a one-off Flash call on the persistent action worker so the UI thread never
    /// blocks and no OS thread is spawned per action.
    pub fn spawn_flash_action(self: &Arc<Self>, name: &'static str, args: Vec<FlashArg>) {
        if let Err(e) = self.action_tx.send((name, args)) {
            self.logs
                .push_debug(format!("[Action {name}] worker stopped: {e}"));
        }
    }

    /// Spawns a background auto-login sequence for this tab's Flash player:
    /// waits for `Game.swf` to load (if newly created), fills the login form, calls `login(user, pass)`,
    /// then waits for the server list and clicks `server_name`.
    pub fn spawn_auto_login(
        self: &Arc<Self>,
        username: String,
        password: String,
        server_name: String,
    ) {
        struct AutoLoginGuard(Arc<Bot>);
        impl Drop for AutoLoginGuard {
            fn drop(&mut self) {
                self.0.auto_login_active.store(false, Ordering::Release);
            }
        }

        self.auto_login_active.store(true, Ordering::Release);
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-auto-login".into())
            .spawn(move || {
                let _guard = AutoLoginGuard(Arc::clone(&bot));
                let start = std::time::Instant::now();
                while !bot.is_game_loaded() {
                    if start.elapsed() > Duration::from_secs(45) {
                        bot.logs
                            .push_debug("[MultiLaunch] Timeout waiting for Game.swf to load");
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                std::thread::sleep(Duration::from_millis(600));

                let Some(flash) = bot.flash() else {
                    return;
                };

                let _ = flash.call_str(
                    "setGameObject",
                    &[
                        FlashArg::from("mcLogin.ni.text"),
                        FlashArg::from(username.as_str()),
                    ],
                );
                let _ = flash.call_str(
                    "setGameObject",
                    &[
                        FlashArg::from("mcLogin.pi.text"),
                        FlashArg::from(password.as_str()),
                    ],
                );

                bot.logs
                    .push_debug(format!("[MultiLaunch] Logging in as `{username}`..."));
                let _ = flash.call_bool(
                    "login",
                    &[
                        FlashArg::from(username.as_str()),
                        FlashArg::from(password.as_str()),
                    ],
                );

                let srv_target = server_name.trim();
                if srv_target.is_empty() {
                    return;
                }

                let srv_start = std::time::Instant::now();
                let mut clicked = false;
                while srv_start.elapsed() < Duration::from_secs(30) {
                    if bot.is_logged_in() || flash.call_bool("isLoggedIn", &[]).unwrap_or(false) {
                        return;
                    }
                    if !clicked
                        && flash
                            .call_bool("clickServer", &[FlashArg::from(srv_target)])
                            .unwrap_or(false)
                    {
                        clicked = true;
                        bot.logs.push_debug(format!(
                            "[MultiLaunch] Connecting `{username}` to `{srv_target}`..."
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(400));
                }
            });
    }

    /// Queries `world.myAvatar.items` and `world.myAvatar.tempitems` from Flash in the background
    /// so Headless Inventory and Quest progress bars always stay 100% synced with real game state.
    pub fn refresh_inventory_from_flash(self: &Arc<Self>) {
        if self.inv_syncing.swap(true, Ordering::AcqRel) {
            return;
        }
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-inv-sync".into())
            .spawn(move || {
                if let Some(flash) = bot.flash() {
                    if let Ok(items) = flash.call_json::<Vec<serde_json::Value>>(
                        "getGameObject",
                        &[FlashArg::from("world.myAvatar.items")],
                    ) {
                        let eq_set = bot.state.equipped_ids.read();
                        let parsed: Vec<state::SimpleItem> = items
                            .iter()
                            .filter_map(state::parse_simple_item)
                            .map(|mut it| {
                                if eq_set.contains(&it.id) {
                                    it.equipped = true;
                                }
                                it
                            })
                            .collect();
                        if !parsed.is_empty() {
                            *bot.state.inventory.write() = parsed;
                        }
                    }
                    if let Ok(temps) = flash.call_json::<Vec<serde_json::Value>>(
                        "getGameObject",
                        &[FlashArg::from("world.myAvatar.tempitems")],
                    ) {
                        let parsed: Vec<state::SimpleItem> = temps
                            .iter()
                            .filter_map(state::parse_simple_item)
                            .collect();
                        *bot.state.temp_inventory.write() = parsed;
                    }
                }
                bot.inv_syncing.store(false, Ordering::Release);
            });
    }

    /// Queries the current map's frame labels from Flash (`getCells`) and stores them in `GameState`.
    pub fn refresh_map_cells(self: &Arc<Self>) {
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-cells".into())
            .spawn(move || {
                if let Some(flash) = bot.flash()
                    && let Ok(raw) = flash.call_str("getCells", &[])
                    && let Ok(parsed) = serde_json::from_str::<Vec<String>>(&raw)
                    && !parsed.is_empty()
                {
                    *bot.state.map_cells.write() = parsed;
                }
            });
        self.refresh_available_pads();
    }

    /// Queries which standard pads (`Center`, `Spawn`, `Left`, `Right`, `Top`, `Bottom`, `Up`, `Down`)
    /// exist as children on `world.map` in the current cell (mirrors `MapCommands.as::getAvailablePads`).
    pub fn refresh_available_pads(self: &Arc<Self>) {
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-pads".into())
            .spawn(move || {
                let Some(flash) = bot.flash() else {
                    return;
                };
                let found = query_available_pads(&flash);
                *bot.state.available_pads.write() = found;
            });
    }

    /// Jumps to `cell` using `pad`, then verifies whether `pad` is available/safe in the target cell.
    /// If not, automatically re-jumps to the highest-priority safe pad (mirrors `MapCommands.as::smartJump`).
    pub fn smart_jump_to_cell(self: &Arc<Self>, cell: &str, pad: &str) {
        let target_cell = cell.trim().to_string();
        if target_cell.is_empty() {
            return;
        }
        let initial_pad = if pad.trim().is_empty() || pad.trim() == "*" {
            "Spawn".to_string()
        } else {
            pad.trim().to_string()
        };

        let jump_id = self.jump_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-smart-jump".into())
            .spawn(move || {
                let Some(flash) = bot.flash() else {
                    return;
                };

                // 1. Perform initial jump
                let _ = flash.call_str(
                    "moveToCell",
                    &[
                        FlashArg::from(target_cell.as_str()),
                        FlashArg::from(initial_pad.as_str()),
                    ],
                );

                // 2. Poll up to 10 x 150ms for cell arrival and available pads (MapCommands.as::onPadCorrectionTick)
                for _ in 0..10 {
                    std::thread::sleep(Duration::from_millis(150));
                    if bot.jump_gen.load(Ordering::Acquire) != jump_id {
                        return;
                    }
                    let (cell_now, pad_now) =
                        bot.read_player(|p| (p.cell.clone(), p.pad.clone()));
                    if !cell_now.is_empty() && !cell_now.eq_ignore_ascii_case(&target_cell) {
                        continue;
                    }
                    let avail = query_available_pads(&flash);
                    if avail.is_empty() {
                        continue;
                    }
                    *bot.state.available_pads.write() = avail.clone();

                    let cur_pad = if pad_now.is_empty() {
                        initial_pad.as_str()
                    } else {
                        pad_now.as_str()
                    };
                    if !avail.contains(&cur_pad.to_ascii_lowercase()) {
                        let safe_pad = choose_fallback_pad(&avail);
                        let _ = flash.call_str(
                            "moveToCell",
                            &[
                                FlashArg::from(target_cell.as_str()),
                                FlashArg::from(safe_pad),
                            ],
                        );
                    }
                    return;
                }
            });
    }

    pub fn load_gbot_str(&self, name: &str, raw: &str) -> Result<(), String> {
        let cfg = BotConfig::from_gbot_json(raw).map_err(|e| format!("parse error: {e}"))?;
        let display_name = if name.trim().is_empty() {
            "bot.gbot".to_string()
        } else {
            name.to_string()
        };
        self.logs.push_debug(format!(
            "[Bot] Loaded `{display_name}` ({} commands, {} drops)",
            cfg.commands.len(),
            cfg.drops.len()
        ));
        let prev_hide = self.options.get().hide_players;
        let applied = self.options.sync_from_bot_config(&cfg);
        if applied.hide_players != prev_hide
            && let Some(flash) = self.flash()
        {
            let hide = applied.hide_players;
            let _ = std::thread::Builder::new()
                .name("grimlite-load-hide-players".into())
                .spawn(move || {
                    let _ = flash.call_bool("setHidePlayers", &[FlashArg::Bool(hide)]);
                });
        }
        self.runner.set_loaded_path(None);
        self.runner.load_config(display_name, cfg);
        Ok(())
    }

    pub fn load_gbot_file(&self, path: &std::path::Path) -> Result<(), String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("read error: {e}"))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bot.gbot");
        self.load_gbot_str(name, &raw)?;
        self.runner.set_loaded_path(Some(path));
        Ok(())
    }

    pub fn save_gbot_file(&self, path: &std::path::Path) -> Result<(), String> {
        let cfg = self.runner.config();
        let json = cfg
            .to_gbot_json()
            .map_err(|e| format!("serialize error: {e}"))?;
        std::fs::write(path, json).map_err(|e| format!("write error: {e}"))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bot.gbot")
            .to_string();
        self.logs.push_debug(format!("[Bot] Saved `{name}`"));
        Ok(())
    }

    pub fn start_bot(self: &Arc<Self>) {
        if !self.is_logged_in() {
            return;
        }
        self.runner.start(Arc::clone(self));
    }

    pub fn set_bot_paused(&self, paused: bool) {
        if !self.runner.is_running() {
            return;
        }
        if self.runner.is_paused() == paused {
            return;
        }
        self.runner.set_paused(paused);
        if paused {
            self.logs.push_debug("[Bot] Paused");
            if self.is_logged_in()
                && let Some(flash) = self.flash()
            {
                let _ = std::thread::Builder::new()
                    .name("grimlite-pause-cancel".into())
                    .spawn(move || {
                        let _ = flash.call_bool("cancelTarget", &[]);
                    });
            }
        } else {
            self.logs.push_debug("[Bot] Resumed");
        }
    }

    pub fn toggle_bot_pause(&self) -> bool {
        let next = !self.runner.is_paused();
        self.set_bot_paused(next);
        self.runner.is_paused()
    }

    pub fn stop_bot(&self) {
        let was_running = self.runner.is_running();
        self.runner.stop();
        if was_running && self.is_logged_in() {
            let snap = self.state.snapshot();
            let cell = snap.cell;
            let pad = if snap.pad.is_empty() {
                "Left".to_string()
            } else {
                snap.pad
            };
            if let Some(flash) = self.flash() {
                let _ = std::thread::Builder::new()
                    .name("grimlite-stop-disengage".into())
                    .spawn(move || {
                        let _ = flash.call_bool("cancelAutoAttack", &[]);
                        let _ = flash.call_bool("cancelTarget", &[]);
                        if !cell.is_empty() {
                            let _ = flash.call_bool(
                                "moveToCell",
                                &[FlashArg::from(cell.as_str()), FlashArg::from(pad.as_str())],
                            );
                        }
                    });
            }
        }
    }

    /// Runs `UnBankItems` on a background thread so the UI thread never blocks.
    pub fn spawn_unbank_items(self: &Arc<Self>, items: Vec<String>) {
        if items.is_empty() || !self.is_logged_in() {
            return;
        }
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-unbank-items".into())
            .spawn(move || {
                crate::commands::item::unbank_items(&bot, &items, None);
            });
    }

    /// Runs `BankingItems` on a background thread so the UI thread never blocks.
    pub fn spawn_banking_items(self: &Arc<Self>, items: Vec<String>) {
        if items.is_empty() || !self.is_logged_in() {
            return;
        }
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-banking-items".into())
            .spawn(move || {
                crate::commands::item::banking_items(&bot, &items);
            });
    }

    pub fn is_logged_in(&self) -> bool {
        self.state.is_logged_in()
    }

    /// Drains queued alert events, resolving dropped items against the live drop whitelist.
    pub fn drain_alerts(&self) -> Vec<crate::game::state::BotAlert> {
        let raw = self.state.drain_alerts();
        if raw.is_empty() {
            return raw;
        }
        let mut out = Vec::with_capacity(raw.len());
        self.runner.with_config(|cfg| {
            for alert in raw {
                if alert.kind == crate::game::state::BotAlertKind::ItemDropped {
                    let whitelisted = cfg
                        .drops
                        .iter()
                        .any(|d| d.trim().eq_ignore_ascii_case(alert.title.trim()));
                    if whitelisted {
                        out.push(crate::game::state::BotAlert {
                            kind: crate::game::state::BotAlertKind::WhitelistDrop,
                            title: "Whitelisted Drop".to_string(),
                            body: alert.body,
                        });
                    }
                } else {
                    out.push(alert);
                }
            }
        });
        out
    }

    pub fn set_host(self: &Arc<Self>, host: Arc<dyn FlashHost>) {
        *self.host.write() = Some(host);
        if !self.worker_started.swap(true, Ordering::AcqRel) {
            self.start_background_worker();
        }
    }

    pub fn flash(&self) -> Option<Flash> {
        self.host.read().clone().map(Flash::new)
    }

    pub fn is_game_loaded(&self) -> bool {
        self.game_loaded.load(Ordering::Acquire)
    }

    pub fn is_auto_login_active(&self) -> bool {
        self.auto_login_active.load(Ordering::Acquire)
    }

    pub fn set_game_loaded(&self, loaded: bool) {
        self.game_loaded.store(loaded, Ordering::Release);
    }

    pub fn player_snapshot(&self) -> PlayerSnapshot {
        self.state.snapshot()
    }

    /// Borrows the current `PlayerSnapshot` under a short read lock without cloning its strings.
    pub fn read_player<R>(&self, f: impl FnOnce(&PlayerSnapshot) -> R) -> R {
        let guard = self.state.player.read();
        f(&guard)
    }

    pub fn apply_options(&self, opts: BotOptions) {
        self.options.set(opts);
    }

    /// Updates the unified `OptionsStore` and mirrors gameplay toggles into `BotRunner`'s config
    /// so the standalone Game Options window and Bot Manager's Options tab stay in sync.
    pub fn apply_live_options(&self, opts: BotOptions) {
        self.runner.sync_game_options_from_live(&opts);
        self.options.set(opts);
    }

    /// Toggles Low Resource Mode (pauses Flash GPU rendering) and immediately syncs Flash's
    /// Lag Killer and throttled stage FPS so hidden tabs burn minimal AVM2 CPU and restore
    /// immediately when disabled.
    pub fn set_low_resource_mode(&self, enabled: bool) {
        self.options.set_low_resource_mode(enabled);
        let logged_in = self.is_logged_in();
        let effective_lk = self.options.effective_lag_killer(logged_in);
        let effective_fps = self.options.effective_fps(logged_in);
        if let Some(flash) = self.flash() {
            let _ = std::thread::Builder::new()
                .name("grimlite-low-res-sync".into())
                .spawn(move || {
                    let _ = flash.call_bool("setLagKiller", &[FlashArg::Bool(effective_lk)]);
                    let _ = flash.call_bool("setFPS", &[FlashArg::from(effective_fps)]);
                });
        }
    }

    /// Marks this tab as unfocused behind another tab so Flash Lag Killer and throttled stage FPS
    /// automatically engage once logged in without modifying the user's persisted preferences.
    pub fn set_inactive_tab(self: &Arc<Self>, inactive: bool) {
        self.options.set_inactive_tab(inactive);
        let logged_in = self.is_logged_in();
        let effective_lk = self.options.effective_lag_killer(logged_in);
        let effective_fps = self.options.effective_fps(logged_in);
        self.spawn_flash_action("setLagKiller", vec![FlashArg::Bool(effective_lk)]);
        self.spawn_flash_action("setFPS", vec![FlashArg::from(effective_fps)]);
    }

    pub fn start_spammer(&self, packets: Vec<String>, delay_ms: u64) {
        self.spammer.set_packets(packets);
        self.spammer.set_delay_ms(delay_ms);
        self.spammer.start(self.capture.clone(), self.logs.clone());
    }

    pub fn start_spammer_queue(&self, packets: Vec<crate::spammer::QueuedPacket>, delay_ms: u64) {
        self.spammer.set_queued_packets(packets);
        self.spammer.set_delay_ms(delay_ms);
        self.spammer.start(self.capture.clone(), self.logs.clone());
    }

    pub fn stop_spammer(&self) {
        self.spammer.stop();
    }

    /// Called by Ruffle's `ExternalInterfaceProvider` while the Player is locked.
    /// Must NEVER block or call back into Flash.
    pub fn on_flash_call(&self, name: &str, args: &[String]) -> Option<String> {
        match name {
            "requestLoadGame" => {
                self.logs.push_debug("Host SWF ready (requestLoadGame)");
                None
            }
            "pre-load" => {
                self.logs.push_debug("Fetching AQW game client...");
                None
            }
            "loaded" => {
                self.game_loaded.store(true, Ordering::Release);
                self.logs.push_debug("AQW Game.swf loaded");
                None
            }
            "playerState" => {
                if let Some(raw) = args.first()
                    && let Ok(snap) = serde_json::from_str::<PlayerSnapshot>(raw)
                {
                    let logged_in = snap.logged_in;
                    self.state.update_player(snap);
                    if !logged_in {
                        self.auto_attack.stop_on_logout(self);
                        if self.runner.is_running() && !self.runner.config().auto_relogin {
                            self.logs.push_debug(
                                "[Bot] Stopped (logged out, auto-relogin disabled)",
                            );
                            self.stop_bot();
                        }
                    }
                }
                None
            }
            "hidePlayersChanged" => {
                if let Some(raw) = args.first() {
                    let enabled = raw.eq_ignore_ascii_case("true");
                    let mut opts = self.options.get();
                    if opts.hide_players != enabled {
                        opts.hide_players = enabled;
                        self.hide_players_from_game.store(true, Ordering::Release);
                        self.runner.sync_game_options_from_live(&opts);
                        self.options.set(opts);
                    }
                }
                None
            }
            "debug" => {
                if let Some(msg) = args.first() {
                    self.logs.push_debug(msg.clone());
                }
                None
            }
            _ => None,
        }
    }

    fn start_background_worker(self: &Arc<Self>) {
        let bot = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("grimlite-worker".into())
            .spawn(move || {
                let mut applied: Option<BotOptions> = None;
                let mut applied_lag_killer: Option<bool> = None;
                let mut applied_fps: Option<i32> = None;
                let mut was_logged_in = false;
                let mut tick: u64 = 0;
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    tick = tick.wrapping_add(1);
                    if !bot.is_game_loaded() {
                        continue;
                    }
                    let logged_in = bot.state.is_logged_in();
                    let just_logged_in = logged_in && !was_logged_in;
                    was_logged_in = logged_in;

                    let desired = bot.options.get();
                    let effective_lag_killer = bot.options.effective_lag_killer(logged_in);
                    let effective_fps = bot.options.effective_fps(logged_in);
                    let options_changed = applied.as_ref() != Some(&desired)
                        || applied_lag_killer != Some(effective_lag_killer)
                        || applied_fps != Some(effective_fps)
                        || just_logged_in;
                    let bot_active = bot.runner.is_running() && !bot.runner.is_paused();
                    let need_provoke = bot
                        .options
                        .effective_provoke_monsters(logged_in, bot_active)
                        && tick.is_multiple_of(2);
                    let need_follow = bot
                        .options
                        .effective_follow_enabled(logged_in, bot_active)
                        && tick.is_multiple_of(4);

                    // Fast path: player state and walk speed are maintained inside AS3 `onFrame`
                    // (`playerState` push-on-change + `optWalkSpeedEnabled`), so when no options
                    // changed and neither provoke nor follow is active, zero main-thread Flash
                    // calls or event-loop wakeups occur!
                    if !options_changed && !need_provoke && !need_follow {
                        continue;
                    }

                    let Some(flash) = bot.flash() else {
                        continue;
                    };

                    // Enforce changed options
                    if options_changed {
                        let image_changed = applied.as_ref().is_none_or(|a| {
                            a.lag_killer_image != desired.lag_killer_image
                                || a.lag_killer_image_rev != desired.lag_killer_image_rev
                        });
                        if image_changed {
                            match &desired.lag_killer_image {
                                Some(path) if !path.trim().is_empty() => {
                                    match std::fs::read(path) {
                                        Ok(bytes) => {
                                            let b64 = encode_base64(&bytes);
                                            let _ = flash.call_bool(
                                                "setLagKillerImage",
                                                &[FlashArg::from(b64)],
                                            );
                                        }
                                        Err(e) => {
                                            bot.logs.push_debug(format!(
                                                "[LagKiller] Failed to read `{path}`: {e}"
                                            ));
                                        }
                                    }
                                }
                                _ => {
                                    let _ = flash
                                        .call_bool("setLagKillerImage", &[FlashArg::from("")]);
                                }
                            }
                        }
                        if desired.infinite_range {
                            let _ = flash.call_bool(
                                "setInfiniteRange",
                                &[FlashArg::Bool(true)],
                            );
                        }
                        let _ = flash
                            .call_bool("setEnemyMagnet", &[FlashArg::Bool(desired.enemy_magnet)]);
                        let _ = flash.call_bool(
                            "setLagKiller",
                            &[FlashArg::Bool(effective_lag_killer)],
                        );
                        applied_lag_killer = Some(effective_lag_killer);
                        let hide_from_game =
                            bot.hide_players_from_game.swap(false, Ordering::AcqRel);
                        let hide_changed = applied.as_ref().map_or(
                            desired.hide_players,
                            |a| a.hide_players != desired.hide_players,
                        ) || (just_logged_in && desired.hide_players);
                        if hide_changed && !hide_from_game {
                            let _ = flash.call_bool(
                                "setHidePlayers",
                                &[FlashArg::Bool(desired.hide_players)],
                            );
                        }
                        let _ = flash.call_bool(
                            "setDisableAnimations",
                            &[FlashArg::Bool(desired.disable_animations)],
                        );
                        let _ = flash.call_bool(
                            "setSkipCutscenes",
                            &[FlashArg::Bool(desired.skip_cutscenes)],
                        );
                        let _ = flash.call_bool(
                            "setWalkSpeedOpt",
                            &[
                                FlashArg::Bool(desired.walk_speed_enabled),
                                FlashArg::from(desired.walk_speed.clamp(1, 99)),
                            ],
                        );
                        let _ = flash.call_bool("setFPS", &[FlashArg::from(effective_fps)]);
                        applied_fps = Some(effective_fps);
                        applied = Some(desired.clone());
                    }

                    // Periodic provoke monsters (every ~1s while logged in)
                    if need_provoke {
                        let _ = flash.call_bool("aggroMonsters", &[]);
                    }

                    // Periodic Follow Player check (every ~2s while logged in, mirrors BotManager.cs setFollowHandler)
                    if need_follow {
                        let target = desired.follow_player.trim().to_ascii_lowercase();
                        if !target.is_empty() && target != "player name" {
                            let in_map = flash
                                .call_str("playersInMap", &[])
                                .ok()
                                .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
                                .map(|list| {
                                    list.iter().any(|p| p.trim().eq_ignore_ascii_case(&target))
                                })
                                .unwrap_or(true);
                            if !in_map {
                                let provoke_active = desired.provoke_monsters;
                                let _provoke_guard =
                                    provoke_active.then(|| bot.options.pause_provoke());
                                let _ = flash.call_bool("cancelAutoAttack", &[]);
                                let _ = flash.call_bool("cancelTarget", &[]);
                                let (cell, pad) = bot.read_player(|p| {
                                    (
                                        if p.cell.is_empty() {
                                            "Enter".to_string()
                                        } else {
                                            p.cell.clone()
                                        },
                                        if p.pad.is_empty() {
                                            "Spawn".to_string()
                                        } else {
                                            p.pad.clone()
                                        },
                                    )
                                });
                                let _ = flash.call_bool(
                                    "moveToCell",
                                    &[FlashArg::from(cell.as_str()), FlashArg::from(pad.as_str())],
                                );
                                let wait_ms = if provoke_active { 2000 } else { 1000 };
                                std::thread::sleep(Duration::from_millis(wait_ms));
                                let _ = flash.call_bool("goTo", &[FlashArg::from(target.as_str())]);
                            }
                        }
                    }
                }
            });
    }
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn query_available_pads(flash: &Flash) -> std::collections::HashSet<String> {
    const STANDARD_PADS: &[&str] = &[
        "Center", "Spawn", "Left", "Right", "Top", "Bottom", "Up", "Down",
    ];
    let mut found = std::collections::HashSet::new();
    for &pad in STANDARD_PADS {
        let path = format!("world.map.{pad}");
        let exists = flash
            .call_str("isNull", &[FlashArg::from(path.as_str())])
            .map(|r| r.trim().eq_ignore_ascii_case("false"))
            .unwrap_or(false);
        if exists {
            found.insert(pad.to_ascii_lowercase());
            continue;
        }
        let lower = pad.to_ascii_lowercase();
        let lower_path = format!("world.map.{lower}");
        if flash
            .call_str("isNull", &[FlashArg::from(lower_path.as_str())])
            .map(|r| r.trim().eq_ignore_ascii_case("false"))
            .unwrap_or(false)
        {
            found.insert(lower);
        }
    }
    found
}

/// Priority-ordered safe pad fallback (mirrors `MapCommands.as::chooseFallbackPad`).
pub fn choose_fallback_pad(available: &std::collections::HashSet<String>) -> &'static str {
    const PRIORITY: &[&str] = &[
        "Spawn", "Center", "Left", "Right", "Top", "Bottom", "Up", "Down",
    ];
    for &pref in PRIORITY {
        if available.contains(&pref.to_ascii_lowercase()) {
            return pref;
        }
    }
    "Spawn"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_fallback_pad_follows_map_commands_priority() {
        let mut pads = std::collections::HashSet::new();
        assert_eq!(choose_fallback_pad(&pads), "Spawn");

        pads.insert("right".into());
        pads.insert("left".into());
        assert_eq!(choose_fallback_pad(&pads), "Left");

        pads.insert("center".into());
        assert_eq!(choose_fallback_pad(&pads), "Center");

        pads.insert("spawn".into());
        assert_eq!(choose_fallback_pad(&pads), "Spawn");
    }

    #[test]
    fn load_gbot_sets_options_once_and_stop_bot_keeps_checked_state() {
        let bot = Bot::new();
        let sample = r#"{
            "InfiniteAttackRange": true,
            "ProvokeMonsters": true,
            "LagKiller": true,
            "HidePlayers": true,
            "DisableAnimations": true,
            "SkipCutscenes": true,
            "WalkSpeedEnabled": true,
            "WalkSpeed": 18
        }"#;

        bot.load_gbot_str("farm.gbot", sample).expect("load sample gbot");
        let after_load = bot.options.get();
        assert!(after_load.infinite_range);
        assert!(after_load.provoke_monsters);
        assert!(after_load.lag_killer);
        assert!(after_load.hide_players);
        assert!(after_load.disable_animations);
        assert!(after_load.skip_cutscenes);
        assert!(after_load.walk_speed_enabled);
        assert_eq!(after_load.walk_speed, 18);

        // User manually toggles an option after loading.
        let mut edited = after_load;
        edited.lag_killer = false;
        bot.apply_live_options(edited);

        // Stopping the bot must not reset or restore options.
        bot.stop_bot();
        let after_stop = bot.options.get();
        assert!(after_stop.infinite_range);
        assert!(after_stop.provoke_monsters);
        assert!(!after_stop.lag_killer);
        assert!(after_stop.hide_players);
        assert!(after_stop.disable_animations);
        assert!(after_stop.skip_cutscenes);
        assert!(after_stop.walk_speed_enabled);
        assert_eq!(after_stop.walk_speed, 18);
    }
}
