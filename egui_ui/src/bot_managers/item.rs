//! Bot Manager — Item tab.

use super::{BotManagerWindow, group_box, two_columns};
use crate::theme;
use egui::{RichText, TextEdit, Ui};
use grimlite_bot::gbot::{BotCommand, BotConfig};

impl BotManagerWindow {
    // ---- Tab 4: Item ----

    pub(super) fn show_item_tab(&mut self, ui: &mut Ui, cfg: &mut BotConfig) -> bool {
        let mut dirty = false;
        two_columns(ui, |cols| {
            group_box(&mut cols[0], "Item Actions", |ui| {
                ui.label(RichText::new("Item Name").small().weak());
                ui.add(
                    TextEdit::singleline(&mut self.item_name)
                        .hint_text("Item name")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(5.0);
                let half = ((ui.available_width() - 5.0) * 0.5).max(60.0);
                let trimmed = self.item_name.trim().to_string();

                ui.horizontal(|ui| {
                    if theme::primary_button(ui, "Get Drop", [half, 22.0]).clicked()
                        && !trimmed.is_empty()
                    {
                        self.push_command(
                            cfg,
                            BotCommand::GetDrop {
                                item_name: trimmed.clone(),
                            },
                        );
                        dirty = true;
                    }
                    if theme::primary_button(ui, "Equip / Use", [half, 22.0]).clicked()
                        && !trimmed.is_empty()
                    {
                        self.push_command(
                            cfg,
                            BotCommand::Equip {
                                item_name: trimmed.clone(),
                            },
                        );
                        dirty = true;
                    }
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    if theme::primary_button(ui, "To Bank", [half, 22.0]).clicked()
                        && !trimmed.is_empty()
                    {
                        self.push_command(
                            cfg,
                            BotCommand::BankTransfer {
                                item_name: trimmed.clone(),
                                to_bank: true,
                            },
                        );
                        dirty = true;
                    }
                    if theme::primary_button(ui, "To Inv", [half, 22.0]).clicked()
                        && !trimmed.is_empty()
                    {
                        self.push_command(
                            cfg,
                            BotCommand::BankTransfer {
                                item_name: trimmed.clone(),
                                to_bank: false,
                            },
                        );
                        dirty = true;
                    }
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    if theme::primary_button(ui, "Sell", [half, 22.0]).clicked()
                        && !trimmed.is_empty()
                    {
                        self.push_command(
                            cfg,
                            BotCommand::Sell {
                                item_name: trimmed.clone(),
                            },
                        );
                        dirty = true;
                    }
                    if theme::primary_button(ui, "+ Whitelist", [half, 22.0]).clicked()
                        && !trimmed.is_empty()
                    {
                        if !cfg.drops.iter().any(|d| d.eq_ignore_ascii_case(&trimmed)) {
                            cfg.drops.push(trimmed.clone());
                            dirty = true;
                        }
                    }
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    if theme::primary_button(ui, "+ Unbank List", [half, 22.0])
                        .on_hover_text("Add item to the Unbank/Bank Items list")
                        .clicked()
                        && !trimmed.is_empty()
                    {
                        if !cfg.items.iter().any(|d| d.eq_ignore_ascii_case(&trimmed)) {
                            cfg.items.push(trimmed.clone());
                            dirty = true;
                        }
                    }
                    if theme::primary_button(ui, "+ Both", [half, 22.0])
                        .on_hover_text("Add item to both Drop Whitelist and Unbank/Bank Items list")
                        .clicked()
                        && !trimmed.is_empty()
                    {
                        if !cfg.drops.iter().any(|d| d.eq_ignore_ascii_case(&trimmed)) {
                            cfg.drops.push(trimmed.clone());
                            dirty = true;
                        }
                        if !cfg.items.iter().any(|d| d.eq_ignore_ascii_case(&trimmed)) {
                            cfg.items.push(trimmed.clone());
                            dirty = true;
                        }
                    }
                });
            });

            cols[0].add_space(8.0);
            group_box(&mut cols[0], "Map Item", |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary_button(ui, "+ Map Item", [92.0, 22.0]).clicked()
                            && let Ok(id) = self.map_item_id.trim().parse::<i32>()
                        {
                            self.push_command(cfg, BotCommand::MapItem { item_id: id });
                            dirty = true;
                        }
                        ui.add(
                            TextEdit::singleline(&mut self.map_item_id)
                                .hint_text("Map Item ID (e.g. 1234)")
                                .desired_width(ui.available_width().max(40.0)),
                        );
                    });
                });
            });

            group_box(&mut cols[1], "Shop", |ui| {
                theme::segmented_switch(
                    ui,
                    &mut self.shop_by_id,
                    "Item Name",
                    "Item ID",
                    ui.available_width(),
                );
                ui.add_space(5.0);
                if self.shop_by_id {
                    let half_w = ((ui.available_width() - 5.0) * 0.5).max(60.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(half_w);
                            ui.label(RichText::new("Item ID").small().weak());
                            ui.add(
                                TextEdit::singleline(&mut self.shop_item_id)
                                    .hint_text("Item ID")
                                    .desired_width(f32::INFINITY),
                            );
                        });
                        ui.vertical(|ui| {
                            ui.set_width(half_w);
                            ui.label(RichText::new("Shop Item ID").small().weak());
                            ui.add(
                                TextEdit::singleline(&mut self.shop_shop_item_id)
                                    .hint_text("Shop Item ID")
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    });
                } else {
                    ui.label(RichText::new("Item Name").small().weak());
                    ui.add(
                        TextEdit::singleline(&mut self.shop_item_name)
                            .hint_text("Item name to buy")
                            .desired_width(f32::INFINITY),
                    );
                }
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label("Shop ID");
                    ui.add(
                        TextEdit::singleline(&mut self.shop_id)
                            .hint_text("ID")
                            .desired_width(68.0),
                    );
                    ui.add_space(4.0);
                    ui.label("Qty");
                    ui.add(
                        TextEdit::singleline(&mut self.buy_qty)
                            .hint_text("1")
                            .desired_width(ui.available_width().max(38.0)),
                    );
                });
                ui.add_space(5.0);
                let half = ((ui.available_width() - 5.0) * 0.5).max(60.0);
                let shop_item = self.shop_item_name.trim().to_string();
                ui.horizontal(|ui| {
                    if theme::primary_button(ui, "Load Shop", [half, 22.0]).clicked()
                        && let Ok(id) = self.shop_id.trim().parse::<i32>()
                    {
                        self.push_command(cfg, BotCommand::LoadShop { shop_id: id });
                        dirty = true;
                    }
                    if theme::primary_button(ui, "Buy Item", [half, 22.0]).clicked()
                        && let Ok(id) = self.shop_id.trim().parse::<i32>()
                    {
                        let qty = self.buy_qty.trim().parse::<i32>().unwrap_or(1).max(1);
                        if self.shop_by_id {
                            if let Ok(item_id) = self.shop_item_id.trim().parse::<i32>() {
                                let shop_item_id =
                                    self.shop_shop_item_id.trim().parse::<i32>().unwrap_or(0);
                                self.push_command(
                                    cfg,
                                    BotCommand::Buy {
                                        shop_id: id,
                                        item_name: String::new(),
                                        qty,
                                        by_id: true,
                                        item_id,
                                        shop_item_id,
                                    },
                                );
                                dirty = true;
                            }
                        } else if !shop_item.is_empty() {
                            self.push_command(
                                cfg,
                                BotCommand::Buy {
                                    shop_id: id,
                                    item_name: shop_item,
                                    qty,
                                    by_id: false,
                                    item_id: 0,
                                    shop_item_id: 0,
                                },
                            );
                            dirty = true;
                        }
                    }
                });
            });

            cols[1].add_space(8.0);
            group_box(&mut cols[1], "Drop & Bank Rules", |ui| {
                dirty |=
                    crate::theme::checkbox(ui, &mut cfg.enable_pickup, "Enable Pickup").changed();
                dirty |= crate::theme::checkbox(
                    ui,
                    &mut cfg.enable_pickup_ac_tagged,
                    "Pickup All AC Tagged",
                )
                .changed();
                dirty |= crate::theme::checkbox(ui, &mut cfg.enable_pickup_all, "Pickup All Drops")
                    .changed();
                dirty |=
                    crate::theme::checkbox(ui, &mut cfg.enable_rejection, "Reject Unlisted Drops")
                        .changed();
                ui.separator();
                dirty |= crate::theme::checkbox(
                    ui,
                    &mut cfg.invent_on_start,
                    "Items to Invent on Start",
                )
                .on_hover_text("Automatically transfer listed Items from Bank to Inventory when the bot starts")
                .changed();
                dirty |= crate::theme::checkbox(
                    ui,
                    &mut cfg.bank_on_stop,
                    "Items to Bank on Stop",
                )
                .on_hover_text("Automatically transfer listed AC Items (non-equipped, non-Class) to Bank when the bot stops")
                .changed();
                ui.add_space(5.0);
                let half = ((ui.available_width() - 5.0) * 0.5).max(60.0);
                let can_transfer = !cfg.items.is_empty() && self.bot.is_logged_in();
                ui.horizontal(|ui| {
                    if theme::primary_button_enabled(ui, can_transfer, "Unbank Items", [half, 22.0])
                        .on_hover_text("Transfer all items in the Items list from Bank to Inventory now")
                        .clicked()
                    {
                        self.bot.spawn_unbank_items(cfg.items.clone());
                    }
                    if theme::primary_button_enabled(ui, can_transfer, "Bank Items", [half, 22.0])
                        .on_hover_text("Transfer eligible AC items in the Items list from Inventory to Bank now")
                        .clicked()
                    {
                        self.bot.spawn_banking_items(cfg.items.clone());
                    }
                });
            });
        });
        dirty
    }
}
