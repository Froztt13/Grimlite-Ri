//! Quest commands & SSOT quest coordinator: AcceptQuest, CompleteQuest, and Auto Quest List
//! synchronization (aligned with Grimlite-Li `CmdAcceptQuest`, `CmdCompleteQuest`, `StartQuestList`).

use super::CommandContext;
use crate::Bot;
use crate::flash::Flash;
use crate::gbot::{BotCommand, QuestEntry};
use crate::host::FlashArg;
use parking_lot::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Pacing delay (ms) between quest accepts during batch/initial acceptance to avoid AQW rate-limiting.
pub const ACCEPT_QUEST_INTERVAL_MS: u64 = 500;

#[derive(Default)]
struct QuestQueueState {
    busy: bool,
    waiting_accepts: usize,
}

/// Single-source-of-truth coordinator that serializes all quest Flash operations across
/// `grimlite-quest-list`, `grimlite-runner` commands, Maid party commands (`.acc`/`.turnin`),
/// and Lua plugins — strictly prioritizing quest acceptance over turn-ins.
#[derive(Default)]
pub struct QuestCoordinator {
    state: Mutex<QuestQueueState>,
    cv: Condvar,
}

pub(crate) struct QuestGuard<'a> {
    coordinator: &'a QuestCoordinator,
}

impl Drop for QuestGuard<'_> {
    fn drop(&mut self) {
        let mut st = self.coordinator.state.lock();
        st.busy = false;
        self.coordinator.cv.notify_all();
    }
}

impl QuestCoordinator {
    /// Returns `true` if at least one accept operation is currently waiting to acquire access.
    pub fn has_pending_accepts(&self) -> bool {
        self.state.lock().waiting_accepts > 0
    }

    /// Acquires exclusive quest execution access with **accept priority** (never waits behind
    /// pending turn-ins). Returns `None` if `running` becomes `false` while waiting.
    pub(crate) fn acquire_accept(&self, running: &AtomicBool) -> Option<QuestGuard<'_>> {
        let mut st = self.state.lock();
        st.waiting_accepts += 1;
        while st.busy {
            if !running.load(Ordering::Acquire) {
                st.waiting_accepts -= 1;
                self.cv.notify_all();
                return None;
            }
            self.cv.wait_for(&mut st, Duration::from_millis(50));
        }
        st.waiting_accepts -= 1;
        st.busy = true;
        Some(QuestGuard { coordinator: self })
    }

    /// Acquires exclusive quest execution access for a turn-in, yielding whenever any accept
    /// operation is waiting so accepting quests always takes priority.
    pub(crate) fn acquire_complete(&self, running: &AtomicBool) -> Option<QuestGuard<'_>> {
        let mut st = self.state.lock();
        while st.busy || st.waiting_accepts > 0 {
            if !running.load(Ordering::Acquire) {
                return None;
            }
            self.cv.wait_for(&mut st, Duration::from_millis(50));
        }
        st.busy = true;
        Some(QuestGuard { coordinator: self })
    }
}

pub fn execute(ctx: &mut CommandContext<'_>, cmd: &BotCommand) -> usize {
    match cmd {
        BotCommand::AcceptQuest { quest_id } => {
            accept_quest(ctx, *quest_id);
        }
        BotCommand::CompleteQuest {
            quest_id,
            item_id,
            qty,
        } => {
            complete_quest(ctx, *quest_id, *item_id, *qty);
        }
        BotCommand::AddQuestList { quest_id, item_id } => {
            if *quest_id > 0 {
                // Accept first before publishing to the background auto-quest list so the
                // background thread does not race with the initial accept.
                accept_quest(ctx, *quest_id);
                if !ctx.config.quests.iter().any(|q| q.id == *quest_id) {
                    ctx.config.quests.push(QuestEntry {
                        id: *quest_id,
                        item_id: (*item_id > 0).then(|| item_id.to_string()),
                        safe_relogin: false,
                    });
                    ctx.bot.runner.set_quests(ctx.config.quests.clone());
                }
            }
        }
        BotCommand::RemoveQuestList { quest_id } => {
            ctx.config.quests.retain(|q| q.id != *quest_id);
            ctx.bot.runner.set_quests(ctx.config.quests.clone());
        }
        _ => {}
    }
    ctx.idx + 1
}

