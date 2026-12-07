//! Grimlite-Li inspired Bot Manager Editor (split per tab under `bot_managers/`):
//! - Left column: persistent full-width list explorer (`explorer.rs`)
//! - Right column: tabbed command & config builders (`combat`, `skills`, `map`, `item`,
//!   `quest`, `misc`, `misc2`, `options`, `bots`, `info`).

mod bots;
mod combat;
mod explorer;
mod info;
mod item;
mod map;
mod misc;
mod misc2;
mod options;
mod quest;
mod skills;

use crate::command_editor::CommandEditorWindow;
use crate::show_detached_window_sized_ex;
use crate::theme;
use egui::{Context, ScrollArea, Ui};
use grimlite_bot::Bot;
use grimlite_bot::gbot::{BoostEntry, BotCommand, QuestEntry, SkillEntry, StatementKind};
use grimlite_bot::handlers::SpecialZone;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};


pub type FileDialogFn = Box<dyn Fn() -> Option<PathBuf> + Send + Sync>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Commands,
    Skills,
    Quests,
    Drops,
    Items,
}

impl ListKind {
    const ALL: &[Self] = &[
        Self::Commands,
        Self::Skills,
        Self::Quests,
        Self::Drops,
        Self::Items,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Commands => "Commands",
            Self::Skills => "Skills",
            Self::Quests => "Quests",
            Self::Drops => "Drops",
            Self::Items => "Items",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightTab {
    Combat,
    Skills,
    Map,
    Item,
    Quest,
    Misc,
    Misc2,
    Options,
    Bots,
    Info,
}

impl RightTab {
    const ALL: &[Self] = &[
        Self::Combat,
        Self::Skills,
        Self::Map,
        Self::Item,
        Self::Quest,
        Self::Misc,
        Self::Misc2,
        Self::Options,
        Self::Bots,
        Self::Info,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Combat => "Combat",
            Self::Skills => "Skills",
            Self::Map => "Map",
            Self::Item => "Item",
            Self::Quest => "Quest",
            Self::Misc => "Misc",
            Self::Misc2 => "Misc 2",
            Self::Options => "Options",
            Self::Bots => "Bots",
            Self::Info => "Info",
        }
    }
}

#[derive(Clone, Default)]
enum ClipboardBuffer {
    #[default]
    Empty,
    Commands(Vec<BotCommand>),
    Skills(Vec<SkillEntry>),
    Quests(Vec<QuestEntry>),
    Drops(Vec<String>),
    Items(Vec<String>),
}

pub struct BotManagerWindow {
    bot: Arc<Bot>,
    pick_gbot: Option<FileDialogFn>,
    save_gbot: Option<FileDialogFn>,
    pick_bots_folder: Option<FileDialogFn>,

    // Left list explorer state (multi-select + copy/paste + reactive search)
    list_kind: ListKind,
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
    last_scrolled_idx: Option<usize>,
    clipboard: ClipboardBuffer,
    right_collapsed: bool,
    cmd_held: bool,
    search_text: String,
    clear_all_lists: bool,
    command_editor: CommandEditorWindow,

    // Right tab state
    tab: RightTab,
    status: String,
    bot_files_search: String,
    active_bot_file: String,
    bots_folder: Option<PathBuf>,
    disk_bot_files: Vec<bots::DiskBotFile>,
    disk_bots_loaded: bool,

    // Combat inputs
    combat_monster: String,
    combat_hunt: bool,
    kf_is_temp: bool,
    kf_hunt: bool,
    kf_monster: String,
    kf_item: String,
    kf_qty: String,

    // Skills tab inputs
    skill_idx: i32,
    safe_is_mp: bool,
    safe_lower: bool,
    safe_threshold: i32,
    skill_cmd_monster: String,
    skill_cmd_idx: i32,
    skill_cmd_wait: bool,
    skill_cmd_force: bool,
    skill_set_name: String,

