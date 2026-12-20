//! Grimlite Ri Tools modules: Accounts, Fast Travel, Loaders, Hotkeys, Cosmetics, and Packets.

pub mod accounts;
pub mod cosmetics;
pub mod floating_keys;
pub mod hotkeys;
pub mod loaders;
pub mod logs;
pub mod packets;
pub mod plugins;
pub mod smart_combat;
pub mod travels;

use crate::bot_managers::FileDialogFn;
use crate::maid::MaidWindow;
use crate::tools::accounts::AccountsWindow;
use crate::tools::cosmetics::CosmeticsWindow;
use crate::tools::floating_keys::FloatingKeysWindow;
use crate::tools::hotkeys::{HotkeyEffects, HotkeysWindow};
use crate::tools::loaders::LoadersWindow;
use crate::tools::logs::LogsWindow;
use crate::tools::packets::PacketsWindows;
use crate::tools::plugins::PluginsWindow;
use crate::tools::smart_combat::SmartCombatWindow;
use crate::tools::travels::TravelsWindow;
use egui::{Context, Key, Ui};
use grimlite_bot::Bot;
use std::sync::Arc;

pub struct ToolsWindows {
    pub accounts: AccountsWindow,
    pub maid: MaidWindow,
    pub travels: TravelsWindow,
    pub loaders: LoadersWindow,
    pub logs: LogsWindow,
    pub hotkeys: HotkeysWindow,
    pub floating_keys: FloatingKeysWindow,
    pub cosmetics: CosmeticsWindow,
    pub smart_combat: SmartCombatWindow,
    pub plugins: PluginsWindow,
    pub packets: PacketsWindows,
}

impl ToolsWindows {
    pub fn new(bot: Arc<Bot>) -> Self {
        Self {
            accounts: AccountsWindow::new(bot.clone()),
            maid: MaidWindow::new(bot.clone(), None, None),
            travels: TravelsWindow::new(bot.clone()),
            loaders: LoadersWindow::new(bot.clone()),
            logs: LogsWindow::new(bot.clone()),
            hotkeys: HotkeysWindow::new(bot.clone()),
            floating_keys: FloatingKeysWindow::new(),
            cosmetics: CosmeticsWindow::new(bot.clone()),
            smart_combat: SmartCombatWindow::new(bot.clone()),
            plugins: PluginsWindow::new(bot.clone()),
            packets: PacketsWindows::new(bot),
        }
    }

    pub fn set_maid_dialogs(
        &mut self,
        pick_json: Option<FileDialogFn>,
        save_json: Option<FileDialogFn>,
    ) {
        self.maid.set_dialogs(pick_json, save_json);
    }

    pub fn set_plugin_dialog(&mut self, pick_plugin: Option<FileDialogFn>) {
        self.plugins.set_plugin_dialog(pick_plugin);
    }

    /// Whether any tool window is currently open.
    pub fn has_open_window(&self) -> bool {
        self.accounts.open
            || self.maid.open
            || self.travels.open
            || self.loaders.open
            || self.logs.open
            || self.hotkeys.open
            || self.floating_keys.open
            || self.cosmetics.open
            || self.smart_combat.open
            || self.plugins.has_open_window()
            || self.packets.show_logger
            || self.packets.show_spammer
            || self.packets.show_tamperer
    }

    /// Renders the `Tools` dropdown menu items in the top navigation bar.
    pub fn menu_items(&mut self, ui: &mut Ui) {
        if ui
            .selectable_label(self.travels.open, "Fast Travel")
            .clicked()
        {
            self.travels.open = !self.travels.open;
            ui.close();
        }
        if ui
            .selectable_label(self.loaders.open, "Loader / Grabber")
            .clicked()
        {
            self.loaders.open = !self.loaders.open;
            ui.close();
        }
        if ui.selectable_label(self.hotkeys.open, "Hotkeys").clicked() {
            self.hotkeys.open = !self.hotkeys.open;
            ui.close();
        }
        #[cfg(target_os = "android")]
        if ui
            .selectable_label(self.floating_keys.open, "Floating Keys")
            .clicked()
        {
            self.floating_keys.open = !self.floating_keys.open;
            ui.close();
        }
        if ui
            .selectable_label(self.cosmetics.open, "Cosmetics")
            .clicked()
        {
            self.cosmetics.open = !self.cosmetics.open;
            ui.close();
        }
        if ui
            .selectable_label(self.smart_combat.open, "Smart Combat")
            .clicked()
        {
            self.smart_combat.open = !self.smart_combat.open;
            ui.close();
        }
        if ui.selectable_label(self.logs.open, "Logs").clicked() {
            self.logs.toggle();
            ui.close();
        }
    }

    /// Renders the `Packets` dropdown menu items in the top navigation bar.
    pub fn packets_menu_items(&mut self, ui: &mut Ui) {
        self.packets.menu_items(ui);
    }

    /// Renders the `Plugins` dropdown menu items in the top navigation bar.
    pub fn plugins_menu_items(&mut self, ui: &mut Ui) {
        self.plugins.menu_items(ui);
    }

    /// Polls active hotkeys and renders all open tool windows.
    pub fn show(&mut self, ctx: &Context) -> HotkeyEffects {
        #[cfg(target_os = "android")]
        self.floating_keys.show_overlay(ctx);

        let child_keys: Vec<Key> = ctx.data_mut(|d| {
            let buf = d.get_temp_mut_or_default::<Vec<Key>>(egui::Id::new(
                "grimlite_child_pressed_keys",
            ));
            std::mem::take(buf)
        });

        let effects = self.hotkeys.poll_with_keys(ctx, &child_keys);
        self.maid.poll_quick_hotkeys(ctx, &child_keys);

        if effects.toggle_maid {
            self.maid.open = !self.maid.open;
        }
        if effects.toggle_travels {
            self.travels.open = !self.travels.open;
        }
        if effects.toggle_loaders {
            self.loaders.open = !self.loaders.open;
        }
        if effects.toggle_cosmetics {
            self.cosmetics.open = !self.cosmetics.open;
        }
        if effects.toggle_sniffer {
            self.packets.show_logger = !self.packets.show_logger;
        }
        if effects.toggle_spammer {
            self.packets.show_spammer = !self.packets.show_spammer;
        }

        self.accounts.show(ctx);
        self.maid.show(ctx);
        self.travels.show(ctx);
        self.loaders.show(ctx);
        self.logs.show(ctx);
        self.hotkeys.show(ctx);
        #[cfg(target_os = "android")]
        self.floating_keys.show(ctx);
        self.cosmetics.show(ctx);
        self.smart_combat.show(ctx);
        self.plugins.show(ctx);
        self.packets.show(ctx);
        effects
    }
}
