//! Grimlite Ri `.gbot` execution loop (`BotRunner`) and variable/math resolver (`BotVars`).
//! Individual command implementations live in `crate::commands::*`.

use crate::Bot;
use crate::commands::{
    CommandContext, execute_command, handle_drops_with_runner, sleep_interruptible,
};
use crate::gbot::BotConfig;
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

#[derive(Default)]
pub struct BotVars {
    pub strings: HashMap<String, String>,
    pub ints: HashMap<String, i32>,
}

impl BotVars {
    /// Resolves `{PLAYERNAME}`, `[var]` (up to 5 levels deep), and simple arithmetic expressions.
    pub fn resolve(&self, input: &str, player_name: &str) -> String {
        let mut result = input.replace("{PLAYERNAME}", player_name);
        for _ in 0..5 {
            let prev = result.clone();
            let mut out = String::with_capacity(result.len());
            let mut rest = result.as_str();
            while let Some(start) = rest.find('[') {
                out.push_str(&rest[..start]);
                let after = &rest[start + 1..];
                if let Some(end) = after.find(']') {
                    let key = &after[..end];
                    if let Some(v) = self.strings.get(key) {
                        out.push_str(v);
                    } else if let Some(n) = self.ints.get(key) {
                        out.push_str(&n.to_string());
                    } else {
                        out.push('[');
                        out.push_str(key);
                        out.push(']');
                    }
                    rest = &after[end + 1..];
                } else {
                    out.push('[');
                    rest = after;
                }
            }
            out.push_str(rest);
            result = out;
            if result == prev {
                break;
            }
        }
        eval_simple_math(&result).unwrap_or(result)
    }
}

fn eval_simple_math(expr: &str) -> Option<String> {
    let s = expr.trim();
    if s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'*' | b'/' | b' '))
    {
        return None;
    }
    if !s[1..]
        .bytes()
        .any(|b| matches!(b, b'+' | b'-' | b'*' | b'/'))
    {
        return None;
    }
    let tokens = tokenize_math(s)?;
    let val = eval_tokens(&tokens)?;
    Some(val.to_string())
}

#[derive(Clone, Copy)]
enum Tok {
    Num(i64),
    Op(u8),
}

fn tokenize_math(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b' ' {
            i += 1;
            continue;
        }
        if matches!(bytes[i], b'+' | b'-' | b'*' | b'/') && !out.is_empty() {
            out.push(Tok::Op(bytes[i]));
            i += 1;
        } else {
            let start = i;
            if bytes[i] == b'-' {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let num: i64 = std::str::from_utf8(&bytes[start..i]).ok()?.parse().ok()?;
            out.push(Tok::Num(num));
        }
    }
    Some(out)
}

fn eval_tokens(tokens: &[Tok]) -> Option<i64> {
    let mut reduced = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i] {
            Tok::Op(op @ (b'*' | b'/')) => {
                let Tok::Num(lhs) = reduced.pop()? else {
                    return None;
                };
                let Tok::Num(rhs) = *tokens.get(i + 1)? else {
                    return None;
                };
                let res = if op == b'*' {
                    lhs.checked_mul(rhs)?
                } else {
                    if rhs == 0 {
                        return None;
                    }
                    lhs / rhs
                };
                reduced.push(Tok::Num(res));
                i += 2;
            }
            t => {
                reduced.push(t);
                i += 1;
            }
        }
    }
    let mut iter = reduced.into_iter();
    let Tok::Num(mut acc) = iter.next()? else {
        return None;
    };
    while let Some(Tok::Op(op)) = iter.next() {
        let Tok::Num(rhs) = iter.next()? else {
            return None;
        };
        acc = match op {
            b'+' => acc.checked_add(rhs)?,
            b'-' => acc.checked_sub(rhs)?,
            _ => return None,
        };
    }
    Some(acc)
}