    // Map inputs
    join_map: String,
    join_cell: String,
    join_pad: String,
    jump_cell: String,
    jump_pad: String,
    walk_x: i32,
    walk_y: i32,
    map_item_id: String,

    // Item inputs
    item_name: String,
    shop_id: String,
    shop_by_id: bool,
    shop_item_name: String,
    shop_item_id: String,
    shop_shop_item_id: String,
    buy_qty: String,

    // Quest inputs
    quest_id: String,
    quest_item_id: String,
    quest_complete_qty: i32,
    auto_quest_id: String,
    auto_quest_item_id: String,

    // Misc inputs
    delay_ms: String,
    beep_times: i32,
    misc_level: String,
    misc_fps: i32,
    goto_player_name: String,
    label_name: String,
    packet_text: String,
    packet_to_client: bool,
    log_text: String,

    // Misc 2 (Statement, Messages, Load Map, Temp Integer, Index, Special Handlers) inputs
    stmt_category: &'static str,
    stmt_kind: StatementKind,
    stmt_v1: String,
    stmt_v2: String,
    client_msg_text: String,
    load_map_swf: String,
    temp_int_name: String,
    temp_int_val: i32,
    index_val: i32,
    special_zone: SpecialZone,
    load_bot_name: String,
    load_bot_path: String,
    load_bot_pass_drops: bool,
    load_bot_pass_skills: bool,

    // Boosts picker cache (populated async off the UI thread)
    boosts_cache: Arc<Mutex<Vec<BoostEntry>>>,
    boost_selected_idx: usize,
}

impl BotManagerWindow {
    pub fn new(
        bot: Arc<Bot>,
        pick_gbot: Option<FileDialogFn>,
        save_gbot: Option<FileDialogFn>,
    ) -> Self {
        bot.runner
            .set_bundled_lookup(Arc::new(bots::lookup_bundled_bot_entry));
        Self {
            bot,
            pick_gbot,
            save_gbot,
            pick_bots_folder: None,
            list_kind: ListKind::Commands,
            selected: BTreeSet::new(),
            anchor: None,
            last_scrolled_idx: None,
            clipboard: ClipboardBuffer::Empty,
            right_collapsed: false,
            cmd_held: false,
            search_text: String::new(),
            clear_all_lists: false,
            command_editor: CommandEditorWindow::default(),
            tab: RightTab::Combat,
            status: String::new(),
            bot_files_search: String::new(),
            active_bot_file: String::new(),
            bots_folder: None,
            disk_bot_files: Vec::new(),
            disk_bots_loaded: false,
            combat_monster: "*".into(),
            combat_hunt: false,
            kf_is_temp: false,
            kf_hunt: false,
            kf_monster: "*".into(),
            kf_item: String::new(),
            kf_qty: "1".into(),
            skill_idx: 1,
            safe_is_mp: false,
            safe_lower: true,
            safe_threshold: 60,
            skill_cmd_monster: "*".into(),
            skill_cmd_idx: 1,
            skill_cmd_wait: false,
            skill_cmd_force: false,
            skill_set_name: String::new(),
            join_map: "battleon-99999".into(),
            join_cell: "Enter".into(),
            join_pad: "Spawn".into(),
            jump_cell: "Enter".into(),
            jump_pad: "Spawn".into(),
            walk_x: 480,
            walk_y: 350,
            map_item_id: String::new(),
            item_name: String::new(),
            shop_id: String::new(),
            shop_by_id: false,
            shop_item_name: String::new(),
            shop_item_id: String::new(),
            shop_shop_item_id: String::new(),
            buy_qty: "1".into(),
            quest_id: String::new(),
            quest_item_id: "-1".into(),
            quest_complete_qty: 1,
            auto_quest_id: String::new(),
            auto_quest_item_id: "-1".into(),
            delay_ms: "1000".into(),
            beep_times: 10,
            misc_level: String::new(),
            misc_fps: 24,
            goto_player_name: String::new(),
            label_name: String::new(),
            packet_text: String::new(),
            packet_to_client: false,
            log_text: String::new(),
            stmt_category: "Item",
            stmt_kind: StatementKind::InInventory,
            stmt_v1: String::new(),
            stmt_v2: "1".into(),
            client_msg_text: String::new(),
            load_map_swf: String::new(),
            temp_int_name: String::new(),
            temp_int_val: 0,
            index_val: 0,
            special_zone: SpecialZone::UltraDage,
            load_bot_name: String::new(),
            load_bot_path: String::new(),
            load_bot_pass_drops: true,
            load_bot_pass_skills: false,
            boosts_cache: Arc::new(Mutex::new(Vec::new())),
            boost_selected_idx: 0,
        }
    }