/// Returns `true` when the player is logged in, alive, and not transitioning maps.
pub fn is_ready_for_quest_ops(bot: &Bot, flash: &Flash, running: &AtomicBool) -> bool {
    if !running.load(Ordering::Acquire) || !bot.is_logged_in() {
        return false;
    }
    let snap = bot.player_snapshot();
    if snap.max_hp > 0 && (!snap.alive || snap.hp <= 0) {
        return false;
    }
    !flash.call_bool("isMapLoading", &[]).unwrap_or(false)
}

/// Waits up to `timeout_ms` if the client is currently loading a map; returns `false`
/// immediately if stopped, logged out, or dead.
fn wait_if_map_loading(bot: &Bot, flash: &Flash, running: &AtomicBool, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while running.load(Ordering::Acquire) {
        if !bot.is_logged_in() {
            return false;
        }
        let snap = bot.player_snapshot();
        if snap.max_hp > 0 && (!snap.alive || snap.hp <= 0) {
            return false;
        }
        if !flash.call_bool("isMapLoading", &[]).unwrap_or(false) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep_interruptible(running, 150);
    }
    false
}

/// Shared SSOT quest acceptance matching Grimlite-Li `CmdAcceptQuest.cs`:
/// 1. Serialize under `QuestCoordinator` with accept priority.
/// 2. Skip immediately if already in progress.
/// 3. Load quest only if not yet loaded in `questTree`, waiting up to 3s.
/// 4. Skip non-repeatable quests whose progression requirement is already satisfied.
/// 5. Retry `acceptQuest` up to 4 times only while `!isQuestInProgress`.
pub fn accept_quest(ctx: &CommandContext<'_>, quest_id: i32) {
    accept_quest_direct(ctx.bot, ctx.flash, ctx.running, quest_id);
}

pub fn accept_quest_direct(bot: &Bot, flash: &Flash, running: &AtomicBool, quest_id: i32) {
    if quest_id <= 0 || !wait_if_map_loading(bot, flash, running, 5000) {
        return;
    }
    let Some(_guard) = bot.quest_coordinator.acquire_accept(running) else {
        return;
    };
    if !is_ready_for_quest_ops(bot, flash, running) {
        return;
    }
    accept_quest_locked(bot, flash, running, quest_id);
}

/// Accepts all unaccepted quests in `quest_ids` sequentially under a single accept-priority lock
/// with a `500ms` pacing delay per accepted quest so every quest is in progress before any
/// turn-ins or bot commands run.
pub fn accept_quest_ids_first(
    bot: &Bot,
    flash: &Flash,
    running: &AtomicBool,
    quest_ids: &[i32],
) {
    let valid_ids: Vec<i32> = quest_ids.iter().copied().filter(|&id| id > 0).collect();
    if valid_ids.is_empty() || !wait_if_map_loading(bot, flash, running, 5000) {
        return;
    }
    let Some(_guard) = bot.quest_coordinator.acquire_accept(running) else {
        return;
    };
    for id in valid_ids {
        if !wait_if_map_loading(bot, flash, running, 5000) {
            break;
        }
        if accept_quest_locked(bot, flash, running, id) {
            sleep_interruptible(running, ACCEPT_QUEST_INTERVAL_MS);
        }
    }
}

/// Accepts all configured quests in `quests` before bot commands or background turn-ins execute.
pub fn accept_all_quests_first(
    bot: &Bot,
    flash: &Flash,
    running: &AtomicBool,
    quests: &[QuestEntry],
) {
    let ids: Vec<i32> = quests.iter().map(|q| q.id).collect();
    accept_quest_ids_first(bot, flash, running, &ids);
}

