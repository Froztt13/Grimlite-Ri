//! Compact Hotkeys tool window: configurable keyboard shortcuts for bot & game actions.

use crate::show_detached_window_sized;
use crate::theme;
use egui::{Context, Key, RichText, ScrollArea};
use grimlite_bot::Bot;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

const HOTKEYS_FILE_NAME: &str = "hotkeys.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleBot,
    ToggleAutoAttack,
    ToggleMaid,
    OpenBank,
    ToggleLagKiller,
    ToggleInfiniteRange,
    ToggleLowResource,
    ShowBotManager,
    ShowMaid,
    ShowTravels,
    ShowLoaders,
    ShowCosmetics,
    ShowSniffer,
    ShowSpammer,
}

impl HotkeyAction {
    const ALL: &[Self] = &[
        Self::ToggleBot,
        Self::ToggleAutoAttack,
        Self::ToggleMaid,
        Self::OpenBank,
        Self::ToggleLagKiller,
        Self::ToggleInfiniteRange,
        Self::ToggleLowResource,
        Self::ShowBotManager,
        Self::ShowMaid,
        Self::ShowTravels,
        Self::ShowLoaders,
        Self::ShowCosmetics,
        Self::ShowSniffer,
        Self::ShowSpammer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ToggleBot => "Start / Stop Bot",
            Self::ToggleAutoAttack => "Toggle Auto Attack",
            Self::ToggleMaid => "Start / Stop Maid",
            Self::OpenBank => "Open Bank",
            Self::ToggleLagKiller => "Toggle Lag Killer",
            Self::ToggleInfiniteRange => "Toggle Infinite Range",
            Self::ToggleLowResource => "Toggle Low Resource Mode",
            Self::ShowBotManager => "Toggle Bot Manager",
            Self::ShowMaid => "Toggle Maid",
            Self::ShowTravels => "Toggle Fast Travel",
            Self::ShowLoaders => "Toggle Loader / Grabber",
            Self::ShowCosmetics => "Toggle Cosmetics",
            Self::ShowSniffer => "Toggle Packet Sniffer",
            Self::ShowSpammer => "Toggle Packet Spammer",
        }
    }

    fn as_id(self) -> &'static str {
        match self {
            Self::ToggleBot => "toggle_bot",
            Self::ToggleAutoAttack => "toggle_auto_attack",
            Self::ToggleMaid => "toggle_maid",
            Self::OpenBank => "open_bank",
            Self::ToggleLagKiller => "toggle_lag_killer",
            Self::ToggleInfiniteRange => "toggle_infinite_range",
            Self::ToggleLowResource => "toggle_low_resource",
            Self::ShowBotManager => "show_bot_manager",
            Self::ShowMaid => "show_maid",
            Self::ShowTravels => "show_travels",
            Self::ShowLoaders => "show_loaders",
            Self::ShowCosmetics => "show_cosmetics",
            Self::ShowSniffer => "show_sniffer",
            Self::ShowSpammer => "show_spammer",
        }
    }

    fn from_id(raw: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|a| a.as_id() == raw)
    }
}

const AVAILABLE_KEYS: &[Key] = &[
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Num0,
];

#[derive(Clone)]
struct HotkeyBinding {
    key: Key,
    action: HotkeyAction,
    enabled: bool,
}

/// UI-level window toggles requested by triggered hotkeys.
#[derive(Default)]
pub struct HotkeyEffects {
    pub toggle_bot_manager: bool,
    pub toggle_maid: bool,
    pub toggle_travels: bool,
    pub toggle_loaders: bool,
    pub toggle_cosmetics: bool,
    pub toggle_sniffer: bool,
    pub toggle_spammer: bool,
}

pub struct HotkeysWindow {
    bot: Arc<Bot>,
    pub open: bool,
    enabled: bool,
    bindings: Vec<HotkeyBinding>,
    draft_key: Key,
    draft_action: HotkeyAction,
}

impl HotkeysWindow {
    pub fn new(bot: Arc<Bot>) -> Self {
        let (enabled, bindings) = load_hotkeys();
        Self {
            bot,
            open: false,
            enabled,
            bindings,
            draft_key: Key::F5,
            draft_action: HotkeyAction::ShowBotManager,
        }
    }

