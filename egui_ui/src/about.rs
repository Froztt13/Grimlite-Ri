//! Detached About Grimlite Ri window (app info, docs/GitHub links, updater, and resource monitor).

use crate::{show_detached_window_sized, system, theme, updater};
use egui::{Color32, Context, RichText, ScrollArea};
use grimlite_bot::updater::AppUpdater;

const GITHUB_URL: &str = "https://github.com/Froztt13/Grimlite-Ri";
const DOCS_URL: &str = "https://froztt13.github.io/Grimlite-Ri/";

/// Detached About window with version info, documentation/GitHub links, updater, and live CPU/RAM monitor.
#[derive(Default)]
pub struct AboutWindow {
    pub open: bool,
    resources: system::ResourceMonitor,
}

impl AboutWindow {
    pub fn show(&mut self, ctx: &Context, icon_tex: &egui::TextureHandle, updater: &AppUpdater) {
        if !self.open {
            return;
        }

        // Poll process CPU & RAM at 1 Hz only while the About window is open
        let res = self
            .resources
            .sample(std::time::Duration::from_secs(1))
            .clone();
        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        let mut open = self.open;
        show_detached_window_sized(
            ctx,
            "grimlite_about",
            "About Grimlite Ri",
            [400.0, 465.0],
            Some([320.0, 260.0]),
            &mut open,
            |ui| {
                ScrollArea::vertical()
                    .id_salt("grimlite_about_scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.add_space(4.0);
                            ui.image((icon_tex.id(), egui::vec2(52.0, 52.0)));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Grimlite Ri")
                                    .size(20.0)
                                    .strong()
                                    .color(theme::Palette::ACCENT_BRAND),
                            );
                            ui.label(
                                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                    .small()
                                    .weak(),
                            );
                        });

                        ui.add_space(6.0);
                        ui.label(
                            "Multiplatform revamp of Grimlite-Li for AdventureQuest Worlds, \
                             built on Ruffle (AQW) and egui while preserving Grimlite-Li bot behavior.",
                        );
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);

                        egui::Grid::new("grimlite_about_grid")
                            .num_columns(2)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Bot Engine").weak());
                                ui.label("Grimlite-Li behavior & .gbot format");
                                ui.end_row();

                                ui.label(RichText::new("Website").weak());
                                ui.hyperlink_to("froztt13.github.io/Grimlite-Ri", DOCS_URL);
                                ui.end_row();

                                ui.label(RichText::new("GitHub").weak());
                                ui.hyperlink_to("github.com/Froztt13/Grimlite-Ri", GITHUB_URL);
                                ui.end_row();
                            });

                        ui.add_space(8.0);
                        updater::show_about_update_section(ui, updater);
                        ui.add_space(8.0);

                        theme::card(ui, "Resource Monitor", |ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            let cpu_frac = (res.cpu_percent / 100.0).clamp(0.0, 1.0);
                            theme::stat_bar(
                                ui,
                                "CPU",
                                &format!("{:.1}%", res.cpu_percent),
                                cpu_frac,
                                Color32::from_rgb(52, 152, 219),
                            );
                            let ram_scale = res.peak_ram_mb.max(512.0);
                            let ram_frac = (res.ram_mb / ram_scale).clamp(0.0, 1.0);
                            theme::stat_bar(
                                ui,
                                "RAM",
                                &format!("{:.1} MB (Peak {:.1} MB)", res.ram_mb, res.peak_ram_mb),
                                ram_frac,
                                Color32::from_rgb(46, 170, 115),
                            );
                            ui.horizontal(|ui| {
                                let h = res.uptime_secs / 3600;
                                let m = (res.uptime_secs % 3600) / 60;
                                let s = res.uptime_secs % 60;
                                ui.label(
                                    RichText::new(format!("Uptime  {h:02}:{m:02}:{s:02}"))
                                        .small()
                                        .weak(),
                                );
                            });
                        });
                    });
            },
        );
        self.open = open;
    }
}
