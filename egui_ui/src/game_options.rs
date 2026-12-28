//! Standalone Game Options window.

use crate::bot_managers::FileDialogFn;
use crate::{
    DesktopFpsLimit, DesktopInterpolationBridge, MobileGraphicsApi, MobilePerfState,
    MobileRenderPreset, MobileVectorQuality, show_detached_window_sized, theme,
};
use egui::{Color32, Context, Margin, RichText, ScrollArea, Slider};
use grimlite_bot::Bot;
use grimlite_bot::host::FlashArg;
use std::sync::Arc;

/// Detached `Game Options` tool window (Gameplay toggles, Speed & FPS, Low Resource Mode,
/// Android Graphics & Memory controls, and Lag Killer Wallpaper).
pub struct GameOptionsWindow {
    bot: Arc<Bot>,
    pub open: bool,
    pick_image: Option<FileDialogFn>,
    mobile_perf: Option<Arc<MobilePerfState>>,
    desktop_interp: Option<Arc<DesktopInterpolationBridge>>,
    pending_restart_api: Option<MobileGraphicsApi>,
}

impl GameOptionsWindow {
    pub fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot,
            open: false,
            pick_image: None,
            mobile_perf: None,
            desktop_interp: None,
            pending_restart_api: None,
        }
    }

    pub fn has_modal_open(&self) -> bool {
        self.pending_restart_api.is_some()
    }

    pub fn set_image_dialog(&mut self, pick_image: Option<FileDialogFn>) {
        self.pick_image = pick_image;
    }

    pub fn set_mobile_perf(&mut self, mobile_perf: Arc<MobilePerfState>) {
        self.mobile_perf = Some(mobile_perf);
    }

    pub fn set_desktop_interp(&mut self, bridge: Arc<DesktopInterpolationBridge>) {
        self.desktop_interp = Some(bridge);
    }

    pub fn is_low_resource_mode(&self) -> bool {
        self.bot.options.is_low_resource_mode()
    }

    /// Renders the detached `Game Options` window when `self.open` is `true`, plus the
    /// centered Graphics API restart confirmation modal whenever active.
    pub fn show(&mut self, ctx: &Context) {
        if self.open {
            self.show_window(ctx);
        }
        self.show_graphics_restart_dialog(ctx);
    }

    fn show_window(&mut self, ctx: &Context) {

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
                                .on_hover_text("Only active while the bot is running")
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

                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(2.0);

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
                                            self.bot.set_low_resource_mode(!low_res);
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
                                let mut picked_api: Option<MobileGraphicsApi> = None;
                                ui.horizontal(|ui| {
                                    ui.label("Graphics API");
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            for api in [
                                                MobileGraphicsApi::SoftwareCpu,
                                                MobileGraphicsApi::Gl,
                                                MobileGraphicsApi::Vulkan,
                                                MobileGraphicsApi::Auto,
                                            ] {
                                                if ui
                                                    .selectable_label(
                                                        saved_api == api,
                                                        api.display_name(),
                                                    )
                                                    .clicked()
                                                {
                                                    picked_api = Some(api);
                                                }
                                            }
                                        },
                                    );
                                });
                                if let Some(new_api) = picked_api
                                    && new_api != saved_api
                                {
                                    perf.set_graphics_api(new_api);
                                    if perf.graphics_api_needs_restart() {
                                        self.pending_restart_api = Some(new_api);
                                    } else {
                                        self.pending_restart_api = None;
                                    }
                                }
                                let needs_restart = perf.graphics_api_needs_restart();
                                let backend_note = if active_backend.is_empty() {
                                    "Restart app to apply Graphics API".to_string()
                                } else if needs_restart {
                                    format!("Active: {active_backend} · restart required")
                                } else {
                                    format!("Active: {active_backend}")
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(backend_note)
                                            .small()
                                            .color(if needs_restart {
                                                theme::Palette::WARNING
                                            } else {
                                                theme::Palette::TEXT_MUTED
                                            }),
                                    );
                                    if needs_restart {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button("Restart").clicked() {
                                                    self.pending_restart_api =
                                                        Some(perf.graphics_api());
                                                }
                                            },
                                        );
                                    }
                                });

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
                                let vq = perf.vector_quality();
                                ui.horizontal(|ui| {
                                    ui.label("Vector Quality");
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .selectable_label(
                                                    vq == MobileVectorQuality::Low,
                                                    "Low",
                                                )
                                                .clicked()
                                            {
                                                perf.set_vector_quality(MobileVectorQuality::Low);
                                            }
                                            if ui
                                                .selectable_label(
                                                    vq == MobileVectorQuality::Medium,
                                                    "Medium",
                                                )
                                                .clicked()
                                            {
                                                perf.set_vector_quality(
                                                    MobileVectorQuality::Medium,
                                                );
                                            }
                                            if ui
                                                .selectable_label(
                                                    vq == MobileVectorQuality::High,
                                                    "High",
                                                )
                                                .clicked()
                                            {
                                                perf.set_vector_quality(MobileVectorQuality::High);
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
                                if interp && perf.interpolation_power_paused() {
                                    ui.label(
                                        RichText::new(
                                            "Auto-paused while Battery Saver or thermal protection is active.",
                                        )
                                        .small()
                                        .color(theme::Palette::WARNING),
                                    );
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

                            ui.add_space(5.0);

                            theme::card(ui, "Background Event Alerts", |ui| {
                                let mut qol = perf.qol_settings();
                                let mut changed = false;
                                changed |= theme::checkbox(
                                    ui,
                                    &mut qol.alert_disconnect,
                                    "Disconnect / Kicked",
                                )
                                .changed();
                                changed |= theme::checkbox(
                                    ui,
                                    &mut qol.alert_bot_stopped,
                                    "Bot Stopped / Finished",
                                )
                                .changed();
                                changed |= theme::checkbox(
                                    ui,
                                    &mut qol.alert_whisper,
                                    "Incoming Whispers",
                                )
                                .changed();
                                changed |= theme::checkbox(
                                    ui,
                                    &mut qol.alert_whitelist_drop,
                                    "Whitelisted Drops",
                                )
                                .changed();
                                if changed {
                                    perf.update_qol_settings(|s| {
                                        s.alert_disconnect = qol.alert_disconnect;
                                        s.alert_bot_stopped = qol.alert_bot_stopped;
                                        s.alert_whisper = qol.alert_whisper;
                                        s.alert_whitelist_drop = qol.alert_whitelist_drop;
                                        s.alert_staff_detected = true;
                                    });
                                }
                            });
                        }

                        if let Some(ref bridge) = self.desktop_interp {
                            let snap = bridge.read();
                            ui.add_space(5.0);
                            theme::card(ui, "Display & Rendering", |ui| {
                                let mut interp = snap.enabled;
                                if theme::checkbox(ui, &mut interp, "Frame Interpolation")
                                    .on_hover_text(
                                        "Draw in-between frames at your monitor's refresh rate without changing game logic speed.",
                                    )
                                    .changed()
                                {
                                    bridge.set_enabled(interp);
                                }
                                if snap.enabled {
                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Frame Pacing");
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .selectable_label(snap.uncapped, "Uncapped")
                                                    .on_hover_text("Best for G-Sync / FreeSync displays")
                                                    .clicked()
                                                    && !snap.uncapped
                                                {
                                                    bridge.set_uncapped(true);
                                                }
                                                if ui
                                                    .selectable_label(!snap.uncapped, "V-sync")
                                                    .clicked()
                                                    && snap.uncapped
                                                {
                                                    bridge.set_uncapped(false);
                                                }
                                            },
                                        );
                                    });
                                    if snap.uncapped {
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            ui.label("FPS Limit");
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    for (label, val) in [
                                                        ("240", DesktopFpsLimit::Fixed(240)),
                                                        ("144", DesktopFpsLimit::Fixed(144)),
                                                        ("120", DesktopFpsLimit::Fixed(120)),
                                                        ("Screen", DesktopFpsLimit::Screen),
                                                        ("Off", DesktopFpsLimit::Off),
                                                    ] {
                                                        if ui
                                                            .selectable_label(
                                                                snap.fps_limit == val,
                                                                label,
                                                            )
                                                            .clicked()
                                                            && snap.fps_limit != val
                                                        {
                                                            bridge.set_fps_limit(val);
                                                        }
                                                    }
                                                },
                                            );
                                        });
                                    }
                                }
                                ui.add_space(2.0);
                                let mut show_fps = snap.show_fps;
                                if theme::checkbox(ui, &mut show_fps, "Show FPS Counter").changed()
                                {
                                    bridge.set_show_fps(show_fps);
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
                    });
            },
        );

        if changed {
            self.bot.apply_live_options(opts);
        }
        self.open = open;
    }

    fn show_graphics_restart_dialog(&mut self, ctx: &Context) {
        let Some(target_api) = self.pending_restart_api else {
            return;
        };
        let Some(perf) = self.mobile_perf.clone() else {
            self.pending_restart_api = None;
            return;
        };

        let mut keep_open = true;
        let mut restart_now = false;

        let modal_resp = egui::Modal::new(egui::Id::new("grimlite_graphics_restart_modal"))
            .frame(theme::window_frame(ctx))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                let prev_spacing = ui.spacing().item_spacing;
                ui.spacing_mut().item_spacing.y = 0.0;

                theme::window_header(
                    ui,
                    "Restart Required",
                    Some(theme::Palette::ACCENT_BRAND),
                    None,
                    Some(&mut keep_open),
                );

                egui::Frame::NONE
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = prev_spacing;

                        ui.label(
                            RichText::new(format!(
                                "Graphics API set to {}.",
                                target_api.display_name()
                            ))
                            .strong()
                            .size(13.0)
                            .color(Color32::WHITE),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Grimlite Ri needs to restart to initialize the new graphics backend.",
                            )
                            .color(theme::Palette::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Restarting will disconnect active sessions and stop running bots. Choose Later to apply on next launch.",
                            )
                            .small()
                            .color(theme::Palette::TEXT_MUTED),
                        );

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if theme::primary_button(ui, "Restart Now", [112.0, 28.0]).clicked() {
                                restart_now = true;
                                keep_open = false;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_sized([80.0, 28.0], egui::Button::new("Later"))
                                        .clicked()
                                    {
                                        keep_open = false;
                                    }
                                },
                            );
                        });
                    });
            });

        if modal_resp.should_close() {
            keep_open = false;
        }

        if restart_now {
            self.pending_restart_api = None;
            perf.trigger_restart_app();
        } else if !keep_open {
            self.pending_restart_api = None;
        }
    }
}
