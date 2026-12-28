//! Grimlite-Li game options (`OptionsManager`) enforced safely on a background worker thread.

use crate::gbot::BotConfig;
use parking_lot::RwLock;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Target AQW stage dimensions for cached Lag Killer wallpapers.
pub const LAG_KILLER_WIDTH: u32 = 960;
pub const LAG_KILLER_HEIGHT: u32 = 550;

/// Stage FPS cap automatically enforced on logged-in background tabs and Low Resource Mode tabs
/// (8 FPS = 125 ms/frame: 3x-7.5x less AVM2 CPU while keeping bot/Maid/walking/socket latency snappy).
pub const LOW_RESOURCE_FPS: i32 = 8;

static CUSTOM_CACHE_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Overrides the base cache directory on platforms where `dirs::cache_dir()` is unavailable (Android).
pub fn set_cache_dir(dir: PathBuf) {
    let _ = CUSTOM_CACHE_DIR.set(dir);
}

/// Persistent app data/cache directory (`Grimlite-Ri`) across Desktop and Android.
pub fn app_data_dir() -> PathBuf {
    CUSTOM_CACHE_DIR
        .get()
        .cloned()
        .or_else(dirs::cache_dir)
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Grimlite-Ri")
}

/// Persistent cache path for the cropped & resized Lag Killer wallpaper.
pub fn lag_killer_cache_path() -> PathBuf {
    app_data_dir().join("lag_killer_wallpaper.jpg")
}

/// Center-crops & resizes `src` to `960×550` (AQW stage aspect ratio) and saves it to the
/// persistent app cache so it loads instantly on subsequent launches and across tabs.
pub fn prepare_lag_killer_wallpaper(src: &Path) -> Result<PathBuf, String> {
    let img = image::open(src).map_err(|e| format!("Failed to decode image: {e}"))?;
    let fitted = img.resize_to_fill(
        LAG_KILLER_WIDTH,
        LAG_KILLER_HEIGHT,
        image::imageops::FilterType::Lanczos3,
    );
    let dest = lag_killer_cache_path();
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create cache dir: {e}"))?;
    }
    fitted
        .to_rgb8()
        .save_with_format(&dest, image::ImageFormat::Jpeg)
        .map_err(|e| format!("Failed to save cached wallpaper: {e}"))?;
    Ok(dest)
}

/// Deletes the cached Lag Killer wallpaper from disk if present.
pub fn clear_lag_killer_wallpaper_cache() {
    let _ = std::fs::remove_file(lag_killer_cache_path());
}

/// Canonical AQW server list (shared across Bot Manager Options & Headless login).
pub const AQW_SERVERS: &[&str] = &[
    "Artix",
    "Gravelyn",
    "Yorumi",
    "Espada",
    "Twilly",
    "Twig",
    "Sepulchure",
    "Safiria",
    "Galanoth",
    "Alteon",
    "Swordhaven (EU)",
    "Sir Ver",
    "Yokai (SEA)",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotOptions {
    pub infinite_range: bool,
    pub provoke_monsters: bool,
    pub enemy_magnet: bool,
    pub lag_killer: bool,
    pub lag_killer_image: Option<String>,
    pub lag_killer_image_rev: u64,
    pub hide_players: bool,
    pub disable_animations: bool,
    pub skip_cutscenes: bool,
    pub walk_speed_enabled: bool,
    pub walk_speed: i32,
    pub anti_counter: bool,
    pub follow_enabled: bool,
    pub follow_player: String,
    pub fps: i32,
}

impl Default for BotOptions {
    fn default() -> Self {
        let cached_wallpaper = {
            let p = lag_killer_cache_path();
            p.is_file().then(|| p.to_string_lossy().to_string())
        };
        Self {
            infinite_range: false,
            provoke_monsters: false,
            enemy_magnet: false,
            lag_killer: false,
            lag_killer_image: cached_wallpaper,
            lag_killer_image_rev: 0,
            hide_players: false,
            disable_animations: false,
            skip_cutscenes: false,
            walk_speed_enabled: false,
            walk_speed: 8,
            anti_counter: true,
            follow_enabled: false,
            follow_player: String::new(),
            fps: 30,
        }
    }
}

/// Unified single-source-of-truth Game Options engine shared by the standalone Game Options
/// window, Bot Manager's Options tab, Hotkeys, and `BotRunner`.
///
/// Gameplay options are initialized once when a `.gbot` is loaded and remain live in whatever
/// state the user leaves them checked across bot start/stop cycles.
#[derive(Default)]
pub struct OptionsStore {
    inner: RwLock<BotOptions>,
    low_resource_mode: AtomicBool,
    inactive_tab: AtomicBool,
    provoke_pause_count: AtomicUsize,
}

/// RAII guard that temporarily suppresses periodic `aggroMonsters` calls without mutating
/// [`BotOptions::provoke_monsters`]. Dropping the guard decrements the atomic pause counter
/// and can never overwrite a user or script toggle.
pub struct ProvokePauseGuard<'a> {
    store: &'a OptionsStore,
}

