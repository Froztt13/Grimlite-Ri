//! Shared in-app GitHub Release update confirmation dialog & About update section.

use crate::theme::{self, Palette};
use egui::{Align2, Color32, Context, CornerRadius, Margin, OpenUrl, Order, RichText, ScrollArea, Stroke, Ui};
use grimlite_bot::updater::{AppFlavor, AppUpdater, GITHUB_RELEASES_PAGE, UpdateStatus};
use std::time::Duration;

const BETA_NOTICE: &str = "Grimlite Ri is currently in beta and under active development. Expect frequent development updates.";

/// Renders the "Updates" section with a manual "Check for Updates" button inside the About window.
pub fn show_about_update_section(ui: &mut Ui, updater: &AppUpdater) {
    let status = updater.status();
    let busy = matches!(
        status,
        UpdateStatus::Checking
            | UpdateStatus::Downloading { .. }
            | UpdateStatus::Installing
            | UpdateStatus::ReadyToRestart
    );
    if busy {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }

    theme::card(ui, "Updates", |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Current: v{}", updater.current_version()))
                    .small()
                    .color(Palette::TEXT_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn_label = if matches!(status, UpdateStatus::Checking) {
                    "Checking..."
                } else {
                    "Check for Updates"
                };
                if theme::primary_button_enabled(ui, !busy, btn_label, [126.0, 23.0]).clicked() {
                    updater.check_now(true);
                }
            });
        });

        ui.add_space(4.0);
        ui.label(
            RichText::new(BETA_NOTICE)
                .small()
                .color(Palette::TEXT_MUTED),
        );

        match &status {
            UpdateStatus::Idle => {}
            UpdateStatus::Checking => {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Checking GitHub releases...")
                        .small()
                        .color(Palette::TEXT_MUTED),
                );
            }
            UpdateStatus::UpToDate { latest } => {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("You are up to date (latest: v{latest})."))
                        .small()
                        .color(Palette::SUCCESS),
                );
            }
            UpdateStatus::Available(info) => {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Update v{} is available!", info.version))
                        .small()
                        .strong()
                        .color(Palette::WARNING),
                );
            }
            UpdateStatus::Downloading { progress, .. } => {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Downloading update... {:.0}%", progress * 100.0))
                        .small()
                        .color(Palette::TEXT_PRIMARY),
                );
            }
            UpdateStatus::Installing | UpdateStatus::ReadyToRestart => {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Installing update and restarting...")
                        .small()
                        .color(Palette::WARNING),
                );
            }
            UpdateStatus::InstallerLaunched => {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Confirm the Android installer prompt to finish updating.")
                        .small()
                        .color(Palette::WARNING),
                );
            }
            UpdateStatus::Failed { message, .. } => {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Update check failed: {message}"))
                        .small()
                        .color(Palette::DANGER),
                );
            }
        }
    });
}

