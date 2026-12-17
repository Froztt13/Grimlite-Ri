//! Bot Manager — Info tab.

use super::{BotManagerWindow, group_box, two_columns};
use crate::theme;
use egui::{CornerRadius, Margin, RichText, Stroke, Ui};
use grimlite_bot::gbot::BotConfig;

impl BotManagerWindow {
    // ---- Tab 10: Info ----

    pub(super) fn show_info_tab(&self, ui: &mut Ui, cfg: &BotConfig) {
        two_columns(ui, |cols| {
            group_box(&mut cols[0], "Bot Summary", |ui| {
                let loaded = self.bot.runner.loaded_name();
                egui::Grid::new("bot_info_summary_grid")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Loaded File").weak());
                        ui.add(
                            egui::Label::new(if loaded.is_empty() {
                                "(unsaved)"
                            } else {
                                &loaded
                            })
                            .wrap(),
                        );
                        ui.end_row();

                        ui.label(RichText::new("Commands").weak());
                        ui.label(cfg.commands.len().to_string());
                        ui.end_row();

                        ui.label(RichText::new("Skills").weak());
                        ui.label(cfg.skills.len().to_string());
                        ui.end_row();

                        ui.label(RichText::new("Quests").weak());
                        ui.label(cfg.quests.len().to_string());
                        ui.end_row();

                        ui.label(RichText::new("Drops").weak());
                        ui.label(cfg.drops.len().to_string());
                        ui.end_row();
                    });
            });

            group_box(&mut cols[1], "Shortcuts", |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                let max_w = ui.available_width();
                for (key, desc) in [
                    ("Double-click", "Edit item"),
                    ("Shift + Click", "Select range"),
                    ("Cmd/Ctrl + Click", "Toggle select / Insert below"),
                    ("Cmd/Ctrl + Up/Down", "Reorder selected"),
                    ("Cmd/Ctrl + C / X / V", "Copy / Cut / Paste (.gbot)"),
                    ("Cmd/Ctrl + D", "Duplicate selected"),
                    ("Delete / Backspace", "Remove selected"),
                ] {
                    ui.allocate_ui_with_layout(
                        egui::vec2(max_w, 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(5.0, 2.0);
                            ui.horizontal_wrapped(|ui| {
                                egui::Frame::new()
                                    .fill(theme::Palette::BG_INPUT)
                                    .stroke(Stroke::new(1.0, theme::Palette::BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(3))
                                    .inner_margin(Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(key)
                                                .size(10.5)
                                                .monospace()
                                                .strong()
                                                .color(theme::Palette::TEXT_PRIMARY),
                                        );
                                    });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(desc)
                                            .size(11.0)
                                            .color(theme::Palette::TEXT_MUTED),
                                    )
                                    .wrap(),
                                );
                            });
                        },
                    );
                }
            });
        });
    }
}