/// Executes one prioritized Auto Quest List cycle:
/// - **Phase 1 (Accept First)**: Accepts every unaccepted quest in `quests` under accept priority
///   before any turn-in is attempted.
/// - **Phase 2 (Complete + Re-Accept)**: Turns in completable quests one by one (yielding if any
///   other thread requests a quest accept) and immediately re-accepts each completed quest.
pub fn run_auto_quest_cycle(
    bot: &Bot,
    flash: &Flash,
    running: &AtomicBool,
    paused: &AtomicBool,
    quests: &[QuestEntry],
    exit_combat_before_quest: bool,
    bot_delay: u64,
) {
    if quests.is_empty()
        || paused.load(Ordering::Acquire)
        || !is_ready_for_quest_ops(bot, flash, running)
    {
        return;
    }

    // Phase 1: strictly prioritize accepting all unaccepted quests first.
    let unaccepted: Vec<i32> = quests
        .iter()
        .filter(|q| q.id > 0)
        .filter(|q| {
            !flash
                .call_bool("isQuestInProgress", &[FlashArg::from(q.id)])
                .unwrap_or(false)
        })
        .map(|q| q.id)
        .collect();

    if !unaccepted.is_empty() {
        let Some(_guard) = bot.quest_coordinator.acquire_accept(running) else {
            return;
        };
        let total = unaccepted.len();
        for (idx, id) in unaccepted.into_iter().enumerate() {
            if paused.load(Ordering::Acquire) || !is_ready_for_quest_ops(bot, flash, running) {
                return;
            }
            if accept_quest_locked(bot, flash, running, id) && idx + 1 < total {
                sleep_interruptible(running, ACCEPT_QUEST_INTERVAL_MS);
            }
        }
    }

    // Phase 2: turn in completable quests and immediately re-accept each one.
    // Yield immediately if another thread (bot command or Maid `.acc`) is waiting to accept.
    for q in quests {
        if q.id <= 0
            || paused.load(Ordering::Acquire)
            || !is_ready_for_quest_ops(bot, flash, running)
            || bot.quest_coordinator.has_pending_accepts()
        {
            break;
        }
        if !flash
            .call_bool("canCompleteQuest", &[FlashArg::from(q.id)])
            .unwrap_or(false)
        {
            continue;
        }

        let Some(_guard) = bot.quest_coordinator.acquire_complete(running) else {
            break;
        };
        if paused.load(Ordering::Acquire) || !is_ready_for_quest_ops(bot, flash, running) {
            break;
        }
        let item_id = q
            .item_id
            .as_deref()
            .and_then(|s| s.trim().parse::<i32>().ok())
            .unwrap_or(-1);
        let completed = complete_quest_locked(
            bot,
            flash,
            running,
            q.id,
            item_id,
            1,
            exit_combat_before_quest,
            bot_delay,
        );
        if completed
            && !paused.load(Ordering::Acquire)
            && is_ready_for_quest_ops(bot, flash, running)
        {
            // Wait briefly for the server to clear quest progress before re-accepting.
            let _ = wait_until(running, 1200, 120, || {
                !flash
                    .call_bool("isQuestInProgress", &[FlashArg::from(q.id)])
                    .unwrap_or(true)
            });
            accept_quest_locked(bot, flash, running, q.id);
        }
    }
}

