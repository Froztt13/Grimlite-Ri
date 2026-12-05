//! Standalone Game Options window & Low Resource Mode canvas overlay.

use crate::bot_managers::FileDialogFn;
use crate::{MobileGraphicsApi, MobilePerfState, MobileRenderPreset, show_detached_window_sized, theme};
use egui::{Align2, Area, Color32, Context, CornerRadius, Frame, Id, Margin, Order, RichText, ScrollArea, Slider, Stroke};
use grimlite_bot::Bot;
use grimlite_bot::host::FlashArg;
use std::sync::Arc;
use std::time::Duration;

/// Detached `Game Options` tool window (Gameplay toggles, Speed & FPS, Low Resource Mode,
/// Android Graphics & Memory controls, and Lag Killer Wallpaper).
pub struct GameOptionsWindow {
    bot: Arc<Bot>,
    pub open: bool,
    pick_image: Option<FileDialogFn>,
    mobile_perf: Option<Arc<MobilePerfState>>,
}

impl GameOptionsWindow {
    pub fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot,
            open: false,
            pick_image: None,
            mobile_perf: None,
        }
    }

    pub fn set_image_dialog(&mut self, pick_image: Option<FileDialogFn>) {
        self.pick_image = pick_image;
    }

    pub fn set_mobile_perf(&mut self, mobile_perf: Arc<MobilePerfState>) {
        self.mobile_perf = Some(mobile_perf);
    }

    pub fn is_low_resource_mode(&self) -> bool {
        self.bot.options.is_low_resource_mode()
    }

    /// Renders the detached `Game Options` window when `self.open` is `true`.
    pub fn show(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }

        let mut opts = self.bot.options.get();
        let mut open = self.open;
        let mut changed = false;
        let has_mobile_perf = self.mobile_perf.is_some();
        let default_size = if has_mobile_perf {
            [340.0, 520.0]
        } else {
            [325.0, 415.0]
        };

        show_detached_window_sized(
            ctx,
            "grimlite_options",
            "Game Options",
            default_size,
            Some([300.0, 340.0]),
            &mut open,
            |ui| {
                ScrollArea::vertical()
                    .id_salt("grimlite_options_scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                        ui.spacing_mut().button_padding = egui::vec2(5.0, 2.0);
                        ui.spacing_mut().interact_size.y = 20.0;

                        theme::card(ui, "Gameplay", |ui| {
                            ui.columns(2, |cols| {
                                cols[0].spacing_mut().item_spacing.y = 4.0;
                                cols[1].spacing_mut().item_spacing.y = 4.0;
                                changed |= theme::checkbox(
                                    &mut cols[0],
                                    &mut opts.infinite_range,
                                    "Infinite Range",
                                )
                                .changed();
                                changed |= theme::checkbox(
                                    &mut cols[0],
                                    &mut opts.enemy_magnet,
                                    "Enemy Magnet",
                                )
                                .changed();
                                changed |= theme::checkbox(
                                    &mut cols[0],
                                    &mut opts.skip_cutscenes,
                                    "Skip Cutscenes",
                                )
                                .changed();
                                changed |= theme::checkbox(
                                    &mut cols[0],
                                    &mut opts.anti_counter,
                                    "Anti Counter",
                                )
                                .changed();

                                changed |= theme::checkbox(
                                    &mut cols[1],
                                    &mut opts.provoke_monsters,
                                    "Provoke Monsters",
                                )
                                .changed();
                                changed |= theme::checkbox(
                                    &mut cols[1],
                                    &mut opts.lag_killer,
                                    "Lag Killer",
                                )
                                .changed();
                                if theme::checkbox(
                                    &mut cols[1],
                                    &mut opts.hide_players,
                                    "Hide Players",
                                )
                                .changed()
                                {
                                    changed = true;
                                    self.bot.spawn_flash_action(
                                        "setHidePlayers",
                                        vec![FlashArg::Bool(opts.hide_players)],
                                    );
                                }
                                changed |= theme::checkbox(
                                    &mut cols[1],
                                    &mut opts.disable_animations,
                                    "Disable FX / Anims",
                                )
                                .changed();
                            });
                        });

                        ui.add_space(5.0);

                        theme::card(ui, "Speed & FPS", |ui| {
                            egui::Grid::new("game_opts_sliders_grid")
                                .num_columns(2)
                                .spacing([8.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label("Walk Speed");
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(Slider::new(&mut opts.walk_speed, 4..=40))
                                            .changed()
                                        {
                                            opts.walk_speed_enabled = opts.walk_speed != 8;
                                            changed = true;
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("Stage FPS");
                                    changed |= ui
                                        .add(Slider::new(&mut opts.fps, 10..=60))
                                        .changed();
                                    ui.end_row();
                                });
                        });

                        ui.add_space(5.0);

                        theme::card(ui, "Low Resource Mode", |ui| {
                            let low_res = self.bot.options.is_low_resource_mode();
                            ui.horizontal(|ui| {
                                ui.label("Disable Flash Render");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if theme::toggle_button(
                                            ui,
                                            low_res,
                                            true,
                                            "Off",
                                            "Active",
                                            Some([78.0, 22.0]),
                                        )
                                        .clicked()
                                        {
                                            self.bot.options.set_low_resource_mode(!low_res);
                                        }
                                    },
                                );
                            });
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(
                                    "Suspends Flash GPU rendering (headless-style) while keeping bots, scripts, and network active for long botting or multi-account.",
                                )
                                .small()
                                .color(theme::Palette::TEXT_MUTED),
                            );
                        });

                        if let Some(perf) = self.mobile_perf.clone() {
                            ui.add_space(5.0);
                            theme::card(ui, "Graphics & Memory (Android)", |ui| {
                                let saved_api = perf.graphics_api();
                                let active_backend = perf.active_backend();
                                ui.horizontal(|ui| {
                                    ui.label("Graphics API");
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .selectable_label(
                                                    saved_api == MobileGraphicsApi::Gl,
                                                    "OpenGL ES",
                                                )
                                                .clicked()
                                            {
                                                perf.set_graphics_api(MobileGraphicsApi::Gl);
                                            }
                                            if ui
                                                .selectable_label(
                                                    saved_api == MobileGraphicsApi::Vulkan,
                                                    "Vulkan",
                                                )
                                                .clicked()
                                            {
                                                perf.set_graphics_api(MobileGraphicsApi::Vulkan);
                                            }
                                            if ui
                                                .selectable_label(
                                                    saved_api == MobileGraphicsApi::Auto,
                                                    "Auto",
                                                )
                                                .clicked()
                                            {
                                                perf.set_graphics_api(MobileGraphicsApi::Auto);
                                            }
                                        },
                                    );
                                });
                                let needs_restart = match saved_api {
                                    MobileGraphicsApi::Vulkan => active_backend != "vulkan",
                                    MobileGraphicsApi::Gl => active_backend != "gl",
                                    MobileGraphicsApi::Auto => false,
                                };
                                let backend_note = if active_backend.is_empty() {
                                    "Restart app to apply Graphics API".to_string()
                                } else if needs_restart {
                                    format!("Active: {active_backend} · restart app to apply")
                                } else {
                                    format!("Active: {active_backend}")
                                };
                                ui.label(
                                    RichText::new(backend_note)
                                        .small()
                                        .color(if needs_restart {
                                            theme::Palette::WARNING
                                        } else {
                                            theme::Palette::TEXT_MUTED
                                        }),
                                );

                                ui.add_space(3.0);
                                let preset = perf.render_preset();
                                ui.horizontal(|ui| {
                                    ui.label("Render Scale");
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .selectable_label(
                                                    preset == MobileRenderPreset::Fast540p,
                                                    "540p",
                                                )
                                                .clicked()
                                            {
                                                perf.set_render_preset(
                                                    MobileRenderPreset::Fast540p,
                                                );
                                            }
                                            if ui
                                                .selectable_label(
                                                    preset == MobileRenderPreset::Balanced660p,
                                                    "660p",
                                                )
                                                .clicked()
                                            {
                                                perf.set_render_preset(
                                                    MobileRenderPreset::Balanced660p,
                                                );
                                            }
                                            if ui
                                                .selectable_label(
                                                    preset == MobileRenderPreset::Native,
                                                    "Native",
                                                )
                                                .clicked()
                                            {
                                                perf.set_render_preset(MobileRenderPreset::Native);
                                            }
                                        },
                                    );
                                });

                                ui.add_space(3.0);
                                let mut interp = perf.frame_interpolation();
                                if theme::checkbox(
                                    ui,
                                    &mut interp,
                                    "Frame Interpolation (60-120 Hz Smoothness)",
                                )
                                .changed()
                                {
                                    perf.set_frame_interpolation(interp);
                                }

                                ui.add_space(2.0);
                                let mut show_fps = perf.show_fps();
                                ui.horizontal(|ui| {
                                    if theme::checkbox(ui, &mut show_fps, "Show Rendered FPS")
                                        .changed()
                                    {
                                        perf.set_show_fps(show_fps);
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("Free Memory Now").clicked() {
                                                perf.trigger_free_memory();
                                            }
                                        },
                                    );
                                });
                                let free_status = perf.free_status();
                                if !free_status.is_empty() {
                                    ui.label(
                                        RichText::new(free_status)
                                            .small()
                                            .color(theme::Palette::SUCCESS),
                                    );
                                }
                            });
                        }

                        ui.add_space(5.0);

                        theme::card(ui, "Lag Killer Wallpaper", |ui| {
                            let has_wp = opts.lag_killer_image.is_some();
                            let display = if has_wp {
                                "Cached (960×550)"
                            } else {
                                "None (Black)"
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(display)
                                        .small()
                                        .color(if has_wp {
                                            theme::Palette::SUCCESS
                                        } else {
                                            theme::Palette::TEXT_MUTED
                                        }),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if has_wp && ui.button("Clear").clicked() {
                                            grimlite_bot::options::clear_lag_killer_wallpaper_cache();
                                            opts.lag_killer_image = None;
                                            changed = true;
                                        }
                                        if ui
                                            .button("Choose...")
                                            .on_hover_text(
                                                "Pick PNG/JPG — auto-cropped to 960×550 and saved to cache",
                                            )
                                            .clicked()
                                            && let Some(ref picker) = self.pick_image
                                            && let Some(path) = picker()
                                        {
                                            match grimlite_bot::options::prepare_lag_killer_wallpaper(
                                                &path,
                                            ) {
                                                Ok(cached) => {
                                                    opts.lag_killer_image = Some(
                                                        cached.to_string_lossy().to_string(),
                                                    );
                                                    opts.lag_killer_image_rev = opts
                                                        .lag_killer_image_rev
                                                        .wrapping_add(1);
                                                    changed = true;
                                                }
                                                Err(e) => {
                                                    self.bot
                                                        .logs
                                                        .push_debug(format!("[LagKiller] {e}"));
                                                }
                                            }
                                        }
                                    },
                                );
                            });
                        });

                        ui.add_space(5.0);

                        theme::card(ui, "Spawn Point", |ui| {
                            let cell = self.bot.player_snapshot().cell;
                            let display_cell = if cell.is_empty() {
                                "Not in map".to_string()
                            } else {
                                format!("Current cell: {cell}")
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(display_cell)
                                        .small()
                                        .color(theme::Palette::TEXT_MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if theme::primary_button(
                                            ui,
                                            "Set Spawn Point",
                                            [116.0, 22.0],
                                        )
                                        .on_hover_text("Sets the respawn point to the current cell")
                                        .clicked()
                                        {
                                            self.bot.spawn_flash_action("setSpawnPoint", vec![]);
                                        }
                                    },
                                );
                            });
                        });
                    });
            },
        );

        if changed {
            self.bot.apply_live_options(opts);
        }
        self.open = open;
    }

    /// Renders a lightweight centered status card over the dark canvas while Low Resource Mode is active.
    /// Placed on `Order::Background` so all tool windows and dialogs float cleanly on top.
    pub fn show_low_resource_overlay(&self, ctx: &Context) {
        if !self.bot.options.is_low_resource_mode() {
            return;
        }

        // Gentle 1 Hz refresh so live telemetry stays current at near-zero CPU/GPU cost.
        ctx.request_repaint_after(Duration::from_secs(1));

        let snap = self.bot.player_snapshot();
        let bot_on = self.bot.runner.is_running();
        let maid_on = self.bot.maid.is_running();
        let aa_on = self.bot.auto_attack.is_running();

        Area::new(Id::new("grimlite_low_resource_overlay"))
            .order(Order::Middle)
            .interactable(true)
            .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 14.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0, theme::Palette::BORDER_CONTROL))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(22, 16))
                    .show(ui, |ui| {
                        ui.set_width(290.0);
                        ui.vertical_centered(|ui| {
                            ui.horizontal(|ui| {
                                let (bar, _) = ui.allocate_exact_size(
                                    egui::vec2(3.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    bar,
                                    CornerRadius::same(1),
                                    theme::Palette::ACCENT_BRAND,
                                );
                                ui.label(
                                    RichText::new("Low Resource Mode")
                                        .size(15.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                            });
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(
                                    "Flash rendering paused — bot & network remain active",
                                )
                                .small()
                                .color(theme::Palette::TEXT_MUTED),
                            );
                        });

                        ui.add_space(10.0);

                        Frame::new()
                            .fill(theme::Palette::BG_INPUT)
                            .stroke(Stroke::new(1.0, theme::Palette::BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                theme::player_telemetry(ui, &snap);
                                if !snap.map.is_empty() {
                                    ui.add_space(4.0);
                                    let loc = if snap.cell.is_empty() {
                                        snap.map.clone()
                                    } else {
                                        format!("{} ({})", snap.map, snap.cell)
                                    };
                                    ui.label(
                                        RichText::new(format!("Map: {loc}"))
                                            .small()
                                            .color(theme::Palette::TEXT_MUTED),
                                    );
                                }
                            });

                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            let badge = |ui: &mut egui::Ui, label: &str, active: bool| {
                                let (bg, fg) = if active {
                                    (theme::Palette::SUCCESS_BG, theme::Palette::SUCCESS)
                                } else {
                                    (theme::Palette::BG_BUTTON, theme::Palette::TEXT_MUTED)
                                };
                                Frame::new()
                                    .fill(bg)
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(label).small().strong().color(fg));
                                    });
                            };
                            badge(ui, if bot_on { "Bot: ON" } else { "Bot: OFF" }, bot_on);
                            badge(ui, if maid_on { "Maid: ON" } else { "Maid: OFF" }, maid_on);
                            badge(ui, if aa_on { "AA: ON" } else { "AA: OFF" }, aa_on);
                        });

                        ui.add_space(12.0);

                        ui.vertical_centered(|ui| {
                            if theme::primary_button(ui, "Restore Flash Rendering", [190.0, 26.0])
                                .clicked()
                            {
                                self.bot.options.set_low_resource_mode(false);
                                ctx.request_repaint();
                            }
                        });
                    });
            });
    }
}