/// Callback provided by UI crates (e.g. `egui_ui`) to look up embedded/bundled `.gbot` JSON
/// by relative path or file name when no filesystem copy exists (useful on Android/desktop).
pub type BundledBotLookup = Arc<dyn Fn(&str, &str) -> Option<(String, &'static str)> + Send + Sync>;

/// Saved caller state pushed onto the execution stack by `CmdLoadBot` and popped by `CmdReturn`.
#[derive(Clone, Debug)]
pub struct BotCallFrame {
    pub name: String,
    pub config: BotConfig,
    pub resume_idx: usize,
    pub bot_dir: Option<PathBuf>,
}

pub struct BotRunner {
    config: RwLock<BotConfig>,
    loaded_name: RwLock<String>,
    loaded_dir: RwLock<Option<PathBuf>>,
    bundled_lookup: RwLock<Option<BundledBotLookup>>,
    running: Arc<AtomicBool>,
    run_id: Arc<AtomicU64>,
    active_run: Mutex<Option<Arc<AtomicBool>>>,
    paused: Arc<AtomicBool>,
    index: Arc<AtomicUsize>,
}

impl Default for BotRunner {
    fn default() -> Self {
        Self {
            config: RwLock::new(BotConfig::default()),
            loaded_name: RwLock::new(String::new()),
            loaded_dir: RwLock::new(None),
            bundled_lookup: RwLock::new(None),
            running: Arc::new(AtomicBool::new(false)),
            run_id: Arc::new(AtomicU64::new(0)),
            active_run: Mutex::new(None),
            paused: Arc::new(AtomicBool::new(false)),
            index: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl BotRunner {
    pub fn load_config(&self, name: String, config: BotConfig) {
        self.stop();
        *self.loaded_name.write() = name;
        *self.config.write() = config;
        self.index.store(0, Ordering::Release);
    }

    pub fn update_config(&self, config: BotConfig) {
        *self.config.write() = config;
    }

    pub fn set_loaded_path(&self, path: Option<&Path>) {
        *self.loaded_dir.write() = path.and_then(|p| p.parent()).map(PathBuf::from);
    }

    pub fn loaded_dir(&self) -> Option<PathBuf> {
        self.loaded_dir.read().clone()
    }

    pub fn set_bundled_lookup(&self, lookup: BundledBotLookup) {
        *self.bundled_lookup.write() = Some(lookup);
    }

    pub fn lookup_bundled_bot(&self, file_path: &str, file_name: &str) -> Option<(String, &'static str)> {
        let guard = self.bundled_lookup.read();
        guard.as_ref().and_then(|f| f(file_path, file_name))
    }

    /// Updates the live loaded bot name & config in-place during `CmdLoadBot` / `CmdReturn`
    /// without stopping execution.
    pub fn sync_active_sub_bot(&self, name: String, config: BotConfig) {
        *self.loaded_name.write() = name;
        *self.config.write() = config;
    }

    pub fn set_quests(&self, quests: Vec<crate::gbot::QuestEntry>) {
        self.config.write().quests = quests;
    }

    pub fn set_drops(&self, drops: Vec<String>) {
        self.config.write().drops = drops;
    }

    pub fn set_enable_pickup(&self, enabled: bool) {
        self.config.write().enable_pickup = enabled;
    }

    pub fn set_boosts(&self, boosts: Vec<crate::gbot::BoostEntry>) {
        self.config.write().boosts = boosts;
    }

    /// Mirrors live gameplay options edited in the standalone Game Options window into the
    /// runner's `BotConfig` so Bot Manager's Options tab stays in sync.
    pub fn sync_game_options_from_live(&self, opts: &crate::options::BotOptions) {
        let mut cfg = self.config.write();
        cfg.infinite_attack_range = opts.infinite_range;
        cfg.provoke_monsters = opts.provoke_monsters;
        cfg.enemy_magnet = opts.enemy_magnet;
        cfg.lag_killer = opts.lag_killer;
        cfg.hide_players = opts.hide_players;
        cfg.disable_animations = opts.disable_animations;
        cfg.skip_cutscenes = opts.skip_cutscenes;
        cfg.walk_speed_enabled = opts.walk_speed_enabled;
        cfg.walk_speed = opts.walk_speed.clamp(1, 99);
        cfg.anti_counter = opts.anti_counter;
        cfg.follow_check = opts.follow_enabled;
        if opts.follow_enabled {
            cfg.follow_name = opts.follow_player.clone();
        }
    }

    pub fn config(&self) -> BotConfig {
        self.config.read().clone()
    }

    /// Borrows the live config under a short read lock without cloning.
    pub fn with_config<R>(&self, f: impl FnOnce(&BotConfig) -> R) -> R {
        let guard = self.config.read();
        f(&guard)
    }

    /// Returns whether the loaded bot has any commands (cheap check for UI frames).
    pub fn has_commands(&self) -> bool {
        !self.config.read().commands.is_empty()
    }

    /// Returns the number of loaded commands (cheap check for UI frames).
    pub fn command_count(&self) -> usize {
        self.config.read().commands.len()
    }

    pub fn loaded_name(&self) -> String {
        self.loaded_name.read().clone()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub fn current_index(&self) -> usize {
        self.index.load(Ordering::Acquire)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        if let Some(flag) = self.active_run.lock().take() {
            flag.store(false, Ordering::Release);
        }
    }

    /// Disables auto-relogin in the runner configuration (e.g. when Anti-Mod detects Game Staff).
    pub fn disable_auto_relogin(&self) {
        let mut cfg = self.config.write();
        cfg.auto_relogin = false;
        cfg.auto_relogin_any = false;
    }

    pub fn start(&self, bot: Arc<Bot>) {
        if self.running.swap(true, Ordering::AcqRel) {
            return;
        }
        self.paused.store(false, Ordering::Release);
        self.index.store(0, Ordering::Release);

        let my_run_id = self.run_id.fetch_add(1, Ordering::AcqRel) + 1;
        let run_flag = Arc::new(AtomicBool::new(true));
        *self.active_run.lock() = Some(run_flag.clone());

        let runner_running = self.running.clone();
        let runner_run_id = self.run_id.clone();
        let paused = self.paused.clone();
        let index = self.index.clone();
        let mut config = self.config.read().clone();

        // Spawn dedicated background Auto Pickup / Reject Drops thread so drops are collected
        // immediately even while the main runner is mid-fight inside `Kill for items` or `Delay`.
        {
            let d_bot = Arc::clone(&bot);
            let d_running = run_flag.clone();
            let d_paused = paused.clone();
            let _ = std::thread::Builder::new()
                .name("grimlite-drops".into())
                .spawn(move || {
                    while d_running.load(Ordering::Acquire) {
                        if !d_paused.load(Ordering::Acquire) && d_bot.is_logged_in() {
                            crate::commands::handle_drops_with_runner(&d_bot);
                        }
                        sleep_interruptible(400, &d_running);
                    }
                });
        }

        // Spawn dedicated background Boost checker (checks on start and every 10s, matching Grimlite-Li).
        {
            let b_bot = Arc::clone(&bot);
            let b_running = run_flag.clone();
            let b_paused = paused.clone();
            let _ = std::thread::Builder::new()
                .name("grimlite-boosts".into())
                .spawn(move || {
                    while b_running.load(Ordering::Acquire) {
                        if !b_paused.load(Ordering::Acquire) && b_bot.is_logged_in() {
                            let boosts = b_bot.runner.with_config(|cfg| cfg.boosts.clone());
                            if !boosts.is_empty() {
                                crate::commands::item::check_and_use_boosts(&b_bot, &boosts);
                            }
                        }
                        sleep_interruptible(10_000, &b_running);
                    }
                });
        }

        let _ = std::thread::Builder::new()
            .name("grimlite-runner".into())
            .spawn(move || {
                bot.logs.push_debug(format!(
                    "[Bot] Started ({} commands)",
                    config.commands.len()
                ));
                if !config.items.is_empty() && config.invent_on_start {
                    crate::commands::item::unbank_items(&bot, &config.items, Some(&run_flag));
                }

                // Prioritize accepting all configured quests BEFORE spawning the background
                // auto-quest turn-in loop or executing the first bot command (mirrors Grimlite-Li
                // `initQuestList` startup barrier).
                if run_flag.load(Ordering::Acquire) && !config.quests.is_empty() {
                    if let Some(flash) = bot.flash() {
                        crate::commands::quest::accept_all_quests_first(
                            &bot,
                            &flash,
                            &run_flag,
                            &config.quests,
                        );
                    }
                }

                // Spawn dedicated background Auto Quest List thread (mirrors Grimlite-Li `StartQuestList`).
                // Uses `QuestCoordinator` so accepts always take priority over turn-ins and never
                // collide with bot commands or Maid party quest commands.
                if run_flag.load(Ordering::Acquire) {
                    let q_bot = Arc::clone(&bot);
                    let q_running = run_flag.clone();
                    let q_paused = paused.clone();
                    let _ = std::thread::Builder::new()
                        .name("grimlite-quest-list".into())
                        .spawn(move || {
                            while q_running.load(Ordering::Acquire) {
                                if q_paused.load(Ordering::Acquire) || !q_bot.is_logged_in() {
                                    sleep_interruptible(300, &q_running);
                                    continue;
                                }
                                let (quests, exit_combat, bot_delay) = q_bot.runner.with_config(|cfg| {
                                    (
                                        cfg.quests.clone(),
                                        cfg.exit_combat_before_quest,
                                        cfg.bot_delay,
                                    )
                                });
                                if quests.is_empty() {
                                    sleep_interruptible(800, &q_running);
                                    continue;
                                }
                                let Some(flash) = q_bot.flash() else {
                                    sleep_interruptible(400, &q_running);
                                    continue;
                                };

                                crate::commands::quest::run_auto_quest_cycle(
                                    &q_bot,
                                    &flash,
                                    &q_running,
                                    &q_paused,
                                    &quests,
                                    exit_combat,
                                    bot_delay,
                                );

                                sleep_interruptible(1000, &q_running);
                            }
                        });
                }

                let mut vars = BotVars::default();
                let mut skill_cursor = 0usize;
                let mut active_skill_set = String::new();
                let mut call_stack: Vec<BotCallFrame> = Vec::new();
                let mut current_bot_dir = bot.runner.loaded_dir();

                while run_flag.load(Ordering::Acquire) {
                    if config.commands.is_empty() {
                        break;
                    }
                    // Keep runtime behavior flags synced with live UI edits while running.
                    {
                        let live = bot.runner.config.read();
                        config.auto_relogin = live.auto_relogin;
                        config.auto_relogin_any = live.auto_relogin_any;
                        config.server.clone_from(&live.server);
                        config.relog_delay = live.relog_delay;
                        config.restart_upon_death = live.restart_upon_death;
                        config.restart_on_afk = live.restart_on_afk;
                        config.bot_delay = live.bot_delay;
                        config.skill_delay = live.skill_delay;
                        config.anti_counter = live.anti_counter;
                        config.skip_delay_index_if = live.skip_delay_index_if;
                        config.drops.clone_from(&live.drops);
                        config.enable_pickup = live.enable_pickup;
                        config.enable_pickup_all = live.enable_pickup_all;
                        config.enable_pickup_ac_tagged = live.enable_pickup_ac_tagged;
                        config.enable_rejection = live.enable_rejection;
                    }
                    while paused.load(Ordering::Acquire) && run_flag.load(Ordering::Acquire) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    if !run_flag.load(Ordering::Acquire) {
                        break;
                    }

                    if !bot.is_logged_in() {
                        if !config.auto_relogin {
                            bot.logs
                                .push_debug("[Bot] Stopped (logged out, auto-relogin disabled)");
                            run_flag.store(false, Ordering::Release);
                            break;
                        }
                        if perform_auto_relogin(&bot, &config, &run_flag) {
                            // Re-accept configured quests before resuming command #0 after relogin.
                            let live_quests = bot.runner.with_config(|cfg| cfg.quests.clone());
                            if !live_quests.is_empty()
                                && let Some(flash) = bot.flash()
                            {
                                crate::commands::quest::accept_all_quests_first(
                                    &bot,
                                    &flash,
                                    &run_flag,
                                    &live_quests,
                                );
                            }
                            index.store(0, Ordering::Release);
                        } else {
                            sleep_interruptible(1000, &run_flag);
                        }
                        continue;
                    }

                    // Death handling (mirrors Grimlite-Li Bot.cs lines 223-232)
                    let is_dead = bot.read_player(|p| p.max_hp > 0 && (!p.alive || p.hp <= 0));
                    if is_dead {
                        bot.logs.push_debug("[Bot] Player died — waiting to respawn...");
                        let _provoke_guard = bot.options.pause_provoke();
                        if let Some(flash) = bot.flash() {
                            let _ = flash.call_bool("setSpawnPoint", &[]);
                        }
                        for _ in 0..20 {
                            if !run_flag.load(Ordering::Acquire) || !bot.is_logged_in() {
                                break;
                            }
                            sleep_interruptible(500, &run_flag);
                            if bot.read_player(|p| p.alive && p.hp > 0) {
                                break;
                            }
                        }
                        sleep_interruptible(1000, &run_flag);
                        drop(_provoke_guard);
                        if config.restart_upon_death {
                            bot.logs.push_debug("[Bot] Respawned — restarting bot");
                            index.store(0, Ordering::Release);
                        } else {
                            let cur = index.load(Ordering::Acquire);
                            index.store(cur.saturating_sub(1), Ordering::Release);
                        }
                        continue;
                    }

                    let idx = index.load(Ordering::Acquire);
                    if idx >= config.commands.len() {
                        index.store(0, Ordering::Release);
                        continue;
                    }

                    let Some(flash) = bot.flash() else {
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    };

                    // Relogin or restart on AFK (mirrors Grimlite-Li chkAFK / chkRestartAFK)
                    if (config.auto_relogin && config.auto_relogin_any) || config.restart_on_afk {
                        let is_afk = bot.state.is_afk()
                            || flash.call_bool("IsAfk", &[]).unwrap_or(false);
                        if is_afk {
                            bot.state.set_afk(false);
                            if config.auto_relogin && config.auto_relogin_any {
                                bot.logs.push_debug("[Bot] Player AFK — logging out for auto-relogin");
                                let _ = flash.call_bool("logout", &[]);
                                sleep_interruptible(1500, &run_flag);
                                continue;
                            } else if config.restart_on_afk {
                                bot.logs.push_debug("[Bot] Player AFK — restarting bot");
                                let (cell, pad) =
                                    bot.read_player(|p| (p.cell.clone(), p.pad.clone()));
                                if !cell.is_empty() && !pad.is_empty() {
                                    let _ = flash.call_bool(
                                        "moveToCell",
                                        &[
                                            crate::host::FlashArg::from(cell.as_str()),
                                            crate::host::FlashArg::from(pad.as_str()),
                                        ],
                                    );
                                }
                                index.store(0, Ordering::Release);
                                sleep_interruptible(600, &run_flag);
                                continue;
                            }
                        }
                    }

                    handle_drops_with_runner(&bot);

                    let cmd = config.commands[idx].clone();
                    let next_idx = {
                        let mut ctx = CommandContext {
                            bot: &bot,
                            flash: &flash,
                            config: &mut config,
                            idx,
                            vars: &mut vars,
                            skill_cursor: &mut skill_cursor,
                            active_skill_set: &mut active_skill_set,
                            call_stack: &mut call_stack,
                            current_bot_dir: &mut current_bot_dir,
                            running: &run_flag,
                            username: bot.read_player(|p| p.username.clone()),
                        };
                        execute_command(&mut ctx, &cmd)
                    };
                    index.store(next_idx, Ordering::Release);

                    let skip_delay = config.skip_delay_index_if
                        && matches!(
                            cmd,
                            crate::gbot::BotCommand::Statement { .. }
                                | crate::gbot::BotCommand::Index { .. }
                                | crate::gbot::BotCommand::Label { .. }
                                | crate::gbot::BotCommand::GotoLabel { .. }
                                | crate::gbot::BotCommand::Blank { .. }
                                | crate::gbot::BotCommand::SkillSet { .. }
                        );
                    if !skip_delay {
                        let delay = config.bot_delay.max(50);
                        sleep_interruptible(delay, &run_flag);
                    }
                }
                run_flag.store(false, Ordering::Release);
                if runner_run_id.load(Ordering::Acquire) == my_run_id {
                    runner_running.store(false, Ordering::Release);
                }
                let final_cfg = bot.runner.config();
                if !final_cfg.items.is_empty() && final_cfg.bank_on_stop && bot.is_logged_in() {
                    let _provoke_guard = bot.options.pause_provoke();
                    if let Some(flash) = bot.flash() {
                        let (state, cell, pad) = bot.read_player(|p| {
                            (
                                p.state,
                                p.cell.clone(),
                                if p.pad.is_empty() {
                                    "Spawn".to_string()
                                } else {
                                    p.pad.clone()
                                },
                            )
                        });
                        if state == 2 {
                            let _ = flash.call_bool("cancelAutoAttack", &[]);
                            let _ = flash.call_bool("cancelTarget", &[]);
                        }
                        if !cell.is_empty() {
                            let _ = flash.call_bool(
                                "moveToCell",
                                &[
                                    crate::host::FlashArg::from(cell.as_str()),
                                    crate::host::FlashArg::from(pad.as_str()),
                                ],
                            );
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2000));
                    crate::commands::item::banking_items(&bot, &final_cfg.items);
                }
                bot.logs.push_debug("[Bot] Stopped");
            });
    }
}

/// Auto-relogin sequence matching Grimlite-Li `Grimoire/Tools/AutoRelogin.cs`.
fn perform_auto_relogin(bot: &Arc<Bot>, config: &BotConfig, running: &Arc<AtomicBool>) -> bool {
    let Some(flash) = bot.flash() else {
        return false;
    };
    let server = if config.server.trim().is_empty() {
        "Artix"
    } else {
        config.server.trim()
    };
    bot.logs
        .push_debug(format!("[AutoRelogin] Reconnecting to `{server}`..."));

    // Temporarily disable visual options during relogin without clobbering unrelated live toggles.
    let _provoke_guard = bot.options.pause_provoke();
    let mut disabled_lag_killer = false;
    let mut disabled_animations = false;
    let mut disabled_hide_players = false;
    bot.options.update(|o| {
        if o.lag_killer {
            o.lag_killer = false;
            disabled_lag_killer = true;
        }
        if o.disable_animations {
            o.disable_animations = false;
            disabled_animations = true;
        }
        if o.hide_players {
            o.hide_players = false;
            disabled_hide_players = true;
        }
    });
    let restore_visuals = || {
        if disabled_lag_killer || disabled_animations || disabled_hide_players {
            bot.options.update(|o| {
                if disabled_lag_killer {
                    o.lag_killer = true;
                }
                if disabled_animations {
                    o.disable_animations = true;
                }
                if disabled_hide_players {
                    o.hide_players = true;
                }
            });
        }
    };

    // 1. Wait if temporarily kicked (up to 65s)
    for _ in 0..130 {
        if !running.load(Ordering::Acquire) {
            restore_visuals();
            return false;
        }
        let kicked = flash
            .call_bool("isTemporarilyKicked", &[])
            .unwrap_or(false);
        if !kicked {
            break;
        }
        sleep_interruptible(500, running);
    }
    if !running.load(Ordering::Acquire) {
        restore_visuals();
        return false;
    }

    // 2. Clear cached server list before triggering fresh HTTP authentication
    let _ = flash.call_bool("resetServers", &[]);

    // 3. Trigger Flash Login (full HTTP re-authentication from scratch)
    if !flash.call_bool("relogin", &[]).unwrap_or(false) {
        bot.logs.push_debug(
            "[AutoRelogin] Re-authentication failed (missing credentials or login screen)",
        );
        restore_visuals();
        return false;
    }

    // 4. Wait for server list to load from fresh auth response (up to 30s)
    let mut loaded = false;
    for _ in 0..60 {
        if !running.load(Ordering::Acquire) {
            restore_visuals();
            return false;
        }
        if flash.call_bool("areServersLoaded", &[]).unwrap_or(false) {
            loaded = true;
            break;
        }
        sleep_interruptible(500, running);
    }
    if !loaded || !running.load(Ordering::Acquire) {
        bot.logs
            .push_debug("[AutoRelogin] Timed out waiting for server list");
        restore_visuals();
        return false;
    }

    // 5. Connect to configured server
    let _ = flash.call_bool("connectServer", &[crate::host::FlashArg::from(server)]);

    // 6. Wait until logged in and map finished loading (up to 40s)
    let mut connected = false;
    for _ in 0..80 {
        if !running.load(Ordering::Acquire) {
            restore_visuals();
            return false;
        }
        let logged_in = flash.call_bool("isLoggedIn", &[]).unwrap_or(false);
        let map_loading = flash.call_bool("isMapLoading", &[]).unwrap_or(true);
        if logged_in && !map_loading {
            connected = true;
            break;
        }
        sleep_interruptible(500, running);
    }
    if !connected {
        bot.logs
            .push_debug(format!("[AutoRelogin] Failed to connect to `{server}`"));
        restore_visuals();
        return false;
    }

    // 6. Wait configured relog delay before restarting bot
    let delay = config.relog_delay.clamp(1000, 20_000);
    sleep_interruptible(delay, running);

    // 8. Restore visual options
    restore_visuals();

    bot.logs
        .push_debug(format!("[AutoRelogin] Connected to `{server}`"));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_vars_and_math_expressions() {
        let mut vars = BotVars::default();
        vars.strings.insert("map".into(), "yulgar".into());
        vars.ints.insert("a".into(), 6);
        vars.ints.insert("b".into(), 4);

        assert_eq!(
            vars.resolve("Hello {PLAYERNAME}", "Questwalker"),
            "Hello Questwalker"
        );
        assert_eq!(vars.resolve("[map]-1", "Questwalker"), "yulgar-1");
        assert_eq!(vars.resolve("[a] + [b] * 2", "Questwalker"), "14");
    }
}