impl Drop for ProvokePauseGuard<'_> {
    fn drop(&mut self) {
        self.store
            .provoke_pause_count
            .fetch_sub(1, Ordering::AcqRel);
    }
}

impl OptionsStore {
    pub fn get(&self) -> BotOptions {
        self.inner.read().clone()
    }

    pub fn set(&self, opts: BotOptions) {
        *self.inner.write() = opts;
    }

    pub fn update(&self, f: impl FnOnce(&mut BotOptions)) -> BotOptions {
        let mut guard = self.inner.write();
        f(&mut guard);
        guard.clone()
    }

    /// Whether Flash rendering is suspended for this tab (headless-style low resource mode).
    pub fn is_low_resource_mode(&self) -> bool {
        self.low_resource_mode.load(Ordering::Acquire)
    }

    pub fn set_low_resource_mode(&self, enabled: bool) {
        self.low_resource_mode.store(enabled, Ordering::Release);
    }

    /// Whether this tab is currently unfocused/backgrounded behind another active tab.
    pub fn is_inactive_tab(&self) -> bool {
        self.inactive_tab.load(Ordering::Acquire)
    }

    pub fn set_inactive_tab(&self, inactive: bool) {
        self.inactive_tab.store(inactive, Ordering::Release);
    }

    /// Temporarily pauses periodic Provoke Monsters until the returned guard is dropped,
    /// without mutating `BotOptions::provoke_monsters`.
    pub fn pause_provoke(&self) -> ProvokePauseGuard<'_> {
        self.provoke_pause_count.fetch_add(1, Ordering::AcqRel);
        ProvokePauseGuard { store: self }
    }

    /// Returns `true` while any transient operation (map transfer, rest, leave combat,
    /// death respawn, relogin) is pausing periodic Provoke Monsters.
    pub fn is_provoke_paused(&self) -> bool {
        self.provoke_pause_count.load(Ordering::Acquire) > 0
    }

    /// Returns whether periodic `aggroMonsters` should run on this worker tick.
    /// Provoke Monsters is only active while the bot is running (not stopped or paused)
    /// and not temporarily suppressed by a [`ProvokePauseGuard`].
    pub fn effective_provoke_monsters(&self, logged_in: bool, bot_running: bool) -> bool {
        logged_in
            && bot_running
            && self.inner.read().provoke_monsters
            && !self.is_provoke_paused()
    }

    /// Returns whether periodic Follow Player should run on this worker tick.
    /// Follow Player is only active while the bot is running (not stopped or paused).
    pub fn effective_follow_enabled(&self, logged_in: bool, bot_running: bool) -> bool {
        logged_in && bot_running && self.inner.read().follow_enabled
    }

    /// Returns whether Lag Killer should be active in Flash: either explicitly toggled by the
    /// user or forced on while Low Resource Mode or inactive-tab suspension is active and the
    /// player is logged in.
    pub fn effective_lag_killer(&self, logged_in: bool) -> bool {
        self.inner.read().lag_killer
            || ((self.is_low_resource_mode() || self.is_inactive_tab()) && logged_in)
    }

    /// Returns the stage FPS to enforce in Flash: automatically throttled to [`LOW_RESOURCE_FPS`]
    /// while Low Resource Mode or inactive-tab suspension is active and the player is logged in,
    /// restoring the user's configured FPS as soon as the tab is focused or exits Low Resource.
    pub fn effective_fps(&self, logged_in: bool) -> i32 {
        let user_fps = self.inner.read().fps.clamp(1, 60);
        if (self.is_low_resource_mode() || self.is_inactive_tab()) && logged_in {
            user_fps.min(LOW_RESOURCE_FPS)
        } else {
            user_fps
        }
    }

    /// Returns `true` if any active runtime gameplay toggle is enabled (for UI badge dot).
    pub fn any_gameplay_active(&self) -> bool {
        let o = self.inner.read();
        o.infinite_range
            || o.provoke_monsters
            || o.enemy_magnet
            || o.lag_killer
            || o.hide_players
            || o.disable_animations
            || o.skip_cutscenes
            || o.walk_speed_enabled
            || o.follow_enabled
    }

    /// Applies gameplay options from a `BotConfig` into the live runtime options (used once when
    /// a `.gbot` is loaded and on live edits from Bot Manager's Options tab).
    /// Preserves persistent preferences (`fps`, `lag_killer_image`, `lag_killer_image_rev`).
    pub fn sync_from_bot_config(&self, cfg: &BotConfig) -> BotOptions {
        let mut guard = self.inner.write();
        guard.infinite_range = cfg.infinite_attack_range;
        guard.provoke_monsters = cfg.provoke_monsters;
        guard.enemy_magnet = cfg.enemy_magnet;
        guard.lag_killer = cfg.lag_killer;
        guard.hide_players = cfg.hide_players;
        guard.skip_cutscenes = cfg.skip_cutscenes;
        guard.disable_animations = cfg.disable_animations;
        guard.walk_speed_enabled = cfg.walk_speed_enabled;
        guard.walk_speed = if cfg.walk_speed_enabled {
            cfg.walk_speed.clamp(1, 99)
        } else {
            8
        };
        guard.anti_counter = cfg.anti_counter;
        guard.follow_enabled = cfg.follow_check && !cfg.follow_name.trim().is_empty();
        guard.follow_player = cfg.follow_name.clone();
        guard.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_from_bot_config_applies_options_once_and_preserves_persistent_prefs() {
        let store = OptionsStore::default();
        store.update(|o| {
            o.fps = 45;
            o.lag_killer_image = Some("wallpaper.jpg".to_string());
            o.lag_killer_image_rev = 3;
        });

        let mut cfg = BotConfig::default();
        cfg.infinite_attack_range = true;
        cfg.provoke_monsters = true;
        cfg.enemy_magnet = true;
        cfg.lag_killer = true;
        cfg.hide_players = true;
        cfg.disable_animations = true;
        cfg.skip_cutscenes = true;
        cfg.walk_speed_enabled = true;
        cfg.walk_speed = 20;
        cfg.follow_check = true;
        cfg.follow_name = "Master".to_string();
        cfg.anti_counter = false;

        let applied = store.sync_from_bot_config(&cfg);
        assert!(applied.infinite_range);
        assert!(applied.provoke_monsters);
        assert!(applied.enemy_magnet);
        assert!(applied.lag_killer);
        assert!(applied.hide_players);
        assert!(applied.disable_animations);
        assert!(applied.skip_cutscenes);
        assert!(applied.walk_speed_enabled);
        assert_eq!(applied.walk_speed, 20);
        assert!(applied.follow_enabled);
        assert_eq!(applied.follow_player, "Master");
        assert!(!applied.anti_counter);
        assert_eq!(applied.fps, 45);
        assert_eq!(applied.lag_killer_image.as_deref(), Some("wallpaper.jpg"));
        assert_eq!(applied.lag_killer_image_rev, 3);
        assert!(store.any_gameplay_active());
    }

    #[test]
    fn sync_from_bot_config_replaces_previous_bot_options_on_new_load() {
        let store = OptionsStore::default();

        let mut first = BotConfig::default();
        first.lag_killer = true;
        first.provoke_monsters = true;
        first.walk_speed_enabled = true;
        first.walk_speed = 24;
        store.sync_from_bot_config(&first);

        let mut second = BotConfig::default();
        second.infinite_attack_range = true;
        let updated = store.sync_from_bot_config(&second);

        assert!(updated.infinite_range);
        assert!(!updated.lag_killer);
        assert!(!updated.provoke_monsters);
        assert!(!updated.walk_speed_enabled);
        assert_eq!(updated.walk_speed, 8);
    }

    #[test]
    fn effective_lag_killer_enables_during_low_resource_and_restores_user_pref() {
        let store = OptionsStore::default();
        assert!(!store.effective_lag_killer(true));

        store.set_low_resource_mode(true);
        assert!(store.effective_lag_killer(true));
        // Keep login/relogin screens visible while logged out.
        assert!(!store.effective_lag_killer(false));

        // Disabling Low Resource restores the user's explicit Lag Killer toggle.
        store.set_low_resource_mode(false);
        assert!(!store.effective_lag_killer(true));

        // Explicit Lag Killer remains active even when Low Resource is off.
        store.update(|o| o.lag_killer = true);
        assert!(store.effective_lag_killer(true));
        assert!(store.effective_lag_killer(false));
    }

    #[test]
    fn effective_lag_killer_enables_for_inactive_tab_when_logged_in() {
        let store = OptionsStore::default();
        assert!(!store.effective_lag_killer(true));

        store.set_inactive_tab(true);
        assert!(store.effective_lag_killer(true));
        assert!(!store.effective_lag_killer(false));

        store.set_inactive_tab(false);
        assert!(!store.effective_lag_killer(true));
    }

    #[test]
    fn effective_fps_throttles_low_resource_and_inactive_tabs_when_logged_in() {
        let store = OptionsStore::default();
        store.update(|o| o.fps = 30);
        assert_eq!(store.effective_fps(true), 30);

        store.set_low_resource_mode(true);
        assert_eq!(store.effective_fps(true), LOW_RESOURCE_FPS);
        // Login/relogin screen stays responsive before logging in.
        assert_eq!(store.effective_fps(false), 30);

        store.set_low_resource_mode(false);
        assert_eq!(store.effective_fps(true), 30);

        store.set_inactive_tab(true);
        assert_eq!(store.effective_fps(true), LOW_RESOURCE_FPS);
        assert_eq!(store.effective_fps(false), 30);

        store.set_inactive_tab(false);
        assert_eq!(store.effective_fps(true), 30);
    }

    #[test]
    fn provoke_pause_guard_suppresses_without_mutating_toggle() {
        let store = OptionsStore::default();
        assert!(!store.effective_provoke_monsters(true, true));

        // Guard while disabled must never turn provoke_monsters ON on drop.
        {
            let _g = store.pause_provoke();
            assert!(store.is_provoke_paused());
            assert!(!store.effective_provoke_monsters(true, true));
        }
        assert!(!store.is_provoke_paused());
        assert!(!store.get().provoke_monsters);

        // Guard while enabled pauses effective provoke, and respects user disabling it mid-pause.
        store.update(|o| o.provoke_monsters = true);
        assert!(store.effective_provoke_monsters(true, true));
        {
            let _outer = store.pause_provoke();
            assert!(!store.effective_provoke_monsters(true, true));
            assert!(store.get().provoke_monsters);
            {
                let _inner = store.pause_provoke();
                store.update(|o| o.provoke_monsters = false);
                assert!(!store.effective_provoke_monsters(true, true));
            }
            assert!(store.is_provoke_paused());
        }
        assert!(!store.is_provoke_paused());
        assert!(!store.get().provoke_monsters);
        assert!(!store.effective_provoke_monsters(true, true));
    }

    #[test]
    fn provoke_and_follow_only_active_when_bot_running() {
        let store = OptionsStore::default();
        store.update(|o| {
            o.provoke_monsters = true;
            o.follow_enabled = true;
            o.follow_player = "Master".to_string();
        });

        // Stopped or paused bot: neither provoke nor follow may fire.
        assert!(!store.effective_provoke_monsters(true, false));
        assert!(!store.effective_follow_enabled(true, false));

        // Logged out while bot running: neither may fire.
        assert!(!store.effective_provoke_monsters(false, true));
        assert!(!store.effective_follow_enabled(false, true));

        // Logged in and bot running: both are active.
        assert!(store.effective_provoke_monsters(true, true));
        assert!(store.effective_follow_enabled(true, true));
    }
}
