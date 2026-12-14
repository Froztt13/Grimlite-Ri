//! Standalone Auto Attack loop toggled directly from the top navigation bar.
//! Integrates `AntiCounterHandler` (pauses combat during Counter Attack) and only casts
//! skills when an active monster target exists.

use crate::Bot;
use crate::host::FlashArg;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// RAII guard that temporarily pauses the Auto Attack loop while held.
pub struct AutoAttackPauseGuard {
    pause_count: Arc<AtomicUsize>,
}

impl Drop for AutoAttackPauseGuard {
    fn drop(&mut self) {
        self.pause_count.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Default)]
pub struct AutoAttack {
    running: Arc<AtomicBool>,
    pause_count: Arc<AtomicUsize>,
}

impl AutoAttack {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Temporarily pauses Auto Attack if it is currently running, resuming when the returned guard is dropped.
    pub fn pause_guard(&self) -> Option<AutoAttackPauseGuard> {
        if !self.is_running() {
            return None;
        }
        self.pause_count.fetch_add(1, Ordering::AcqRel);
        Some(AutoAttackPauseGuard {
            pause_count: self.pause_count.clone(),
        })
    }

    pub fn toggle(&self, bot: Arc<Bot>) {
        if self.is_running() {
            self.stop(bot);
        } else {
            self.start(bot);
        }
    }

    pub fn start(&self, bot: Arc<Bot>) {
        if !bot.is_logged_in() {
            return;
        }
        if self.running.swap(true, Ordering::AcqRel) {
            return;
        }
        bot.anti_counter.reset();
        bot.spawn_flash_action("setInfiniteRange", vec![FlashArg::from(true)]);
        let running = self.running.clone();
        let pause_count = self.pause_count.clone();
        let _ = std::thread::Builder::new()
            .name("grimlite-auto-attack".into())
            .spawn(move || {
                bot.logs.push_debug("[Auto Attack] Started");
                while running.load(Ordering::Acquire) {
                    if !bot.is_logged_in() {
                        running.store(false, Ordering::Release);
                        bot.anti_counter.reset();
                        bot.logs.push_debug("[Auto Attack] Stopped (logged out)");
                        return;
                    }

                    if pause_count.load(Ordering::Acquire) > 0 {
                        sleep_step(50, &running);
                        continue;
                    }

                    if let Some(flash) = bot.flash() {
                        // Pause completely while monster's Counter Attack aura is active
                        if bot.anti_counter.is_paused() {
                            if flash.call_bool("hasTarget", &[]).unwrap_or(false) {
                                let _ = flash.call_bool("cancelTarget", &[]);
                            }
                            sleep_step(100, &running);
                            continue;
                        }

                        // Acquire a target first; never spam skills if no monster is targeted
                        let mut has_target = flash.call_bool("hasTarget", &[]).unwrap_or(false);
                        if !has_target {
                            let attacked = flash
                                .call_bool("attackMonster", &[FlashArg::from("*")])
                                .unwrap_or(false);
                            if attacked {
                                has_target = flash.call_bool("hasTarget", &[]).unwrap_or(false);
                            }
                        }

                        if has_target {
                            crate::commands::combat::cast_smart_skill(
                                &flash,
                                &bot.smart_combat,
                                &bot.smart_combat_store,
                            );
                        }
                    }

                    sleep_step(100, &running);
                }
                bot.anti_counter.reset();
                bot.logs.push_debug("[Auto Attack] Stopped");
            });
    }

    pub fn stop(&self, bot: Arc<Bot>) {
        if self.running.swap(false, Ordering::AcqRel) {
            bot.anti_counter.reset();
            bot.spawn_flash_action("cancelTarget", vec![]);
        }
    }

    pub fn stop_on_logout(&self, bot: &Bot) {
        if self.running.swap(false, Ordering::AcqRel) {
            bot.anti_counter.reset();
            bot.logs.push_debug("[Auto Attack] Stopped (logged out)");
        }
    }
}

fn sleep_step(ms: u64, running: &AtomicBool) {
    let mut slept = 0u64;
    while slept < ms && running.load(Ordering::Acquire) {
        let step = (ms - slept).min(50);
        std::thread::sleep(Duration::from_millis(step));
        slept += step;
    }
}