fn accept_quest_locked(bot: &Bot, flash: &Flash, running: &AtomicBool, quest_id: i32) -> bool {
    if quest_id <= 0 || !running.load(Ordering::Acquire) {
        return false;
    }

    if flash
        .call_bool("isQuestInProgress", &[FlashArg::from(quest_id)])
        .unwrap_or(false)
    {
        return false;
    }

    let loaded = flash
        .call_bool("isQuestLoaded", &[FlashArg::from(quest_id)])
        .unwrap_or(false);
    if !loaded {
        let _ = flash.call_bool("loadQuest", &[FlashArg::from(quest_id)]);
        let ok = wait_until(running, 3000, 150, || {
            flash
                .call_bool("isQuestLoaded", &[FlashArg::from(quest_id)])
                .unwrap_or(false)
        });
        if !ok {
            bot.logs.push_debug(format!(
                "[Quest] Failed to accept {quest_id}: quest not loaded"
            ));
            return false;
        }
    }

    if flash
        .call_bool("isQuestCompletedOnce", &[FlashArg::from(quest_id)])
        .unwrap_or(false)
    {
        bot.logs.push_debug(format!(
            "[Quest] Skipping non-repeatable quest {quest_id} (already completed)"
        ));
        return false;
    }

    let mut sent = false;
    for _ in 0..4 {
        if !running.load(Ordering::Acquire) {
            break;
        }
        if flash
            .call_bool("isQuestInProgress", &[FlashArg::from(quest_id)])
            .unwrap_or(false)
        {
            break;
        }
        let _ = flash.call_bool("acceptQuest", &[FlashArg::from(quest_id)]);
        sent = true;
        if wait_until(running, 700, 140, || {
            flash
                .call_bool("isQuestInProgress", &[FlashArg::from(quest_id)])
                .unwrap_or(false)
        }) {
            break;
        }
    }
    sent
}