    pub fn show(&mut self, ctx: &Context, open: &mut bool) {
        let right_collapsed = self.right_collapsed;
        let mut toggle_right = false;
        let (def_size, min_size, max_w) = if right_collapsed {
            ([275.0, 385.0], Some([240.0, 260.0]), Some(360.0))
        } else {
            ([790.0, 385.0], Some([680.0, 280.0]), None)
        };

        show_detached_window_sized_ex(
            ctx,
            "grimlite_bot_manager",
            "Bot",
            def_size,
            min_size,
            max_w,
            open,
            |ui| {
                let (btn_rect, btn_resp) =
                    ui.allocate_exact_size(egui::vec2(20.0, 18.0), egui::Sense::click());
                let hovered = btn_resp.hovered();
                if hovered {
                    ui.painter().rect_filled(
                        btn_rect,
                        egui::CornerRadius::same(4),
                        theme::Palette::BG_BUTTON_HOVER,
                    );
                }
                let icon_col = if hovered {
                    egui::Color32::WHITE
                } else {
                    theme::Palette::TEXT_MUTED
                };
                let box_rect =
                    egui::Rect::from_center_size(btn_rect.center(), egui::vec2(12.0, 10.0));
                ui.painter().rect_stroke(
                    box_rect,
                    egui::CornerRadius::same(2),
                    egui::Stroke::new(1.2, icon_col),
                    egui::StrokeKind::Inside,
                );
                let split_x = box_rect.left() + 5.0;
                ui.painter().line_segment(
                    [
                        egui::pos2(split_x, box_rect.top()),
                        egui::pos2(split_x, box_rect.bottom()),
                    ],
                    egui::Stroke::new(1.2, icon_col),
                );
                if !right_collapsed {
                    let right_fill = egui::Rect::from_min_max(
                        egui::pos2(split_x + 1.0, box_rect.top() + 1.5),
                        egui::pos2(box_rect.right() - 1.5, box_rect.bottom() - 1.5),
                    );
                    ui.painter()
                        .rect_filled(right_fill, egui::CornerRadius::same(1), icon_col);
                }
                let btn_resp = btn_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if right_collapsed {
                        "Show right panel"
                    } else {
                        "Collapse right panel (compact)"
                    });
                if btn_resp.clicked() {
                    toggle_right = true;
                }
            },
            |ui| {
                // Compact density across the entire Bot Manager
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                ui.spacing_mut().interact_size.y = 20.0;

                let mut cfg = self.bot.runner.config();
                let mut dirty = false;
                self.cmd_held = ui.input(|i| i.modifiers.command);

                // Keyboard shortcuts for the list (Cmd/Ctrl+Up/Down, Cmd/Ctrl+C/V, Delete)
                dirty |= self.handle_list_shortcuts(ui, &mut cfg);

                if right_collapsed {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                    ui.spacing_mut().button_padding = egui::vec2(5.0, 2.0);
                    dirty |= self.show_left_explorer(ui, &mut cfg);
                } else {
                    // Left column: List Explorer (Commands / Skills / Quests / Drops)
                    egui::Panel::left("bot_mgr_left_list")
                        .default_size(255.0)
                        .min_size(220.0)
                        .max_size(350.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                            ui.spacing_mut().button_padding = egui::vec2(5.0, 2.0);
                            dirty |= self.show_left_explorer(ui, &mut cfg);
                        });

                    // Right column: Tab bar + active tab content
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                        ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for &t in RightTab::ALL {
                                ui.selectable_value(&mut self.tab, t, t.label());
                            }
                        });
                        ui.separator();

