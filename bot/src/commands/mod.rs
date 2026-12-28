//! Modular Grimlite-Li command executors mirroring `Grimoire/Botting/Commands/`.

pub mod combat;
pub mod item;
pub mod map;
pub mod misc;
pub mod quest;
pub mod statements;

use crate::Bot;
use crate::flash::Flash;
use crate::gbot::{BotCommand, BotConfig};
use crate::host::FlashArg;
use crate::runner::{BotCallFrame, BotVars};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Shared execution context passed to every command handler (eliminates parameter sprawl).
pub struct CommandContext<'a> {
    pub bot: &'a Bot,
    pub flash: &'a Flash,
    pub config: &'a mut BotConfig,
    pub idx: usize,
    pub vars: &'a mut BotVars,
    pub skill_cursor: &'a mut usize,
    pub active_skill_set: &'a mut String,
    pub call_stack: &'a mut Vec<BotCallFrame>,
    pub current_bot_dir: &'a mut Option<PathBuf>,
    pub running: &'a AtomicBool,
    pub username: String,
}

impl<'a> CommandContext<'a> {
    pub fn resolve(&self, input: &str) -> String {
        self.vars.resolve(input, &self.username)
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Returns `true` while the bot is running, logged in, alive, and not pending an AFK action.
    /// Long-running combat loops use this so death, logout, or AFK immediately returns control
    /// to the runner loop instead of stalling inside a command.
    pub fn is_alive_and_logged_in(&self) -> bool {
        if !self.is_running() || !self.bot.is_logged_in() {
            return false;
        }
        let alive = self.bot.read_player(|p| p.max_hp <= 0 || (p.alive && p.hp > 0));
        if !alive {
            return false;
        }
        if ((self.config.auto_relogin && self.config.auto_relogin_any)
            || self.config.restart_on_afk)
            && self.bot.state.is_afk()
        {
            return false;
        }
        while self.is_running() && self.bot.runner.is_paused() {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.is_running()
    }

    pub fn sleep(&self, ms: u64) {
        sleep_interruptible(ms, self.running);
        while self.is_running() && self.bot.runner.is_paused() {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn handle_drops(&self) {
        handle_drops_with_runner(self.bot);
    }

    /// Polls `pred` every `interval_ms` until it returns `true`, `timeout_ms` elapses, or bot stops.
    pub fn wait_until(&self, timeout_ms: u64, interval_ms: u64, mut pred: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        let timeout = Duration::from_millis(timeout_ms);
        while self.is_running() {
            if pred() {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            self.sleep(interval_ms.max(25));
        }
        false
    }

    /// AQW `intState == 2` means the player is currently in combat.
    pub fn is_in_combat(&self) -> bool {
        self.bot.read_player(|p| p.state == 2)
    }

    /// Unified SSOT exit-combat flow (no `Blank` cell):
    /// - Provoke active: pause provoke -> cancel auto-attack & target -> jump to current cell -> wait 2s.
    /// - Without provoke: cancel auto-attack & target -> jump to current cell -> wait 1s.
    ///
    /// Returns a [`crate::options::ProvokePauseGuard`] when provoke is active so callers (such as
    /// `Join`, `Rest`, or shop/bank) keep periodic `aggroMonsters` paused until the follow-up
    /// action completes. When `force` is `false`, returns immediately if not in combat and
    /// provoke is disabled.
    pub fn exit_combat(&self, force: bool) -> Option<crate::options::ProvokePauseGuard<'a>> {
        exit_combat_direct(self.bot, self.flash, self.running, force)
    }
}

/// Shared SSOT exit-combat helper:
/// - **Provoke active**: pause provoke -> cancel auto-attack & target -> jump to current cell -> wait 2000ms.
/// - **Without provoke**: cancel auto-attack & target -> jump to current cell -> wait 1000ms.
pub(crate) fn exit_combat_direct<'a>(
    bot: &'a Bot,
    flash: &Flash,
    running: &AtomicBool,
    force: bool,
) -> Option<crate::options::ProvokePauseGuard<'a>> {
    let provoke_active = bot.options.get().provoke_monsters;
    let in_combat = bot.read_player(|p| p.state == 2);
    if !force && !provoke_active && !in_combat {
        return None;
    }

    let guard = provoke_active.then(|| bot.options.pause_provoke());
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

    sleep_interruptible(exit_combat_wait_ms(provoke_active), running);
    guard
}

pub(crate) fn exit_combat_wait_ms(provoke_active: bool) -> u64 {
    if provoke_active { 2000 } else { 1000 }
}

pub fn sleep_interruptible(ms: u64, running: &AtomicBool) {
    if ms == 0 {
        return;
    }
    let deadline = Instant::now() + Duration::from_millis(ms);
    while running.load(Ordering::Acquire) {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if remaining.is_zero() {
            break;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
    }
}

/// Per-item `getDrop` cooldown matching Grimlite-Li `DropStack.cs` (3000ms).
pub const DROP_PICKUP_COOLDOWN: Duration = Duration::from_millis(3000);

/// Sends `%xt%zm%getDrop%{room_id}%{item_id}%` if `room_id > 0` and the item is not cooling down.
pub fn send_get_drop(bot: &Bot, item_id: i32) -> bool {
    let room_id = bot.state.room_id();
    if room_id <= 0 || item_id <= 0 {
        return false;
    }
    if !bot.state.try_acquire_drop_pickup(item_id, DROP_PICKUP_COOLDOWN) {
        return false;
    }
    let _ = bot
        .capture
        .send_to_server(&format!("%xt%zm%getDrop%{room_id}%{item_id}%"));
    true
}

enum DropAction {
    Pickup { id: i32 },
    Reject { id: i32, name: String },
}

fn plan_drops(bot: &Bot, config: &BotConfig) -> Vec<DropAction> {
    if !config.enable_pickup
        && !config.enable_pickup_all
        && !config.enable_pickup_ac_tagged
        && !config.enable_rejection
    {
        return Vec::new();
    }
    let room_id = bot.state.room_id();
    bot.state
        .drop_list()
        .into_iter()
        .filter_map(|drop| {
            let drop_name = drop.name.trim();
            let in_whitelist = config
                .drops
                .iter()
                .any(|d| d.trim().eq_ignore_ascii_case(drop_name));
            let want_pickup = config.enable_pickup_all
                || (config.enable_pickup_ac_tagged && drop.is_ac)
                || (config.enable_pickup && in_whitelist);
            if want_pickup {
                (room_id > 0).then_some(DropAction::Pickup { id: drop.id })
            } else if config.enable_rejection && !in_whitelist {
                Some(DropAction::Reject {
                    id: drop.id,
                    name: drop.name,
                })
            } else {
                None
            }
        })
        .collect()
}

fn apply_drops(bot: &Bot, actions: Vec<DropAction>) {
    for action in actions {
        match action {
            DropAction::Pickup { id } => {
                send_get_drop(bot, id);
            }
            DropAction::Reject { id, name } => {
                bot.state.remove_drop(id);
                if let Some(flash) = bot.flash() {
                    let _ = flash.call_bool(
                        "rejectDrop",
                        &[FlashArg::from(name.as_str()), FlashArg::from(id.to_string())],
                    );
                }
            }
        }
    }
}

/// Runs drop pickup/rejection against the runner's live config without cloning `BotConfig`.
/// The config read lock is only held while planning packets, never across Flash calls.
pub fn handle_drops_with_runner(bot: &Bot) {
    let actions = bot.runner.with_config(|cfg| plan_drops(bot, cfg));
    apply_drops(bot, actions);
}

pub fn handle_drops(bot: &Bot, config: &BotConfig) {
    let actions = plan_drops(bot, config);
    apply_drops(bot, actions);
}

/// Dispatches a `BotCommand` to its category module and returns the next command index.
pub fn execute_command(ctx: &mut CommandContext<'_>, cmd: &BotCommand) -> usize {
    match cmd {
        // Combat
        BotCommand::Kill { .. }
        | BotCommand::KillFor { .. }
        | BotCommand::ShortHunt { .. }
        | BotCommand::QuestHunt { .. }
        | BotCommand::Attack { .. }
        | BotCommand::UseSkill { .. }
        | BotCommand::SkillSet { .. }
        | BotCommand::Rest { .. }
        | BotCommand::CancelTarget => combat::execute(ctx, cmd),

        // Map
        BotCommand::Join { .. }
        | BotCommand::MoveToCell { .. }
        | BotCommand::Walk { .. }
        | BotCommand::SetSpawn
        | BotCommand::Yulgar => map::execute(ctx, cmd),

        // Item
        BotCommand::GetDrop { .. }
        | BotCommand::LoadShop { .. }
        | BotCommand::Buy { .. }
        | BotCommand::Sell { .. }
        | BotCommand::Equip { .. }
        | BotCommand::BankTransfer { .. }
        | BotCommand::MapItem { .. }
        | BotCommand::Whitelist { .. } => item::execute(ctx, cmd),

        // Quest
        BotCommand::AcceptQuest { .. }
        | BotCommand::CompleteQuest { .. }
        | BotCommand::AddQuestList { .. }
        | BotCommand::RemoveQuestList { .. } => quest::execute(ctx, cmd),

        // Conditional Statements
        BotCommand::Statement {
            kind,
            value1,
            value2,
        } => {
            let v1 = ctx.resolve(value1);
            let v2 = ctx.resolve(value2);
            if statements::evaluate(ctx, kind, &v1, &v2) {
                ctx.idx + 1
            } else {
                ctx.idx + 2
            }
        }

        // Misc & fallback
        _ => misc::execute(ctx, cmd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::state::DropItem;

    #[test]
    fn plan_drops_trims_whitelist_and_guards_room_id() {
        let bot = Bot::new();
        bot.state.drops.write().insert(
            42,
            DropItem {
                id: 42,
                name: "Diamond of Nulgath".to_string(),
                qty: 1,
                is_ac: true,
                category: "Item".to_string(),
            },
        );
        let mut cfg = BotConfig::default();
        cfg.enable_pickup = true;
        cfg.enable_rejection = true;
        cfg.drops = vec!["  diamond of nulgath  ".to_string()];

        // room_id == 0: must not emit Pickup or Reject for whitelisted item
        *bot.state.room_id.write() = 0;
        let actions = plan_drops(&bot, &cfg);
        assert!(actions.is_empty());

        // room_id > 0: emits Pickup for trimmed case-insensitive match
        *bot.state.room_id.write() = 1234;
        let actions = plan_drops(&bot, &cfg);
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], DropAction::Pickup { id: 42 }));
    }

    #[test]
    fn exit_combat_uses_current_cell_and_respects_provoke_timing() {
        use crate::game::state::PlayerSnapshot;
        use crate::host::{BotError, FlashHost};
        use parking_lot::Mutex;
        use std::sync::Arc;

        struct RecordingHost {
            events: Mutex<Vec<String>>,
        }

        impl FlashHost for RecordingHost {
            fn call(&self, name: &str, args: &[FlashArg]) -> Result<String, BotError> {
                let formatted = if args.is_empty() {
                    name.to_string()
                } else {
                    let joined: Vec<String> = args
                        .iter()
                        .map(|a| match a {
                            FlashArg::Null => "null".to_string(),
                            FlashArg::String(s) => s.clone(),
                            FlashArg::Number(n) => n.to_string(),
                            FlashArg::Bool(b) => b.to_string(),
                            FlashArg::Json(v) => v.to_string(),
                        })
                        .collect();
                    format!("{name}:{}", joined.join(","))
                };
                self.events.lock().push(formatted);
                Ok("true".to_string())
            }
        }

        let host = Arc::new(RecordingHost {
            events: Mutex::new(Vec::new()),
        });
        let bot = Bot::new();
        bot.state.update_player(PlayerSnapshot {
            logged_in: true,
            alive: true,
            hp: 1000,
            max_hp: 1000,
            state: 2,
            cell: "r5".into(),
            pad: "Left".into(),
            map: "icestormarena".into(),
            ..Default::default()
        });
        bot.set_host(host.clone());
        let flash = bot.flash().unwrap();
        let running = AtomicBool::new(true);

        assert_eq!(exit_combat_wait_ms(false), 1000);
        assert_eq!(exit_combat_wait_ms(true), 2000);

        // 1. Without provoke: cancelAutoAttack -> cancelTarget -> moveToCell(r5,Left) -> wait >= 1s
        bot.options.update(|o| o.provoke_monsters = false);
        let t0 = Instant::now();
        let guard = exit_combat_direct(&bot, &flash, &running, false);
        let elapsed_no_provoke = t0.elapsed();
        assert!(guard.is_none());
        assert!(!bot.options.is_provoke_paused());
        assert!(
            elapsed_no_provoke >= Duration::from_millis(950),
            "expected >= 1s wait without provoke, got {elapsed_no_provoke:?}"
        );
        assert_eq!(
            *host.events.lock(),
            vec!["cancelAutoAttack", "cancelTarget", "moveToCell:r5,Left"]
        );

        // 2. With provoke active: pause provoke -> cancelAutoAttack -> cancelTarget -> moveToCell(r5,Left) -> wait >= 2s
        host.events.lock().clear();
        bot.options.update(|o| o.provoke_monsters = true);
        let t1 = Instant::now();
        let guard = exit_combat_direct(&bot, &flash, &running, false);
        let elapsed_provoke = t1.elapsed();
        assert!(guard.is_some());
        assert!(bot.options.is_provoke_paused());
        assert!(!bot.options.effective_provoke_monsters(true, true));
        assert!(
            elapsed_provoke >= Duration::from_millis(1950),
            "expected >= 2s wait with provoke, got {elapsed_provoke:?}"
        );
        assert_eq!(
            *host.events.lock(),
            vec!["cancelAutoAttack", "cancelTarget", "moveToCell:r5,Left"]
        );
        drop(guard);
        assert!(!bot.options.is_provoke_paused());
        assert!(bot.options.effective_provoke_monsters(true, true));
    }
}