    fn save(&self) {
        let path = hotkeys_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, serialize_hotkeys(self.enabled, &self.bindings));
    }

    /// Checks keyboard input across both the main game window and all detached child windows
    /// (skipped while typing in a text field) and executes matching hotkey actions.
    pub fn poll_with_keys(&self, ctx: &Context, child_keys: &[Key]) -> HotkeyEffects {
        let mut effects = HotkeyEffects::default();

        if !self.enabled {
            return effects;
        }

        let root_wants_kb = ctx.egui_wants_keyboard_input();

        for b in &self.bindings {
            if !b.enabled {
                continue;
            }
            let pressed_root = !root_wants_kb && ctx.input(|i| i.key_pressed(b.key));
            let pressed_child = child_keys.contains(&b.key);
            if pressed_root || pressed_child {
                match b.action {
                    HotkeyAction::ToggleBot => {
                        if self.bot.runner.is_running() {
                            self.bot.stop_bot();
                        } else {
                            self.bot.start_bot();
                        }
                    }
                    HotkeyAction::ToggleAutoAttack => {
                        self.bot.auto_attack.toggle(self.bot.clone());
                    }
                    HotkeyAction::ToggleMaid => {
                        self.bot.maid.toggle(self.bot.clone());
                    }
                    HotkeyAction::OpenBank => {
                        self.bot.spawn_flash_action("openBank", vec![]);
                    }
                    HotkeyAction::ToggleLagKiller => {
                        let mut opts = self.bot.options.get();
                        opts.lag_killer = !opts.lag_killer;
                        self.bot.apply_live_options(opts);
                    }
                    HotkeyAction::ToggleInfiniteRange => {
                        let mut opts = self.bot.options.get();
                        opts.infinite_range = !opts.infinite_range;
                        self.bot.apply_live_options(opts);
                    }
                    HotkeyAction::ToggleLowResource => {
                        let low_res = self.bot.options.is_low_resource_mode();
                        self.bot.options.set_low_resource_mode(!low_res);
                    }
                    HotkeyAction::ShowBotManager => effects.toggle_bot_manager = true,
                    HotkeyAction::ShowMaid => effects.toggle_maid = true,
                    HotkeyAction::ShowTravels => effects.toggle_travels = true,
                    HotkeyAction::ShowLoaders => effects.toggle_loaders = true,
                    HotkeyAction::ShowCosmetics => effects.toggle_cosmetics = true,
                    HotkeyAction::ShowSniffer => effects.toggle_sniffer = true,
                    HotkeyAction::ShowSpammer => effects.toggle_spammer = true,
                }
            }
        }
        effects
    }

    pub fn show(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        show_detached_window_sized(
            ctx,
            "grimlite_hotkeys",
            "Hotkeys",
            [335.0, 245.0],
            Some([310.0, 210.0]),
            &mut open,
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                ui.spacing_mut().button_padding = egui::vec2(5.0, 2.0);
                ui.spacing_mut().interact_size.y = 20.0;

                let mut dirty = false;

                // Header bar
                ui.horizontal(|ui| {
                    if crate::theme::checkbox(ui, &mut self.enabled, "Enable Hotkeys").changed() {
                        dirty = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let active = self.bindings.iter().filter(|b| b.enabled).count();
                        ui.label(
                            RichText::new(format!("{active}/{} active", self.bindings.len()))
                                .small()
                                .weak(),
                        );
                    });
                });

                // Compact add row
                ui.horizontal(|ui| {
                    let key_w = 58.0;
                    let add_w = 50.0;
                    let act_w = (ui.available_width() - key_w - add_w - 10.0).max(110.0);
                    theme::dropdown(ui, "hotkey_draft_key", self.draft_key.name(), key_w, |ui| {
                        for &k in AVAILABLE_KEYS {
                            ui.selectable_value(&mut self.draft_key, k, k.name());
                        }
                    });
                    theme::dropdown(
                        ui,
                        "hotkey_draft_action",
                        self.draft_action.label(),
                        act_w,
                        |ui| {
                            for &act in HotkeyAction::ALL {
                                ui.selectable_value(&mut self.draft_action, act, act.label());
                            }
                        },
                    );
                    if theme::primary_button(ui, "+ Add", [add_w, 21.0]).clicked() {
                        self.bindings.retain(|b| b.key != self.draft_key);
                        self.bindings.push(HotkeyBinding {
                            key: self.draft_key,
                            action: self.draft_action,
                            enabled: true,
                        });
                        dirty = true;
                    }
                });

                ui.add_space(2.0);

                // Zebra-striped bindings list
                let mut remove_idx: Option<usize> = None;
                theme::list_box(ui, None, |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            if self.bindings.is_empty() {
                                ui.label(RichText::new("No hotkeys configured.").small().weak());
                            }
                            for (idx, b) in self.bindings.iter_mut().enumerate() {
                                theme::list_row(ui, idx, false, 0, |ui| {
                                    ui.horizontal(|ui| {
                                        if crate::theme::checkbox(ui, &mut b.enabled, "").changed()
                                        {
                                            dirty = true;
                                        }
                                        ui.label(
                                            RichText::new(format!("[{}]", b.key.name()))
                                                .monospace()
                                                .strong()
                                                .size(theme::LIST_ITEM_FONT_SIZE)
                                                .color(theme::Palette::BORDER_FOCUS),
                                        );
                                        ui.label(
                                            RichText::new(b.action.label())
                                                .size(theme::LIST_ITEM_FONT_SIZE),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add_sized([20.0, 18.0], egui::Button::new("×"))
                                                    .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                            },
                                        );
                                    });
                                });
                            }
                        });
                });
                if let Some(idx) = remove_idx {
                    self.bindings.remove(idx);
                    dirty = true;
                }
                if dirty {
                    self.save();
                }
            },
        );
        self.open = open;
    }
}