/// Renders the centered in-app update confirmation / download progress modal when active.
pub fn show_update_dialog(ctx: &Context, updater: &AppUpdater) {
    let status = updater.status();
    if !updater.has_modal_open() {
        return;
    }

    if matches!(
        status,
        UpdateStatus::Downloading { .. } | UpdateStatus::Installing
    ) {
        ctx.request_repaint_after(Duration::from_millis(80));
    }

    if matches!(status, UpdateStatus::ReadyToRestart) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        std::process::exit(0);
    }

    let app_title = match updater.flavor() {
        AppFlavor::Desktop => "Grimlite Ri",
        AppFlavor::Headless => "Grimlite Ri Headless",
    };

    let mut open = true;
    let can_close = !matches!(
        status,
        UpdateStatus::Downloading { .. } | UpdateStatus::Installing
    );

    let bounds = ctx.content_rect();
    let is_available = matches!(status, UpdateStatus::Available(_));
    let mut win = egui::Window::new("Software Update")
        .id(egui::Id::new("grimlite_updater_modal"))
        .order(Order::Foreground)
        .title_bar(false)
        .frame(theme::window_frame(ctx))
        .collapsible(false)
        .resizable(true)
        .constrain_to(bounds);

    if is_available {
        let default_w = 460.0_f32.min((bounds.width() - 24.0).max(320.0));
        let default_h = 400.0_f32.min((bounds.height() - 24.0).max(260.0));
        win = win
            .pivot(Align2::CENTER_CENTER)
            .default_pos(bounds.center())
            .default_size([default_w, default_h])
            .min_size([340.0, 260.0])
            .max_size(bounds.size());
    } else {
        let default_w = 410.0_f32.min((bounds.width() - 24.0).max(320.0));
        win = win
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_size([default_w, 0.0])
            .min_size([320.0, 120.0]);
    }

    win.show(ctx, |ui| {
            let prev_spacing = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing.y = 0.0;
            theme::window_header(
                ui,
                "Software Update",
                Some(Palette::ACCENT_BRAND),
                None,
                if can_close { Some(&mut open) } else { None },
            );

            egui::Frame::NONE
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = prev_spacing;

                    match status {
                        UpdateStatus::Available(info) => {
                            egui::Panel::top("grimlite_updater_header")
                                .frame(egui::Frame::NONE)
                                .show_separator_line(false)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "A new version of {app_title} is available!"
                                        ))
                                        .strong()
                                        .size(13.0)
                                        .color(Color32::WHITE),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Installed: v{}   ->   Latest: v{}",
                                            updater.current_version(),
                                            info.version
                                        ))
                                        .small()
                                        .color(Palette::WARNING),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(BETA_NOTICE)
                                            .small()
                                            .color(Palette::TEXT_MUTED),
                                    );
                                    ui.add_space(8.0);
                                });

                            egui::Panel::bottom("grimlite_updater_footer")
                                .frame(egui::Frame::NONE)
                                .show_separator_line(false)
                                .show(ui, |ui| {
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        if info.asset_url.is_some() {
                                            if theme::primary_button(ui, "Update Now", [104.0, 24.0])
                                                .clicked()
                                            {
                                                updater.install_update(info.clone());
                                            }
                                        } else if theme::primary_button(
                                            ui,
                                            "Open Release",
                                            [108.0, 24.0],
                                        )
                                        .clicked()
                                        {
                                            ctx.open_url(OpenUrl::new_tab(info.html_url.clone()));
                                            updater.dismiss();
                                        }

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add_sized([68.0, 24.0], egui::Button::new("Later"))
                                                    .clicked()
                                                {
                                                    updater.dismiss();
                                                }
                                                if ui
                                                    .add_sized(
                                                        [92.0, 24.0],
                                                        egui::Button::new("Skip Version"),
                                                    )
                                                    .clicked()
                                                {
                                                    updater.skip_version(&info.version);
                                                }
                                            },
                                        );
                                    });
                                });

                            let notes = if info.body.trim().is_empty() {
                                "No release notes provided.".to_string()
                            } else {
                                info.body.trim().to_string()
                            };
                            egui::CentralPanel::default()
                                .frame(egui::Frame::NONE)
                                .show(ui, |ui| {
                                    egui::Frame::new()
                                        .fill(Palette::BG_INPUT)
                                        .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.set_height(ui.available_height());
                                            ScrollArea::vertical()
                                                .id_salt("grimlite_updater_notes")
                                                .auto_shrink([false, false])
                                                .show(ui, |ui| {
                                                    crate::markdown::show_markdown(ui, &notes);
                                                });
                                        });
                                });
                        }
                        UpdateStatus::Downloading {
                            progress,
                            downloaded,
                            total,
                        } => {
                            ui.label(
                                RichText::new(format!("Downloading {app_title} update..."))
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(8.0);
                            let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
                            let readout = if total > 0 {
                                let tot_mb = total as f64 / (1024.0 * 1024.0);
                                format!("{dl_mb:.1} / {tot_mb:.1} MB")
                            } else {
                                format!("{dl_mb:.1} MB")
                            };
                            theme::stat_bar(
                                ui,
                                &format!("{:.0}%", progress * 100.0),
                                &readout,
                                progress,
                                Palette::ACCENT_BRAND,
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Please wait while the update package is downloaded.")
                                    .small()
                                    .color(Palette::TEXT_MUTED),
                            );
                        }
                        UpdateStatus::Installing | UpdateStatus::ReadyToRestart => {
                            ui.label(
                                RichText::new("Installing update...")
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("The application will restart automatically.")
                                    .small()
                                    .color(Palette::TEXT_MUTED),
                            );
                        }
                        UpdateStatus::InstallerLaunched => {
                            ui.label(
                                RichText::new("Installing update...")
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(
                                    "Confirm the Android system prompt to finish updating.",
                                )
                                .small()
                                .color(Palette::TEXT_MUTED),
                            );
                            ui.add_space(10.0);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_sized([68.0, 24.0], egui::Button::new("Close"))
                                        .clicked()
                                    {
                                        updater.dismiss();
                                    }
                                },
                            );
                        }
                        UpdateStatus::Failed { message, .. } => {
                            ui.label(
                                RichText::new("Update Failed")
                                    .strong()
                                    .color(Palette::DANGER),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(message)
                                    .small()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if theme::primary_button(ui, "Open Releases Page", [132.0, 24.0])
                                    .clicked()
                                {
                                    ctx.open_url(OpenUrl::new_tab(GITHUB_RELEASES_PAGE));
                                    updater.dismiss();
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.add_sized([68.0, 24.0], egui::Button::new("Close")).clicked() {
                                            updater.dismiss();
                                        }
                                    },
                                );
                            });
                        }
                        _ => {}
                    }
                });
        });

    if !open && can_close {
        updater.dismiss();
    }
}