                        ScrollArea::vertical()
                            .id_salt("bot_mgr_right_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let inner_w = (ui.available_width() - 2.0).floor().max(60.0);
                                ui.set_max_width(inner_w);
                                match self.tab {
                                    RightTab::Combat => dirty |= self.show_combat_tab(ui, &mut cfg),
                                    RightTab::Skills => dirty |= self.show_skills_tab(ui, &mut cfg),
                                    RightTab::Map => dirty |= self.show_map_tab(ui, &mut cfg),
                                    RightTab::Item => dirty |= self.show_item_tab(ui, &mut cfg),
                                    RightTab::Quest => dirty |= self.show_quest_tab(ui, &mut cfg),
                                    RightTab::Misc => dirty |= self.show_misc_tab(ui, &mut cfg),
                                    RightTab::Misc2 => dirty |= self.show_misc2_tab(ui, &mut cfg),
                                    RightTab::Options => dirty |= self.show_options_tab(ui, &mut cfg),
                                    RightTab::Bots => self.show_bots_tab(ui, &mut cfg, &mut dirty),
                                    RightTab::Info => self.show_info_tab(ui, &cfg),
                                }
                            });
                    });
                }

                if dirty {
                    self.bot.runner.update_config(cfg);
                }
            },
        );
        if toggle_right {
            self.right_collapsed = !self.right_collapsed;
        }

        // Render detached Command Editor window (opened by double-clicking a list item)
        let mut cfg = self.bot.runner.config();
        if self.command_editor.show(ctx, &mut cfg) {
            self.bot.runner.update_config(cfg);
        }
        if !*open {
            self.command_editor.close();
        }
    }

    pub fn set_bots_folder_dialog(&mut self, pick_folder: Option<FileDialogFn>) {
        self.pick_bots_folder = pick_folder;
    }

    pub fn set_bots_folder(&mut self, folder: PathBuf) {
        bots::set_bots_folder_on_window(self, folder);
    }

    pub fn apply_picked_bots_folder(&mut self, src_folder: &std::path::Path) {
        bots::apply_picked_bots_folder_on_window(self, src_folder);
    }

    pub fn load_gbot_from_path(&mut self, path: &std::path::Path) {
        match self.bot.load_gbot_file(path) {
            Ok(()) => {
                self.selected.clear();
                self.anchor = None;
                self.active_bot_file.clear();
                let name = path
                    .file_name()
                    .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                self.status = format!("Loaded: {name}");
            }
            Err(e) => self.status = format!("Load error: {e}"),
        }
    }

    pub fn notify_gbot_saved(&mut self, name: &str) {
        self.status = format!("Saved: {name}");
    }

    pub(super) fn refresh_inventory_boosts(&self) {
        let bot = self.bot.clone();
        let cache = self.boosts_cache.clone();
        let _ = std::thread::Builder::new()
            .name("bot-boosts-inv".into())
            .spawn(move || {
                let list = bot
                    .flash()
                    .map(|f| grimlite_bot::commands::item::list_inventory_boosts(&f))
                    .unwrap_or_default();
                if let Ok(mut guard) = cache.lock() {
                    *guard = list;
                }
            });
    }
}

pub(super) fn two_columns(ui: &mut Ui, add_contents: impl FnOnce(&mut [Ui])) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.columns(2, |cols| {
            for col in cols.iter_mut() {
                col.spacing_mut().item_spacing.x = 5.0;
            }
            add_contents(cols);
        });
    });
}

pub(super) fn group_box(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    theme::card(ui, title, add_contents);
}

pub(super) fn non_empty_or(s: &str, fallback: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        fallback.to_string()
    } else {
        t.to_string()
    }
}