fn hotkeys_file_path() -> PathBuf {
    grimlite_bot::options::app_data_dir().join(HOTKEYS_FILE_NAME)
}

fn default_bindings() -> Vec<HotkeyBinding> {
    vec![
        HotkeyBinding {
            key: Key::F1,
            action: HotkeyAction::ToggleBot,
            enabled: true,
        },
        HotkeyBinding {
            key: Key::F2,
            action: HotkeyAction::ToggleAutoAttack,
            enabled: true,
        },
        HotkeyBinding {
            key: Key::F3,
            action: HotkeyAction::OpenBank,
            enabled: true,
        },
        HotkeyBinding {
            key: Key::F4,
            action: HotkeyAction::ToggleLagKiller,
            enabled: true,
        },
    ]
}

fn key_from_name(name: &str) -> Option<Key> {
    AVAILABLE_KEYS
        .iter()
        .copied()
        .find(|k| k.name().eq_ignore_ascii_case(name))
}

fn serialize_hotkeys(enabled: bool, bindings: &[HotkeyBinding]) -> String {
    let list: Vec<Value> = bindings
        .iter()
        .map(|b| {
            json!({
                "key": b.key.name(),
                "action": b.action.as_id(),
                "enabled": b.enabled,
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "enabled": enabled,
        "bindings": list,
    }))
    .unwrap_or_else(|_| "{}".to_string())
}

fn parse_hotkeys(raw: &str) -> Option<(bool, Vec<HotkeyBinding>)> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let obj = val.as_object()?;
    let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let arr = obj.get("bindings").and_then(Value::as_array)?;
    let mut bindings = Vec::with_capacity(arr.len());
    for entry in arr {
        let Some(k_str) = entry.get("key").and_then(Value::as_str) else {
            continue;
        };
        let Some(a_str) = entry.get("action").and_then(Value::as_str) else {
            continue;
        };
        let Some(key) = key_from_name(k_str) else {
            continue;
        };
        let Some(action) = HotkeyAction::from_id(a_str) else {
            continue;
        };
        let row_enabled = entry
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        bindings.push(HotkeyBinding {
            key,
            action,
            enabled: row_enabled,
        });
    }
    Some((enabled, bindings))
}

fn load_hotkeys() -> (bool, Vec<HotkeyBinding>) {
    let path = hotkeys_file_path();
    if let Ok(raw) = std::fs::read_to_string(path)
        && let Some(parsed) = parse_hotkeys(&raw)
    {
        return parsed;
    }
    (true, default_bindings())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_json_roundtrip_preserves_flags_and_empty_list() {
        let sample = vec![
            HotkeyBinding {
                key: Key::F5,
                action: HotkeyAction::ShowBotManager,
                enabled: false,
            },
            HotkeyBinding {
                key: Key::Num9,
                action: HotkeyAction::ToggleLowResource,
                enabled: true,
            },
            HotkeyBinding {
                key: Key::Num0,
                action: HotkeyAction::ShowSniffer,
                enabled: true,
            },
        ];
        let json = serialize_hotkeys(false, &sample);
        let (enabled, parsed) = parse_hotkeys(&json).expect("valid hotkeys JSON");
        assert!(!enabled);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].key, Key::F5);
        assert_eq!(parsed[0].action, HotkeyAction::ShowBotManager);
        assert!(!parsed[0].enabled);
        assert_eq!(parsed[1].key, Key::Num9);
        assert_eq!(parsed[1].action, HotkeyAction::ToggleLowResource);
        assert!(parsed[1].enabled);
        assert_eq!(parsed[2].key, Key::Num0);
        assert_eq!(parsed[2].action, HotkeyAction::ShowSniffer);
        assert!(parsed[2].enabled);

        let empty_json = serialize_hotkeys(true, &[]);
        let (en2, parsed2) = parse_hotkeys(&empty_json).expect("empty bindings JSON");
        assert!(en2);
        assert!(parsed2.is_empty());
    }
}