/// Shared SSOT quest turn-in:
/// 1. Serialize under `QuestCoordinator` (yielding to any pending accept operations).
/// 2. Verify `canCompleteQuest` inside the lock to prevent duplicate turn-ins.
/// 3. Complete directly in-combat without leaving combat or pausing/mutating `provoke_monsters`,
///    even if a legacy `.gbot` has `ExitCombatBeforeQuest: true` (AQW supports accepting and
///    turning in quests during combat and provoke).
/// 4. Respect AQW's 1100ms server cooldown minus `bot_delay`.
pub fn complete_quest(ctx: &CommandContext<'_>, quest_id: i32, item_id: i32, qty: i32) {
    complete_quest_direct(
        ctx.bot,
        ctx.flash,
        ctx.running,
        quest_id,
        item_id,
        qty,
        ctx.config.exit_combat_before_quest,
        ctx.config.bot_delay,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn complete_quest_direct(
    bot: &Bot,
    flash: &Flash,
    running: &AtomicBool,
    quest_id: i32,
    item_id: i32,
    qty: i32,
    exit_combat_before_quest: bool,
    bot_delay: u64,
) {
    if quest_id <= 0 || !wait_if_map_loading(bot, flash, running, 5000) {
        return;
    }
    let Some(_guard) = bot.quest_coordinator.acquire_complete(running) else {
        return;
    };
    if !is_ready_for_quest_ops(bot, flash, running) {
        return;
    }
    let _ = complete_quest_locked(
        bot,
        flash,
        running,
        quest_id,
        item_id,
        qty,
        exit_combat_before_quest,
        bot_delay,
    );
}

#[allow(clippy::too_many_arguments)]
fn complete_quest_locked(
    _bot: &Bot,
    flash: &Flash,
    running: &AtomicBool,
    quest_id: i32,
    item_id: i32,
    qty: i32,
    _exit_combat_before_quest: bool,
    bot_delay: u64,
) -> bool {
    if quest_id <= 0 || !running.load(Ordering::Acquire) {
        return false;
    }

    if !flash
        .call_bool("canCompleteQuest", &[FlashArg::from(quest_id)])
        .unwrap_or(false)
    {
        return false;
    }

    let turn_ins = if qty == 0 { 1 } else { qty };
    let _ = flash.call_bool(
        "completeQuest",
        &[
            FlashArg::from(quest_id),
            FlashArg::from(item_id),
            FlashArg::from(turn_ins),
        ],
    );

    let delay = 1100u64.saturating_sub(bot_delay);
    if delay > 0 {
        sleep_interruptible(running, delay);
    }
    true
}

fn sleep_interruptible(running: &AtomicBool, ms: u64) {
    let mut slept = 0u64;
    while slept < ms && running.load(Ordering::Acquire) {
        let step = (ms - slept).min(50);
        std::thread::sleep(Duration::from_millis(step));
        slept += step;
    }
}

fn wait_until(
    running: &AtomicBool,
    timeout_ms: u64,
    poll_ms: u64,
    mut pred: impl FnMut() -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while running.load(Ordering::Acquire) {
        if pred() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep_interruptible(running, poll_ms);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gbot::{BotCommand, BotConfig, QuestEntry};
    use crate::host::{BotError, FlashHost};
    use crate::state::PlayerSnapshot;
    use std::collections::HashSet;
    use std::sync::Arc;

    #[derive(Default)]
    struct MockQuestState {
        loaded: HashSet<i32>,
        in_progress: HashSet<i32>,
        completable: HashSet<i32>,
        map_loading: bool,
        events: Vec<String>,
    }

    struct MockQuestHost {
        state: Mutex<MockQuestState>,
    }

    impl MockQuestHost {
        fn new(state: MockQuestState) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(state),
            })
        }

        fn events(&self) -> Vec<String> {
            self.state.lock().events.clone()
        }
    }

    fn arg_i32(args: &[FlashArg], idx: usize) -> i32 {
        match args.get(idx) {
            Some(FlashArg::Number(n)) => *n as i32,
            Some(FlashArg::String(s)) => s.parse().unwrap_or(0),
            _ => 0,
        }
    }

    impl FlashHost for MockQuestHost {
        fn call(&self, name: &str, args: &[FlashArg]) -> Result<String, BotError> {
            let mut st = self.state.lock();
            match name {
                "isMapLoading" => Ok(if st.map_loading { "true" } else { "false" }.into()),
                "isQuestLoaded" => {
                    let id = arg_i32(args, 0);
                    Ok(if st.loaded.contains(&id) { "true" } else { "false" }.into())
                }
                "loadQuest" => {
                    let id = arg_i32(args, 0);
                    st.loaded.insert(id);
                    st.events.push(format!("loadQuest:{id}"));
                    Ok("true".into())
                }
                "isQuestCompletedOnce" => Ok("false".into()),
                "isQuestInProgress" => {
                    let id = arg_i32(args, 0);
                    Ok(if st.in_progress.contains(&id) {
                        "true"
                    } else {
                        "false"
                    }
                    .into())
                }
                "canCompleteQuest" => {
                    let id = arg_i32(args, 0);
                    Ok(if st.completable.contains(&id) {
                        "true"
                    } else {
                        "false"
                    }
                    .into())
                }
                "acceptQuest" => {
                    let id = arg_i32(args, 0);
                    st.in_progress.insert(id);
                    st.events.push(format!("acceptQuest:{id}"));
                    Ok("true".into())
                }
                "completeQuest" => {
                    let id = arg_i32(args, 0);
                    st.completable.remove(&id);
                    st.in_progress.remove(&id);
                    st.events.push(format!("completeQuest:{id}"));
                    Ok("true".into())
                }
                "joinMap" | "moveToCell" | "cancelAutoAttack" | "cancelTarget" | "setSpawnPoint" => {
                    st.events.push(name.to_string());
                    Ok("true".into())
                }
                _ => Ok("false".into()),
            }
        }
    }

    fn logged_in_bot(host: Arc<MockQuestHost>) -> Arc<Bot> {
        let bot = Bot::new();
        bot.state.update_player(PlayerSnapshot {
            logged_in: true,
            alive: true,
            hp: 1000,
            max_hp: 1000,
            state: 1,
            cell: "Enter".into(),
            pad: "Spawn".into(),
            map: "battleon".into(),
            ..Default::default()
        });
        bot.set_host(host);
        bot
    }

    #[test]
    fn auto_quest_cycle_accepts_all_unaccepted_before_completing() {
        let mut init = MockQuestState::default();
        init.loaded.insert(101);
        init.in_progress.insert(101);
        init.completable.insert(101);
        let host = MockQuestHost::new(init);
        let bot = logged_in_bot(host.clone());
        let flash = bot.flash().unwrap();
        let running = AtomicBool::new(true);
        let paused = AtomicBool::new(false);
        let quests = vec![
            QuestEntry {
                id: 101,
                item_id: None,
                safe_relogin: false,
            },
            QuestEntry {
                id: 102,
                item_id: None,
                safe_relogin: false,
            },
        ];

        run_auto_quest_cycle(&bot, &flash, &running, &paused, &quests, false, 1100);

        let events = host.events();
        assert_eq!(
            events,
            vec![
                "loadQuest:102",
                "acceptQuest:102",
                "completeQuest:101",
                "acceptQuest:101",
            ]
        );
    }

    #[test]
    fn quest_coordinator_prioritizes_accept_over_waiting_complete() {
        let coord = Arc::new(QuestCoordinator::default());
        let running = Arc::new(AtomicBool::new(true));
        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));

        let initial_guard = coord.acquire_complete(&running).unwrap();

        let c_complete = Arc::clone(&coord);
        let r_complete = Arc::clone(&running);
        let o_complete = Arc::clone(&order);
        let t_complete = std::thread::spawn(move || {
            let _g = c_complete.acquire_complete(&r_complete).unwrap();
            o_complete.lock().push("complete");
        });

        // Give complete thread a moment to queue on the condvar first.
        std::thread::sleep(Duration::from_millis(30));

        let c_accept = Arc::clone(&coord);
        let r_accept = Arc::clone(&running);
        let o_accept = Arc::clone(&order);
        let t_accept = std::thread::spawn(move || {
            let _g = c_accept.acquire_accept(&r_accept).unwrap();
            o_accept.lock().push("accept");
        });

        // Wait until accept is registered as pending, then release the initial guard.
        while !coord.has_pending_accepts() {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(initial_guard);

        t_accept.join().unwrap();
        t_complete.join().unwrap();

        assert_eq!(*order.lock(), vec!["accept", "complete"]);
    }

    #[test]
    fn complete_quest_does_not_disrupt_maid_combat_or_options() {
        let mut init = MockQuestState::default();
        init.loaded.insert(501);
        init.in_progress.insert(501);
        init.completable.insert(501);
        let host = MockQuestHost::new(init);
        let bot = logged_in_bot(host.clone());
        bot.state.update_player(PlayerSnapshot {
            logged_in: true,
            alive: true,
            hp: 1000,
            max_hp: 1000,
            state: 2, // In combat
            cell: "r2".into(),
            pad: "Left".into(),
            map: "ultragramiel".into(),
            ..Default::default()
        });
        bot.options.update(|o| o.provoke_monsters = true);
        bot.maid.start(bot.clone());

        let flash = bot.flash().unwrap();
        let running = AtomicBool::new(true);
        complete_quest_direct(&bot, &flash, &running, 501, -1, 1, true, 1100);

        bot.maid.stop(&bot);
        assert!(bot.options.get().provoke_monsters);
        let events = host.events();
        assert!(events.contains(&"completeQuest:501".to_string()));
        assert!(!events.iter().any(|e| e == "moveToCell"));
    }

    #[test]
    fn complete_quest_never_exits_combat_or_touches_provoke_even_when_gbot_flag_true() {
        let mut init = MockQuestState::default();
        init.loaded.insert(502);
        init.in_progress.insert(502);
        init.completable.insert(502);
        init.loaded.insert(503);
        init.in_progress.insert(503);
        init.completable.insert(503);
        let host = MockQuestHost::new(init);
        let bot = logged_in_bot(host.clone());
        bot.state.update_player(PlayerSnapshot {
            logged_in: true,
            alive: true,
            hp: 1000,
            max_hp: 1000,
            state: 2, // In combat
            cell: "r5".into(),
            pad: "Left".into(),
            map: "icestormarena".into(),
            ..Default::default()
        });

        let flash = bot.flash().unwrap();
        let running = AtomicBool::new(true);

        // With provoke OFF and exit_combat_before_quest = true
        bot.options.update(|o| o.provoke_monsters = false);
        complete_quest_direct(&bot, &flash, &running, 502, -1, 1, true, 1100);
        assert!(!bot.options.get().provoke_monsters);
        assert!(!bot.options.is_provoke_paused());

        // With provoke ON and exit_combat_before_quest = true
        bot.options.update(|o| o.provoke_monsters = true);
        complete_quest_direct(&bot, &flash, &running, 503, -1, 1, true, 1100);
        assert!(bot.options.get().provoke_monsters);
        assert!(!bot.options.is_provoke_paused());

        let events = host.events();
        assert!(events.contains(&"completeQuest:502".to_string()));
        assert!(events.contains(&"completeQuest:503".to_string()));
        assert!(!events.iter().any(|e| {
            e == "moveToCell" || e == "cancelAutoAttack" || e == "cancelTarget"
        }));
    }

    #[test]
    fn auto_quest_skips_while_map_loading_or_dead() {
        let mut init = MockQuestState::default();
        init.map_loading = true;
        let host = MockQuestHost::new(init);
        let bot = logged_in_bot(host.clone());
        let flash = bot.flash().unwrap();
        let running = AtomicBool::new(true);
        let paused = AtomicBool::new(false);
        let quests = vec![QuestEntry {
            id: 301,
            item_id: None,
            safe_relogin: false,
        }];

        run_auto_quest_cycle(&bot, &flash, &running, &paused, &quests, false, 1100);
        assert!(host.events().is_empty());

        // Map finished loading, but player is dead
        host.state.lock().map_loading = false;
        bot.state.update_player(PlayerSnapshot {
            logged_in: true,
            alive: false,
            hp: 0,
            max_hp: 1000,
            ..Default::default()
        });
        run_auto_quest_cycle(&bot, &flash, &running, &paused, &quests, false, 1100);
        assert!(host.events().is_empty());
    }

    #[test]
    fn bot_runner_accepts_configured_quests_before_first_command() {
        let host = MockQuestHost::new(MockQuestState::default());
        let bot = logged_in_bot(host.clone());

        let mut cfg = BotConfig::default();
        cfg.bot_delay = 50;
        cfg.quests = vec![
            QuestEntry {
                id: 201,
                item_id: None,
                safe_relogin: false,
            },
            QuestEntry {
                id: 202,
                item_id: None,
                safe_relogin: false,
            },
        ];
        cfg.commands = vec![BotCommand::SetSpawn, BotCommand::Stop];
        bot.runner.load_config("accept_first_test.gbot".into(), cfg);
        let started = Instant::now();
        bot.start_bot();

        let deadline = Instant::now() + Duration::from_secs(5);
        while bot.runner.is_running() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!bot.runner.is_running());
        assert!(
            started.elapsed() >= Duration::from_millis(ACCEPT_QUEST_INTERVAL_MS * 2 - 50),
            "expected ~500ms delay per accepted quest on first start, elapsed: {:?}",
            started.elapsed()
        );

        let events = host.events();
        let acc_201 = events
            .iter()
            .position(|e| e == "acceptQuest:201")
            .expect("quest 201 should be accepted");
        let acc_202 = events
            .iter()
            .position(|e| e == "acceptQuest:202")
            .expect("quest 202 should be accepted");
        let cmd_pos = events
            .iter()
            .position(|e| e == "setSpawnPoint")
            .expect("first bot command should execute");
        assert!(
            acc_201 < cmd_pos && acc_202 < cmd_pos,
            "expected quests accepted before first command, got: {events:?}"
        );
    }
}
