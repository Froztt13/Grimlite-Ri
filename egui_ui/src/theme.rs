//! Grimlite Ri Design System — flat dark theme with crimson red accents & styled UI components (SSOT).
//!
//! Aligned with the Grimlite Ri canvas context menu palette (`#12151B` base, `#E63946` crimson accent):
//! - Sunken input fields (`text_input`, `num_input`) — darkest inset fill + subtle hairline border
//! - Dropdown selectors (`dropdown`) — flat mid-dark surface
//! - Action buttons (`primary_button`, `danger_button`, `toggle_button`) — borderless flat fills
//! - Section cards (`card`) — flat elevated slate panel with subtle hairline border & crimson title accent

use egui::emath::Numeric;
use egui::{
    Color32, ComboBox, Context, CornerRadius, DragValue, Margin, Response, RichText, Stroke,
    TextEdit, Ui, Visuals, WidgetText,
};
use std::hash::Hash;
use std::ops::RangeInclusive;

/// Centralized color tokens for Grimlite Ri (Desktop + Headless + Android).
pub struct Palette;

impl Palette {
    pub const BG_BASE: Color32 = Color32::from_rgb(16, 19, 25);
    pub const BG_SURFACE: Color32 = Color32::from_rgb(23, 27, 36);
    pub const BG_ROW_ALT: Color32 = Color32::from_rgb(31, 36, 48);
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(28, 33, 44);
    pub const BG_PILL: Color32 = Color32::from_rgb(18, 22, 30);
    pub const BG_INPUT: Color32 = Color32::from_rgb(12, 14, 19);
    pub const BG_DROPDOWN: Color32 = Color32::from_rgb(31, 36, 48);
    pub const BG_DROPDOWN_HOVER: Color32 = Color32::from_rgb(41, 48, 64);
    pub const BG_BUTTON: Color32 = Color32::from_rgb(33, 39, 52);
    pub const BG_BUTTON_HOVER: Color32 = Color32::from_rgb(44, 51, 68);
    pub const BG_BUTTON_ACTIVE: Color32 = Color32::from_rgb(26, 31, 42);

    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 45, 59);
    pub const BORDER_CONTROL: Color32 = Color32::from_rgb(54, 63, 82);
    pub const BORDER_HOVER: Color32 = Color32::from_rgb(82, 94, 118);
    pub const BORDER_FOCUS: Color32 = Color32::from_rgb(230, 57, 70);

    pub const ACCENT_BRAND: Color32 = Color32::from_rgb(230, 57, 70);
    pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(168, 38, 50);
    pub const ACCENT_PRIMARY_HOVER: Color32 = Color32::from_rgb(198, 48, 62);
    pub const ACCENT_PRIMARY_ACTIVE: Color32 = Color32::from_rgb(138, 30, 40);
    pub const ACCENT_PRIMARY_BORDER: Color32 = Color32::from_rgb(224, 72, 86);
    pub const ACCENT_SELECT: Color32 = Color32::from_rgb(104, 28, 38);
    pub const ACCENT_GLOW: Color32 = Color32::from_rgba_premultiplied(38, 9, 12, 42);

    pub const SUCCESS: Color32 = Color32::from_rgb(74, 222, 128);
    pub const SUCCESS_DIM: Color32 = Color32::from_rgb(52, 184, 108);
    pub const SUCCESS_BG: Color32 = Color32::from_rgb(20, 62, 42);
    pub const SUCCESS_BG_HOVER: Color32 = Color32::from_rgb(26, 86, 56);
    pub const SUCCESS_BG_ACTIVE: Color32 = Color32::from_rgb(16, 52, 34);
    pub const WARNING: Color32 = Color32::from_rgb(251, 191, 36);
    pub const WARNING_BG: Color32 = Color32::from_rgb(120, 76, 14);
    pub const WARNING_BG_HOVER: Color32 = Color32::from_rgb(154, 98, 18);
    pub const DANGER: Color32 = Color32::from_rgb(248, 113, 113);
    pub const DANGER_BG: Color32 = Color32::from_rgb(68, 24, 32);
    pub const DANGER_BG_HOVER: Color32 = Color32::from_rgb(96, 34, 44);
    pub const DANGER_BG_ACTIVE: Color32 = Color32::from_rgb(56, 20, 26);
    pub const DANGER_BORDER: Color32 = Color32::from_rgb(134, 44, 56);

    pub const HP_FILL: Color32 = Color32::from_rgb(206, 48, 60);
    pub const MP_FILL: Color32 = Color32::from_rgb(42, 116, 214);
    pub const TARGET_FILL: Color32 = Color32::from_rgb(214, 126, 36);

    pub const GLASS_HIGHLIGHT: Color32 = Color32::from_rgba_premultiplied(16, 16, 16, 16);

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 236, 244);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(142, 153, 173);
    pub const TEXT_TITLE: Color32 = Color32::from_rgb(192, 202, 220);
}

/// Applies the Grimlite Ri flat dark crimson theme globally to an `egui::Context`.
pub fn apply(ctx: &Context) {
    let mut visuals = Visuals::dark();

    visuals.panel_fill = Palette::BG_BASE;
    visuals.window_fill = Palette::BG_BASE;
    visuals.faint_bg_color = Palette::BG_SURFACE;
    visuals.extreme_bg_color = Palette::BG_INPUT;
    visuals.code_bg_color = Palette::BG_INPUT;
    visuals.hyperlink_color = Palette::ACCENT_BRAND;
    visuals.slider_trailing_fill = true;

    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0, Palette::BORDER_CONTROL);
    visuals.window_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(150),
    };
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(160),
    };
    visuals.menu_corner_radius = CornerRadius::same(7);

    visuals.selection.bg_fill = Palette::ACCENT_SELECT;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    // Non-interactive surfaces (labels, separators, frames)
    visuals.widgets.noninteractive.bg_fill = Palette::BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = Palette::BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Palette::TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    // Inactive buttons / controls (crisp hairline border)
    visuals.widgets.inactive.bg_fill = Palette::BG_BUTTON;
    visuals.widgets.inactive.weak_bg_fill = Palette::BG_BUTTON;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, Palette::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);
    visuals.widgets.inactive.expansion = 0.0;

    // Hovered buttons / controls (crisp highlight border, no expansion jump)
    visuals.widgets.hovered.bg_fill = Palette::BG_BUTTON_HOVER;
    visuals.widgets.hovered.weak_bg_fill = Palette::BG_BUTTON_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Palette::BORDER_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);
    visuals.widgets.hovered.expansion = 0.0;

    // Active / pressed (crimson accent edge)
    visuals.widgets.active.bg_fill = Palette::BG_BUTTON_ACTIVE;
    visuals.widgets.active.weak_bg_fill = Palette::BG_BUTTON_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, Palette::ACCENT_BRAND);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);
    visuals.widgets.active.expansion = 0.0;

    // Open dropdown / popup trigger (crimson accent edge)
    visuals.widgets.open.bg_fill = Palette::BG_DROPDOWN;
    visuals.widgets.open.weak_bg_fill = Palette::BG_DROPDOWN;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, Palette::ACCENT_BRAND);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.corner_radius = CornerRadius::same(5);
    visuals.widgets.open.expansion = 0.0;

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);

    // Slim, auto-hiding floating scrollbars (hidden when idle, visible on hover or scrolling).
    let scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 5.0,
        floating_width: 3.0,
        floating_allocated_width: 0.0,
        bar_inner_margin: 3.0,
        bar_outer_margin: 2.0,
        handle_min_length: 20.0,
        foreground_color: true,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.16,
        interact_background_opacity: 0.38,
        dormant_handle_opacity: 0.0,
        active_handle_opacity: 0.55,
        interact_handle_opacity: 0.78,
        ..egui::style::ScrollStyle::floating()
    };
    ctx.all_styles_mut(|style| {
        style.spacing.scroll = scroll;
    });
}

/// Flat dark window frame with zero inner margin so [`window_header`] sits flush edge-to-edge.
pub fn window_frame(ctx: &Context) -> egui::Frame {
    egui::Frame::window(&ctx.global_style()).inner_margin(Margin::ZERO)
}

/// Tracks active closable windows in focus order and consumes `Escape` only for the topmost
/// focused window (when no popup/dropdown is open above it).
pub fn consume_esc_if_focused(ui: &Ui) -> bool {
    let ctx = ui.ctx();
    let layer_id = ui.layer_id();
    let stack_id = egui::Id::new("grimlite_window_focus_stack");

    let press_pos = ctx.input(|i| {
        i.pointer
            .any_pressed()
            .then(|| i.pointer.interact_pos())
            .flatten()
    });
    let clicked_this_layer = press_pos.and_then(|pos| ctx.layer_id_at(pos)) == Some(layer_id);
    let visible_layers = ctx.memory(|m| m.areas().visible_layer_ids());

    let is_top = ctx.data_mut(|d| {
        let stack = d.get_temp_mut_or_default::<Vec<egui::LayerId>>(stack_id);
        stack.retain(|l| *l == layer_id || visible_layers.contains(l));
        if let Some(pos) = stack.iter().position(|l| *l == layer_id) {
            if clicked_this_layer {
                stack.remove(pos);
                stack.push(layer_id);
            }
        } else {
            stack.push(layer_id);
        }
        // Keep Foreground modals ordered above Middle windows while preserving recency within each Order.
        stack.sort_by_key(|l| l.order);
        stack.last() == Some(&layer_id)
    });

    if is_top
        && !egui::Popup::is_any_open(ctx)
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        ctx.data_mut(|d| {
            let stack = d.get_temp_mut_or_default::<Vec<egui::LayerId>>(stack_id);
            stack.retain(|l| *l != layer_id);
        });
        return true;
    }
    false
}

/// Custom flat dark window header bar matching Grimlite Ri's card/toolbar aesthetic:
/// crimson (or custom) left accent bar, bold title, optional collapse chevron, and close button.
pub fn window_header(
    ui: &mut Ui,
    title: &str,
    accent: Option<Color32>,
    collapsed: Option<&mut bool>,
    open: Option<&mut bool>,
) {
    window_header_with_extra(ui, title, accent, collapsed, open, |_| {});
}

/// Same as [`window_header`], with an extra right-aligned header slot (rendered left of collapse/close).
pub fn window_header_with_extra(
    ui: &mut Ui,
    title: &str,
    accent: Option<Color32>,
    collapsed: Option<&mut bool>,
    open: Option<&mut bool>,
    extra: impl FnOnce(&mut Ui),
) {
    let accent = accent.unwrap_or(Palette::ACCENT_BRAND);
    let is_collapsed = collapsed.as_deref().copied().unwrap_or(false);
    let resp = egui::Frame::new()
        .fill(Palette::BG_ELEVATED)
        .corner_radius(CornerRadius {
            nw: 7,
            ne: 7,
            sw: if is_collapsed { 7 } else { 0 },
            se: if is_collapsed { 7 } else { 0 },
        })
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (bar_rect, _) =
                    ui.allocate_exact_size(egui::vec2(3.0, 12.0), egui::Sense::hover());
                let glow = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 44);
                ui.painter()
                    .rect_filled(bar_rect.expand(1.5), CornerRadius::same(2), glow);
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(1), accent);

                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .size(12.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .selectable(false)
                    .truncate(),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some(is_open) = open {
                        let (btn_rect, btn_resp) =
                            ui.allocate_exact_size(egui::vec2(20.0, 18.0), egui::Sense::click());
                        let hovered = btn_resp.hovered();
                        if hovered {
                            ui.painter().rect_filled(
                                btn_rect,
                                CornerRadius::same(4),
                                Palette::ACCENT_PRIMARY_HOVER,
                            );
                        }
                        let c = btn_rect.center();
                        let d = 4.0;
                        let icon_col = if hovered {
                            Color32::WHITE
                        } else {
                            Palette::TEXT_MUTED
                        };
                        let stroke = Stroke::new(1.4, icon_col);
                        ui.painter()
                            .line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
                        ui.painter()
                            .line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], stroke);
                        let btn_resp = btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if btn_resp.clicked() || consume_esc_if_focused(ui) {
                            *is_open = false;
                        }
                    }

                    if let Some(col_flag) = collapsed {
                        let (btn_rect, btn_resp) =
                            ui.allocate_exact_size(egui::vec2(20.0, 18.0), egui::Sense::click());
                        let hovered = btn_resp.hovered();
                        if hovered {
                            ui.painter().rect_filled(
                                btn_rect,
                                CornerRadius::same(4),
                                Palette::BG_BUTTON_HOVER,
                            );
                        }
                        let c = btn_rect.center();
                        let icon_col = if hovered {
                            Color32::WHITE
                        } else {
                            Palette::TEXT_MUTED
                        };
                        let stroke = Stroke::new(1.4, icon_col);
                        if *col_flag {
                            ui.painter().line_segment(
                                [c + egui::vec2(-2.0, -4.0), c + egui::vec2(2.5, 0.0)],
                                stroke,
                            );
                            ui.painter().line_segment(
                                [c + egui::vec2(2.5, 0.0), c + egui::vec2(-2.0, 4.0)],
                                stroke,
                            );
                        } else {
                            ui.painter().line_segment(
                                [c + egui::vec2(-4.0, -2.0), c + egui::vec2(0.0, 2.5)],
                                stroke,
                            );
                            ui.painter().line_segment(
                                [c + egui::vec2(0.0, 2.5), c + egui::vec2(4.0, -2.0)],
                                stroke,
                            );
                        }
                        let btn_resp = btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if btn_resp.clicked() {
                            *col_flag = !*col_flag;
                        }
                    }

                    extra(ui);
                });
            });
        })
        .response;

    // Subtle top edge highlight for elevated tactical header depth
    let top_y = resp.rect.top() + 0.5;
    ui.painter().line_segment(
        [
            egui::pos2(resp.rect.left() + 6.0, top_y),
            egui::pos2(resp.rect.right() - 6.0, top_y),
        ],
        Stroke::new(1.0, Palette::GLASS_HIGHLIGHT),
    );

    if !is_collapsed {
        let y = resp.rect.bottom();
        ui.painter().line_segment(
            [
                egui::pos2(resp.rect.left(), y),
                egui::pos2(resp.rect.right(), y),
            ],
            Stroke::new(1.0, Palette::BORDER_SUBTLE),
        );
    }
}

/// Flat elevated card container with a subtle hairline border and crimson title accent bar.
pub fn card(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::new()
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(9, 7));
    // Subtract full frame margin (inner_margin + 2 * stroke.width) so the outer rect
    // never exceeds available_width() and triggers an infinite resize loop inside Panels.
    let target_inner_w = (ui.available_width() - frame.total_margin().sum().x)
        .floor()
        .max(40.0);
    let frame_resp = frame.show(ui, |ui| {
        ui.set_width(target_inner_w);
        ui.set_max_width(target_inner_w);
        if !title.is_empty() {
            let title_row = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (bar_rect, _) =
                        ui.allocate_exact_size(egui::vec2(2.5, 11.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        bar_rect.expand(1.2),
                        CornerRadius::same(2),
                        Palette::ACCENT_GLOW,
                    );
                    ui.painter().rect_filled(
                        bar_rect,
                        CornerRadius::same(1),
                        Palette::ACCENT_BRAND,
                    );
                    ui.label(
                        RichText::new(title)
                            .size(11.0)
                            .strong()
                            .color(Palette::TEXT_TITLE),
                    );
                })
                .response;
            let div_y = title_row.rect.bottom() + 2.5;
            ui.painter().line_segment(
                [
                    egui::pos2(title_row.rect.left(), div_y),
                    egui::pos2(title_row.rect.left() + target_inner_w, div_y),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
            );
            ui.add_space(5.0);
        }
        add_contents(ui);
    });
    let r = frame_resp.response.rect;
    ui.painter().line_segment(
        [
            egui::pos2(r.left() + 6.0, r.top() + 1.0),
            egui::pos2(r.right() - 6.0, r.top() + 1.0),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
    );
}

/// Canonical height matching a standard `egui::Button` in the current `Ui` style.
pub fn control_height(ui: &Ui) -> f32 {
    let text_h = ui.text_style_height(&egui::TextStyle::Button);
    let pad_y = ui.spacing().button_padding.y;
    (text_h + 2.0 * pad_y).max(ui.spacing().interact_size.y)
}

/// Sunken single-line text field with dark inset background and crimson focus outline.
pub fn text_input(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
        w.hovered.bg_stroke = Stroke::new(1.0, Palette::BORDER_HOVER);

        let h = control_height(ui);
        let mut edit = TextEdit::singleline(value)
            .background_color(Palette::BG_INPUT)
            .desired_width(width)
            .min_size(egui::vec2(0.0, h))
            .margin(Margin::symmetric(6, 1))
            .vertical_align(egui::Align::Center);
        if !hint.is_empty() {
            edit = edit.hint_text(RichText::new(hint).color(Palette::TEXT_MUTED));
        }
        ui.add(edit)
    })
    .inner
}

/// Sunken multi-line text field with dark inset background and crimson focus outline.
pub fn multiline_input(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    width: f32,
    rows: usize,
) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
        w.hovered.bg_stroke = Stroke::new(1.0, Palette::BORDER_HOVER);

        let mut edit = TextEdit::multiline(value)
            .background_color(Palette::BG_INPUT)
            .desired_width(width)
            .desired_rows(rows);
        if !hint.is_empty() {
            edit = edit.hint_text(RichText::new(hint).color(Palette::TEXT_MUTED));
        }
        ui.add(edit)
    })
    .inner
}

/// Sunken multi-line text field with explicit `[width, height]` dimensions.
pub fn multiline_input_sized(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    size: [f32; 2],
) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
        w.hovered.bg_stroke = Stroke::new(1.0, Palette::BORDER_HOVER);

        let mut edit = TextEdit::multiline(value).background_color(Palette::BG_INPUT);
        if !hint.is_empty() {
            edit = edit.hint_text(RichText::new(hint).color(Palette::TEXT_MUTED));
        }
        ui.add_sized(size, edit)
    })
    .inner
}

/// Sunken numeric input (`DragValue` styled as a flat inset input field).
pub fn num_input<N: Numeric>(
    ui: &mut Ui,
    value: &mut N,
    range: RangeInclusive<N>,
    width: f32,
) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.weak_bg_fill = Palette::BG_INPUT;
        w.inactive.bg_fill = Palette::BG_INPUT;
        w.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
        w.hovered.weak_bg_fill = Palette::BG_INPUT;
        w.hovered.bg_fill = Palette::BG_INPUT;
        w.hovered.bg_stroke = Stroke::new(1.0, Palette::BORDER_HOVER);
        w.active.weak_bg_fill = Palette::BG_INPUT;
        w.active.bg_fill = Palette::BG_INPUT;
        w.active.bg_stroke = Stroke::new(1.0, Palette::ACCENT_BRAND);

        let h = control_height(ui);
        ui.add_sized([width, h], DragValue::new(value).range(range))
    })
    .inner
}

/// Flat elevated dropdown (`ComboBox`) with clear contrast against card surfaces and inputs.
pub fn dropdown<R>(
    ui: &mut Ui,
    id_salt: impl Hash + std::fmt::Debug,
    selected_text: impl Into<WidgetText>,
    width: f32,
    menu_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    dropdown_with_height(ui, id_salt, selected_text, width, None, menu_contents)
}

/// Flat elevated dropdown (`ComboBox`) with an optional custom popup height.
pub fn dropdown_with_height<R>(
    ui: &mut Ui,
    id_salt: impl Hash + std::fmt::Debug,
    selected_text: impl Into<WidgetText>,
    width: f32,
    popup_height: Option<f32>,
    menu_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.weak_bg_fill = Palette::BG_DROPDOWN;
        w.inactive.bg_fill = Palette::BG_DROPDOWN;
        w.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER_CONTROL);
        w.hovered.weak_bg_fill = Palette::BG_DROPDOWN_HOVER;
        w.hovered.bg_fill = Palette::BG_DROPDOWN_HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0, Palette::BORDER_HOVER);
        w.open.weak_bg_fill = Palette::BG_DROPDOWN;
        w.open.bg_fill = Palette::BG_DROPDOWN;
        w.open.bg_stroke = Stroke::new(1.0, Palette::ACCENT_BRAND);

        // `ComboBox::width` in egui 0.36 sets the outer button width directly; subtract 1px margin
        // so it aligns cleanly with TextEdit/Button rows without overflowing container width.
        let desired_w = width.max(24.0);
        let row_h = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(
            egui::vec2(desired_w, row_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(desired_w);
                ui.set_max_width(desired_w);
                let inner_w = (desired_w - 1.0).max(24.0);
                let mut cb = ComboBox::from_id_salt(id_salt)
                    .selected_text(selected_text)
                    .width(inner_w)
                    .truncate();
                if let Some(h) = popup_height {
                    cb = cb.height(h);
                }
                cb.show_ui(ui, menu_contents)
            },
        )
        .inner
    })
    .inner
}

/// Icon-only Pause / Resume button (amber highlight while paused, muted when disabled).
pub fn pause_button(ui: &mut Ui, paused: bool, enabled: bool, size: [f32; 2]) -> Response {
    let desired = egui::vec2(size[0], size[1]);
    let (rect, resp) = ui.allocate_exact_size(
        desired,
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };

    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let bg = if !enabled {
            Palette::BG_SURFACE
        } else if paused {
            if hovered {
                Palette::WARNING_BG_HOVER
            } else {
                Palette::WARNING_BG
            }
        } else if hovered {
            Palette::BG_BUTTON_HOVER
        } else {
            Palette::BG_BUTTON
        };
        let border = if !enabled {
            Stroke::new(1.0, Palette::BORDER_SUBTLE)
        } else if paused {
            Stroke::new(1.0, Palette::WARNING)
        } else {
            Stroke::new(
                1.0,
                if hovered {
                    Palette::BORDER_HOVER
                } else {
                    Palette::BORDER_CONTROL
                },
            )
        };
        let icon_col = if !enabled {
            Palette::TEXT_MUTED.gamma_multiply(0.5)
        } else if paused || hovered {
            Color32::WHITE
        } else {
            Palette::TEXT_PRIMARY
        };

        let p = ui.painter();
        p.rect(
            rect,
            CornerRadius::same(5),
            bg,
            border,
            egui::StrokeKind::Inside,
        );

        let c = rect.center();
        if paused {
            // Resume (Play triangle)
            let pts = vec![
                egui::pos2(c.x - 3.0, c.y - 4.5),
                egui::pos2(c.x + 4.5, c.y),
                egui::pos2(c.x - 3.0, c.y + 4.5),
            ];
            p.add(egui::Shape::convex_polygon(pts, icon_col, Stroke::NONE));
        } else {
            // Pause (two vertical bars)
            let bar_w = 2.4;
            let bar_h = 9.0;
            let bar_gap = 2.6;
            let left_bar = egui::Rect::from_center_size(
                egui::pos2(c.x - (bar_w + bar_gap) * 0.5, c.y),
                egui::vec2(bar_w, bar_h),
            );
            let right_bar = egui::Rect::from_center_size(
                egui::pos2(c.x + (bar_w + bar_gap) * 0.5, c.y),
                egui::vec2(bar_w, bar_h),
            );
            p.rect_filled(left_bar, CornerRadius::same(1), icon_col);
            p.rect_filled(right_bar, CornerRadius::same(1), icon_col);
        }
    }
    resp.on_hover_text(if paused { "Resume bot" } else { "Pause bot" })
}

fn apply_primary_button_visuals(ui: &mut Ui) {
    let w = &mut ui.style_mut().visuals.widgets;
    w.inactive.weak_bg_fill = Palette::ACCENT_PRIMARY;
    w.inactive.bg_fill = Palette::ACCENT_PRIMARY;
    w.inactive.bg_stroke = Stroke::new(1.0, Palette::ACCENT_PRIMARY_BORDER);
    w.hovered.weak_bg_fill = Palette::ACCENT_PRIMARY_HOVER;
    w.hovered.bg_fill = Palette::ACCENT_PRIMARY_HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0, Palette::ACCENT_BRAND);
    w.active.weak_bg_fill = Palette::ACCENT_PRIMARY_ACTIVE;
    w.active.bg_fill = Palette::ACCENT_PRIMARY_ACTIVE;
    w.active.bg_stroke = Stroke::new(1.0, Palette::ACCENT_BRAND);
}

/// Flat crimson primary action button (explicit size).
pub fn primary_button(ui: &mut Ui, label: &str, size: [f32; 2]) -> Response {
    primary_button_enabled(ui, true, label, size)
}

/// Flat crimson primary action button (explicit size + enabled flag).
pub fn primary_button_enabled(ui: &mut Ui, enabled: bool, label: &str, size: [f32; 2]) -> Response {
    ui.scope(|ui| {
        if enabled {
            apply_primary_button_visuals(ui);
        }
        let text = if enabled {
            RichText::new(label).strong().color(Color32::WHITE)
        } else {
            RichText::new(label)
        };
        ui.add_enabled(enabled, egui::Button::new(text).min_size(size.into()))
    })
    .inner
}

/// Flat crimson primary action button (auto-sized).
pub fn primary_btn(ui: &mut Ui, label: &str) -> Response {
    ui.scope(|ui| {
        apply_primary_button_visuals(ui);
        ui.button(RichText::new(label).strong().color(Color32::WHITE))
    })
    .inner
}

/// Flat muted-crimson destructive button (e.g., `Remove`, `Stop Account`).
pub fn danger_button(ui: &mut Ui, label: &str, enabled: bool, size: [f32; 2]) -> Response {
    ui.scope(|ui| {
        if enabled {
            let w = &mut ui.style_mut().visuals.widgets;
            w.inactive.weak_bg_fill = Palette::DANGER_BG;
            w.inactive.bg_fill = Palette::DANGER_BG;
            w.inactive.bg_stroke = Stroke::new(1.0, Palette::DANGER_BORDER);
            w.hovered.weak_bg_fill = Palette::DANGER_BG_HOVER;
            w.hovered.bg_fill = Palette::DANGER_BG_HOVER;
            w.hovered.bg_stroke = Stroke::new(1.0, Palette::DANGER);
            w.active.weak_bg_fill = Palette::DANGER_BG_ACTIVE;
            w.active.bg_fill = Palette::DANGER_BG_ACTIVE;
            w.active.bg_stroke = Stroke::new(1.0, Palette::DANGER);
        }
        let text = if enabled {
            RichText::new(label).color(Palette::DANGER)
        } else {
            RichText::new(label)
        };
        ui.add_enabled(enabled, egui::Button::new(text).min_size(size.into()))
    })
    .inner
}

/// Reusable N-option flat segmented pill switch (e.g., `[ All | Odd | Even ]`).
/// `selected` is the 0-based index of the active segment.
pub fn segmented_options(
    ui: &mut Ui,
    selected: &mut usize,
    options: &[&str],
    total_width: f32,
) -> Response {
    let height = control_height(ui);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(total_width, height), egui::Sense::click());
    let count = options.len().max(1);
    if *selected >= count {
        *selected = 0;
    }

    if response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let rel_x = (pos.x - rect.min.x).clamp(0.0, rect.width() - 0.001);
        let idx = ((rel_x / rect.width().max(1.0)) * count as f32).floor() as usize;
        *selected = idx.min(count - 1);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(10),
            Palette::BG_INPUT,
            Stroke::new(1.0, Palette::BORDER_SUBTLE),
            egui::StrokeKind::Inside,
        );

        let seg_w = rect.width() / count as f32;
        let seg_rect = |i: usize| -> egui::Rect {
            let min_x = rect.min.x + seg_w * i as f32;
            let max_x = if i + 1 == count {
                rect.max.x
            } else {
                rect.min.x + seg_w * (i + 1) as f32
            };
            egui::Rect::from_min_max(egui::pos2(min_x, rect.min.y), egui::pos2(max_x, rect.max.y))
        };

        // Subtle hover highlight on inactive segment
        let hovered_idx = response
            .hovered()
            .then(|| ui.ctx().pointer_hover_pos())
            .flatten()
            .map(|pos| {
                let rel_x = (pos.x - rect.min.x).clamp(0.0, rect.width() - 0.001);
                ((rel_x / rect.width().max(1.0)) * count as f32).floor() as usize
            })
            .map(|i| i.min(count - 1));
        if let Some(hi) = hovered_idx
            && hi != *selected
        {
            painter.rect_filled(
                seg_rect(hi).shrink(2.0),
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            );
        }

        // Smooth sliding crimson pill
        let anim_idx =
            ui.ctx()
                .animate_value_with_time(response.id.with("seg_slide"), *selected as f32, 0.12);
        let pill_x = rect.min.x + seg_w * anim_idx;
        let active_rect = egui::Rect::from_min_size(
            egui::pos2(pill_x, rect.min.y),
            egui::vec2(seg_w, rect.height()),
        )
        .shrink(2.0);
        painter.rect_filled(active_rect, CornerRadius::same(8), Palette::ACCENT_BRAND);
        let sheen = egui::Rect::from_min_size(
            active_rect.min,
            egui::vec2(active_rect.width(), active_rect.height() * 0.45),
        );
        painter.rect_filled(sheen, CornerRadius::same(8), Palette::GLASS_HIGHLIGHT);

        let font = egui::FontId::proportional(11.5);
        for (i, label) in options.iter().enumerate() {
            let color = if i == *selected {
                Color32::WHITE
            } else if hovered_idx == Some(i) {
                Palette::TEXT_PRIMARY
            } else {
                Palette::TEXT_MUTED
            };
            painter.text(
                seg_rect(i).center(),
                egui::Align2::CENTER_CENTER,
                *label,
                font.clone(),
                color,
            );
        }
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Reusable 2-option flat segmented pill switch (e.g., `[ HP | MP ]`, `[ <= Lower | >= Greater ]`).
/// `value == false` selects the left segment; `value == true` selects the right segment.
pub fn segmented_switch(
    ui: &mut Ui,
    value: &mut bool,
    left_label: &str,
    right_label: &str,
    total_width: f32,
) -> Response {
    let mut idx = usize::from(*value);
    let resp = segmented_options(ui, &mut idx, &[left_label, right_label], total_width);
    *value = idx != 0;
    resp
}

/// Standard font size (in logical points) for all reusable list item rows.
pub const LIST_ITEM_FONT_SIZE: f32 = 11.5;

/// Flat dark list container (`BG_SURFACE` + hairline `BORDER_SUBTLE`) with optional fixed height.
pub fn list_box(ui: &mut Ui, height: Option<f32>, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(h) = height {
                ui.set_min_height(h);
                ui.set_max_height(h);
            }
            add_contents(ui);
        });
}

/// Paints a sleek 2.5px vertical flat accent indicator bar along the left edge of a list row.
pub fn paint_row_accent_bar(ui: &Ui, row_rect: egui::Rect, color: Color32) {
    let bar = egui::Rect::from_min_max(
        egui::pos2(row_rect.left() + 1.0, row_rect.top() + 3.0),
        egui::pos2(row_rect.left() + 3.5, row_rect.bottom() - 3.0),
    );
    ui.painter().rect_filled(bar, CornerRadius::same(1), color);
}

/// Paints a 6-dot vertical drag grip handle inside `rect`.
pub fn paint_drag_grip(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    for dy in [-4.0, 0.0, 4.0] {
        for dx in [-2.0, 2.0] {
            painter.circle_filled(egui::pos2(cx + dx, cy + dy), 1.1, color);
        }
    }
}

/// Computes the target item index when dragging `from` to drop slot `insert_before` in a list of `len`.
pub fn resolve_drop_index(from: usize, insert_before: usize, len: usize) -> Option<usize> {
    if len < 2 || from >= len || insert_before > len {
        return None;
    }
    let to = if insert_before > from {
        insert_before - 1
    } else {
        insert_before
    };
    (to != from && to < len).then_some(to)
}

/// Result returned by [`reorderable_list_box`] when a drag-and-drop reorder completes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReorderEvent {
    pub from: usize,
    pub to: usize,
}

/// Reusable scrollable framed list (`list_box` + `list_row`) with drag-grip reordering,
/// accent drop-slot indicator line, and floating drag ghost preview.
///
/// Modeled on `AccountsWindow` so every reorderable list shares one canonical implementation.
#[allow(clippy::too_many_arguments)]
pub fn reorderable_list_box(
    ui: &mut Ui,
    id_salt: impl Hash + std::fmt::Debug,
    height: Option<f32>,
    total_len: usize,
    indices: &[usize],
    can_reorder: bool,
    disabled_hint: Option<&str>,
    empty_text: &str,
    mut is_selected: impl FnMut(usize) -> bool,
    mut ghost_label: impl FnMut(usize) -> Option<String>,
    mut render_row: impl FnMut(&mut Ui, usize),
) -> Option<ReorderEvent> {
    let base_id = ui.make_persistent_id(id_salt);
    let drag_id = base_id.with("drag_idx");
    let scroll_id = base_id.with("scroll");
    let ghost_id = base_id.with("ghost");

    // Store raw `usize` consistently (never `Option<usize>`) so `get_temp::<usize>` matches `insert_temp::<usize>`.
    let mut dragging_idx: Option<usize> = if can_reorder {
        ui.ctx().data(|d| d.get_temp::<usize>(drag_id))
    } else {
        None
    };
    if dragging_idx.is_some_and(|i| i >= total_len) {
        dragging_idx = None;
    }

    let pointer_pos = ui.ctx().pointer_interact_pos();
    let mut drop_slot: Option<(usize, f32, f32, f32)> = None;
    let mut first_row_rect: Option<egui::Rect> = None;
    let mut last_row_rect: Option<egui::Rect> = None;

    list_box(ui, height, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(scroll_id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if indices.is_empty() {
                    if !empty_text.is_empty() {
                        ui.label(RichText::new(empty_text).small().weak());
                    }
                    return;
                }

                for (visible_idx, &idx) in indices.iter().enumerate() {
                    let is_dragged = dragging_idx == Some(idx);
                    let row_resp = list_row(ui, visible_idx, is_selected(idx), 0, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let grip_sense = if can_reorder {
                                egui::Sense::drag()
                            } else {
                                egui::Sense::hover()
                            };
                            let (grip_rect, grip_resp) =
                                ui.allocate_exact_size(egui::vec2(14.0, 20.0), grip_sense);
                            let grip_color = if !can_reorder {
                                Color32::from_rgba_unmultiplied(150, 155, 165, 65)
                            } else if is_dragged || grip_resp.hovered() {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_MUTED
                            };
                            paint_drag_grip(ui.painter(), grip_rect, grip_color);

                            if can_reorder {
                                if grip_resp.drag_started() {
                                    dragging_idx = Some(idx);
                                }
                                if grip_resp.hovered() && dragging_idx.is_none() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                                }
                                grip_resp.on_hover_text("Drag to reorder");
                            } else if let Some(hint) = disabled_hint {
                                grip_resp.on_hover_text(hint);
                            }

                            render_row(ui, idx);
                        });
                    });

                    if first_row_rect.is_none() {
                        first_row_rect = Some(row_resp.rect);
                    }
                    last_row_rect = Some(row_resp.rect);

                    if is_dragged {
                        ui.painter().rect_stroke(
                            row_resp.rect,
                            CornerRadius::same(4),
                            Stroke::new(1.0, Palette::ACCENT_BRAND),
                            egui::StrokeKind::Inside,
                        );
                    }

                    if dragging_idx.is_some()
                        && let Some(pos) = pointer_pos
                        && pos.y >= row_resp.rect.top()
                        && pos.y <= row_resp.rect.bottom()
                    {
                        let (slot, line_y) = if pos.y < row_resp.rect.center().y {
                            (idx, row_resp.rect.top())
                        } else {
                            (idx + 1, row_resp.rect.bottom())
                        };
                        drop_slot = Some((
                            slot,
                            row_resp.rect.left() + 2.0,
                            row_resp.rect.right() - 2.0,
                            line_y,
                        ));
                    }
                }

                if dragging_idx.is_some()
                    && drop_slot.is_none()
                    && let Some(pos) = pointer_pos
                {
                    if let Some(first) = first_row_rect
                        && pos.y < first.top()
                    {
                        drop_slot = Some((0, first.left() + 2.0, first.right() - 2.0, first.top()));
                    } else if let Some(last) = last_row_rect
                        && pos.y > last.bottom()
                    {
                        drop_slot = Some((
                            total_len,
                            last.left() + 2.0,
                            last.right() - 2.0,
                            last.bottom(),
                        ));
                    }
                }

                if let Some((_, x0, x1, y)) = drop_slot {
                    ui.painter().line_segment(
                        [egui::pos2(x0, y), egui::pos2(x1, y)],
                        Stroke::new(2.0, Palette::ACCENT_BRAND),
                    );
                }
            });
    });

    let mut reordered = None;
    if let Some(from_idx) = dragging_idx {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if let (Some(pos), Some(label)) = (ui.ctx().pointer_interact_pos(), ghost_label(from_idx)) {
            egui::Area::new(ghost_id)
                .order(egui::Order::Tooltip)
                .interactable(false)
                .fixed_pos(pos + egui::vec2(12.0, -10.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(Palette::BG_SURFACE)
                        .stroke(Stroke::new(1.0, Palette::ACCENT_BRAND))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(RichText::new(label).small().strong().color(Color32::WHITE));
                        });
                });
        }
        if !ui.ctx().input(|i| i.pointer.primary_down()) {
            if let Some((insert_before, _, _, _)) = drop_slot
                && let Some(to_idx) = resolve_drop_index(from_idx, insert_before, total_len)
            {
                reordered = Some(ReorderEvent {
                    from: from_idx,
                    to: to_idx,
                });
            }
            dragging_idx = None;
        }
    }

    match dragging_idx {
        Some(idx) if can_reorder => ui.ctx().data_mut(|d| {
            d.insert_temp::<usize>(drag_id, idx);
        }),
        _ => ui.ctx().data_mut(|d| d.remove::<usize>(drag_id)),
    }

    reordered
}

/// Full-width list row with custom background fill, optional left accent bar, and left indent.
/// Does NOT overlay a click layer on top of child widgets so inner buttons/checkboxes work cleanly.
pub fn list_row_with_bg(
    ui: &mut Ui,
    bg: Color32,
    indent_px: i8,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin {
            left: 8_i8.saturating_add(indent_px),
            right: 8,
            top: 4,
            bottom: 4,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        })
        .response
}

/// Reusable full-width list row with subtle zebra striping, hover tint, and crimson selected accent bar.
pub fn list_row(
    ui: &mut Ui,
    row_idx: usize,
    selected: bool,
    indent_px: i8,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    let bg = if selected {
        Palette::ACCENT_SELECT
    } else if row_idx % 2 == 1 {
        Palette::BG_ROW_ALT
    } else {
        Color32::TRANSPARENT
    };
    let resp = list_row_with_bg(ui, bg, indent_px, add_contents);
    if selected {
        paint_row_accent_bar(ui, resp.rect, Palette::ACCENT_BRAND);
    } else if ui.rect_contains_pointer(resp.rect) {
        ui.painter().rect_filled(
            resp.rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(255, 255, 255, 16),
        );
    }
    resp
}

/// Reusable full-width selectable text row (`LIST_ITEM_FONT_SIZE` = 11.5pt, zebra + hover + crimson bar).
pub fn list_text_row(
    ui: &mut Ui,
    row_idx: usize,
    selected: bool,
    indent_px: i8,
    text: impl Into<String>,
    color: Option<Color32>,
) -> Response {
    let mut rt = RichText::new(text.into()).size(LIST_ITEM_FONT_SIZE);
    if selected {
        rt = rt.color(Color32::WHITE);
    } else if let Some(c) = color {
        rt = rt.color(c);
    }
    list_row(ui, row_idx, selected, indent_px, |ui| {
        ui.add(egui::Label::new(rt).selectable(false));
    })
    .interact(egui::Sense::click())
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Reusable flat high-contrast stat bar (HP, MP, Target, Quest progress) with crisp white text.
pub fn stat_bar(ui: &mut Ui, label: &str, value: &str, fraction: f32, fill: Color32) {
    let frac = fraction.clamp(0.0, 1.0);
    let desired = egui::vec2(ui.available_width().max(80.0), 19.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());

    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();
    let radius = CornerRadius::same(4);

    // Sunken dark tactical track with crisp hairline outline
    painter.rect(
        rect,
        radius,
        Palette::BG_INPUT,
        Stroke::new(1.0, Palette::BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );

    // Filled HUD bar with top specular sheen and bright leading-edge energy tick
    if frac > 0.0 {
        let inner = rect.shrink(1.0);
        let fill_w = (inner.width() * frac).max(5.0).min(inner.width());
        let fill_rect = egui::Rect::from_min_size(inner.min, egui::vec2(fill_w, inner.height()));
        let fill_r = CornerRadius::same(3);
        painter.rect_filled(fill_rect, fill_r, fill);

        let sheen_rect = egui::Rect::from_min_size(
            fill_rect.min,
            egui::vec2(fill_rect.width(), fill_rect.height() * 0.44),
        );
        painter.rect_filled(
            sheen_rect,
            CornerRadius {
                nw: 3,
                ne: 3,
                sw: 0,
                se: 0,
            },
            Color32::from_rgba_unmultiplied(255, 255, 255, 28),
        );

        if frac > 0.03 && frac < 0.99 {
            let edge_x = fill_rect.right() - 1.0;
            painter.line_segment(
                [
                    egui::pos2(edge_x, fill_rect.top() + 1.0),
                    egui::pos2(edge_x, fill_rect.bottom() - 1.0),
                ],
                Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
            );
        }
    }

    let font = egui::FontId::proportional(11.5);
    let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 180);
    let pad_x = 7.0;

    // Left-aligned label with subtle shadow
    let left_pos = egui::pos2(rect.left() + pad_x, rect.center().y);
    painter.text(
        left_pos + egui::vec2(0.0, 1.0),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        shadow,
    );
    painter.text(
        left_pos,
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        Color32::WHITE,
    );

    // Right-aligned value readout with subtle shadow
    if !value.is_empty() {
        let right_pos = egui::pos2(rect.right() - pad_x, rect.center().y);
        painter.text(
            right_pos + egui::vec2(0.0, 1.0),
            egui::Align2::RIGHT_CENTER,
            value,
            font.clone(),
            shadow,
        );
        painter.text(
            right_pos,
            egui::Align2::RIGHT_CENTER,
            value,
            font,
            Color32::WHITE,
        );
    }
}

/// Reusable Player & Target stats telemetry block (name, level, HP, MP, and active target).
pub fn player_telemetry(ui: &mut Ui, snap: &grimlite_bot::state::PlayerSnapshot) {
    ui.horizontal(|ui| {
        let name = if snap.username.is_empty() {
            "—"
        } else {
            snap.username.as_str()
        };
        ui.label(
            RichText::new(name)
                .strong()
                .size(13.0)
                .color(Color32::WHITE),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(251, 191, 36, 22))
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(251, 191, 36, 90),
                ))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(6, 1))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Lv. {}", snap.level))
                            .strong()
                            .size(11.0)
                            .color(Palette::WARNING),
                    );
                });
        });
    });

    ui.add_space(4.0);
    let hp_frac = if snap.max_hp > 0 {
        snap.hp as f32 / snap.max_hp as f32
    } else {
        0.0
    };
    stat_bar(
        ui,
        "HP",
        &format!("{} / {}", snap.hp, snap.max_hp),
        hp_frac,
        Palette::HP_FILL,
    );

    ui.add_space(3.0);
    let mp_frac = if snap.max_mp > 0 {
        snap.mp as f32 / snap.max_mp as f32
    } else {
        0.0
    };
    stat_bar(
        ui,
        "MP",
        &format!("{} / {}", snap.mp, snap.max_mp),
        mp_frac,
        Palette::MP_FILL,
    );

    if !snap.target_name.is_empty() {
        ui.add_space(4.0);
        let t_frac = if snap.target_max_hp > 0 {
            snap.target_hp as f32 / snap.target_max_hp as f32
        } else {
            0.0
        };
        stat_bar(
            ui,
            &snap.target_name,
            &format!("{} / {}", snap.target_hp, snap.target_max_hp),
            t_frac,
            Palette::TARGET_FILL,
        );
    }
}

/// Reusable modern flat ON/OFF toggle button with an animated status indicator dot.
pub fn toggle_button(
    ui: &mut Ui,
    active: bool,
    enabled: bool,
    label_off: &str,
    label_on: &str,
    size: Option<[f32; 2]>,
) -> Response {
    toggle_button_impl(ui, active, enabled, label_off, label_on, size, false)
}

/// Start / Stop toggle button with crisp vector Play (`▶`) and Stop (`■`) icons.
pub fn play_stop_button(
    ui: &mut Ui,
    active: bool,
    enabled: bool,
    label_off: &str,
    label_on: &str,
    size: Option<[f32; 2]>,
) -> Response {
    toggle_button_impl(ui, active, enabled, label_off, label_on, size, true)
}

fn toggle_button_impl(
    ui: &mut Ui,
    active: bool,
    enabled: bool,
    label_off: &str,
    label_on: &str,
    size: Option<[f32; 2]>,
    play_stop_icon: bool,
) -> Response {
    let label = if active { label_on } else { label_off };
    let font = egui::FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::WHITE);

    let dot_r = 3.2_f32;
    let dot_gap = 6.0_f32;
    let pad_x = 10.0_f32;
    let content_w = dot_r * 2.0 + dot_gap + galley.size().x;
    let desired = match size {
        Some([w, h]) => egui::vec2(w, h),
        None => egui::vec2(
            (content_w + pad_x * 2.0).ceil(),
            (galley.size().y + 6.0).max(22.0),
        ),
    };

    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let t = ui.ctx().animate_bool_responsive(response.id, active);
        let painter = ui.painter();

        let mix = |a: Color32, b: Color32, f: f32| {
            let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
            Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
        };

        let off_fill = if pressed {
            Palette::BG_BUTTON_ACTIVE
        } else if hovered {
            Palette::BG_BUTTON_HOVER
        } else {
            Palette::BG_BUTTON
        };
        let on_fill = if pressed {
            Palette::SUCCESS_BG_ACTIVE
        } else if hovered {
            Palette::SUCCESS_BG_HOVER
        } else {
            Palette::SUCCESS_BG
        };

        let mut fill = mix(off_fill, on_fill, t);
        let off_border = if hovered {
            Palette::BORDER_HOVER
        } else {
            Palette::BORDER_CONTROL
        };
        let on_border = if hovered {
            Palette::SUCCESS
        } else {
            Palette::SUCCESS_DIM
        };
        let mut border_color = mix(off_border, on_border, t);

        if !enabled {
            fill = fill.gamma_multiply(0.55);
            border_color = border_color.gamma_multiply(0.45);
        }

        painter.rect(
            rect,
            CornerRadius::same(5),
            fill,
            Stroke::new(1.0, border_color),
            egui::StrokeKind::Inside,
        );
        if enabled && !pressed {
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 4.0, rect.top() + 1.0),
                    egui::pos2(rect.right() - 4.0, rect.top() + 1.0),
                ],
                Stroke::new(1.0, Palette::GLASS_HIGHLIGHT),
            );
        }

        // Center [dot + gap + label] horizontally inside the button
        let total_w = content_w.min(rect.width() - 8.0);
        let start_x = rect.center().x - total_w * 0.5;
        let dot_center = egui::pos2(start_x + dot_r, rect.center().y);

        // Subtle emerald halo around the status icon when active
        if t > 0.05 && enabled {
            painter.circle_filled(
                dot_center,
                dot_r + 2.6,
                Color32::from_rgba_unmultiplied(74, 222, 128, (58.0 * t) as u8),
            );
        }

        let off_dot = if hovered {
            Palette::ACCENT_BRAND
        } else if play_stop_icon {
            Palette::TEXT_PRIMARY
        } else {
            Palette::TEXT_MUTED
        };
        let mut dot_color = mix(off_dot, Palette::SUCCESS, t);
        if !enabled {
            dot_color = dot_color.gamma_multiply(0.45);
        }
        if play_stop_icon {
            if active {
                painter.rect_filled(
                    egui::Rect::from_center_size(dot_center, egui::vec2(6.8, 6.8)),
                    CornerRadius::same(1),
                    dot_color,
                );
            } else {
                let pts = vec![
                    egui::pos2(dot_center.x - 2.8, dot_center.y - 4.0),
                    egui::pos2(dot_center.x + 4.2, dot_center.y),
                    egui::pos2(dot_center.x - 2.8, dot_center.y + 4.0),
                ];
                painter.add(egui::Shape::convex_polygon(pts, dot_color, Stroke::NONE));
            }
        } else {
            painter.circle_filled(dot_center, dot_r, dot_color);
        }

        let text_color = if !enabled {
            Palette::TEXT_MUTED.gamma_multiply(0.65)
        } else if active {
            Color32::from_rgb(228, 252, 236)
        } else if hovered {
            Color32::WHITE
        } else {
            Palette::TEXT_PRIMARY
        };
        let text_pos = egui::pos2(
            dot_center.x + dot_r + dot_gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, text_color);
    }

    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Reusable flat checkbox with a crimson accent fill (`Palette::ACCENT_BRAND`) and crisp white checkmark.
/// Drop-in replacement for `ui.checkbox(checked, text)`.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: impl Into<WidgetText>) -> Response {
    let widget_text: WidgetText = text.into();
    let box_size = 15.0_f32;
    let icon_gap = 6.0_f32;

    let galley = if widget_text.is_empty() {
        None
    } else {
        let wrap_w = (ui.available_width() - box_size - icon_gap).max(20.0);
        Some(widget_text.into_galley(ui, None, wrap_w, egui::TextStyle::Body))
    };

    let desired_size = if let Some(ref g) = galley {
        egui::vec2(
            box_size + icon_gap + g.size().x,
            box_size.max(g.size().y).max(18.0),
        )
    } else {
        egui::vec2(box_size.max(16.0), box_size.max(16.0))
    };

    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() && ui.is_enabled() {
        *checked = !*checked;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let enabled = ui.is_enabled();
        let hovered = response.hovered() && enabled;
        let t = ui.ctx().animate_bool_responsive(response.id, *checked);
        let painter = ui.painter();

        let box_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + box_size * 0.5, rect.center().y),
            egui::vec2(box_size, box_size),
        );

        let unchecked_fill = if hovered {
            Palette::BG_BUTTON_HOVER
        } else {
            Palette::BG_BUTTON
        };
        let checked_fill = if hovered {
            Color32::from_rgb(242, 74, 86)
        } else {
            Palette::ACCENT_BRAND
        };

        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        let mut fill = Color32::from_rgb(
            mix(unchecked_fill.r(), checked_fill.r()),
            mix(unchecked_fill.g(), checked_fill.g()),
            mix(unchecked_fill.b(), checked_fill.b()),
        );
        if !enabled {
            fill = fill.gamma_multiply(0.5);
        }

        let border = if t < 0.5 {
            let stroke_color = if hovered {
                Palette::BORDER_HOVER
            } else {
                Palette::BORDER_CONTROL
            };
            Stroke::new(1.0, stroke_color.gamma_multiply(1.0 - t * 2.0))
        } else {
            Stroke::NONE
        };

        painter.rect(
            box_rect,
            CornerRadius::same(4),
            fill,
            border,
            egui::StrokeKind::Inside,
        );

        // Crisp white checkmark when checked
        if t > 0.05 {
            let check_color = Color32::WHITE.gamma_multiply(if enabled { t } else { t * 0.5 });
            let p1 = egui::pos2(
                box_rect.left() + box_size * 0.24,
                box_rect.top() + box_size * 0.53,
            );
            let p2 = egui::pos2(
                box_rect.left() + box_size * 0.43,
                box_rect.top() + box_size * 0.72,
            );
            let p3 = egui::pos2(
                box_rect.left() + box_size * 0.77,
                box_rect.top() + box_size * 0.30,
            );
            painter.add(egui::Shape::line(
                vec![p1, p2, p3],
                Stroke::new(1.8, check_color),
            ));
        }

        if let Some(g) = galley {
            let text_pos = egui::pos2(
                box_rect.right() + icon_gap,
                rect.center().y - g.size().y * 0.5,
            );
            let text_color = if !enabled {
                Palette::TEXT_MUTED
            } else if hovered {
                Color32::WHITE
            } else {
                Palette::TEXT_PRIMARY
            };
            painter.galley(text_pos, g, text_color);
        }
    }

    if ui.is_enabled() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Outcome of a single frame of [`confirm_dialog`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    Pending,
    Confirmed,
    Cancelled,
}

/// Reusable centered flat confirmation window (`Cancel` / `confirm_label`) for destructive or
/// important actions across any Grimlite Ri tool window.
pub fn confirm_dialog(
    ctx: &Context,
    id: &str,
    title: &str,
    message: &str,
    confirm_label: &str,
    destructive: bool,
) -> ConfirmAction {
    let mut action = ConfirmAction::Pending;

    let frame = window_frame(ctx);

    egui::Window::new(title)
        .id(egui::Id::new(id))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .auto_sized()
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .frame(frame)
        .show(ctx, |ui| {
            let esc_pressed = consume_esc_if_focused(ui);
            let content_w = 256.0;
            ui.set_width(content_w + 24.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            window_header(
                ui,
                title,
                Some(if destructive {
                    Palette::ACCENT_BRAND
                } else {
                    Palette::TEXT_TITLE
                }),
                None,
                None,
            );
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(content_w);
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);

                    ui.label(
                        RichText::new(message)
                            .size(12.0)
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);

                    ui.allocate_ui_with_layout(
                        egui::vec2(content_w, 24.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let confirm_resp = if destructive {
                                danger_button(ui, confirm_label, true, [74.0, 23.0])
                            } else {
                                primary_button(ui, confirm_label, [74.0, 23.0])
                            };
                            if confirm_resp.clicked() {
                                action = ConfirmAction::Confirmed;
                            }

                            if ui
                                .add_sized([68.0, 23.0], egui::Button::new("Cancel"))
                                .clicked()
                                || esc_pressed
                            {
                                action = ConfirmAction::Cancelled;
                            }
                        },
                    );
                });
        });

    action
}

/// Paints a crisp status indicator dot with an optional soft radial halo.
pub fn status_dot(ui: &mut Ui, color: Color32, glow: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if glow {
            p.circle_filled(
                rect.center(),
                4.6,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 64),
            );
        }
        p.circle_filled(rect.center(), 3.0, color);
    }
    resp
}

/// Compact sunken capsule container for grouping related navbar / toolbar quick-actions tightly.
pub fn toolbar_group(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) -> Response {
    egui::Frame::new()
        .fill(Palette::BG_PILL)
        .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(3, 1))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                add_contents(ui);
            });
        })
        .response
}

/// Compact vertical hairline separator for the desktop navbar (`14 px` tall, zero vertical bloat).
pub fn nav_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(5.0, 14.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().line_segment(
            [
                egui::pos2(rect.center().x, rect.top() + 1.0),
                egui::pos2(rect.center().x, rect.bottom() - 1.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
        );
    }
}

/// Compact stylized brand badge for the top navbar (`[● Grimlite Ri]`).
pub fn nav_brand_badge(ui: &mut Ui, title: &str) -> Response {
    let font = egui::FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font, Palette::ACCENT_BRAND);
    let dot_r = 3.0_f32;
    let gap = 5.0_f32;
    let pad_x = 6.0_f32;
    let desired = egui::vec2(
        (pad_x * 2.0 + dot_r * 2.0 + gap + galley.size().x).ceil(),
        20.0,
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let p = ui.painter();
        if hovered {
            p.rect(
                rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(230, 57, 70, 22),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(230, 57, 70, 95)),
                egui::StrokeKind::Inside,
            );
        }
        let dot_c = egui::pos2(rect.left() + pad_x + dot_r, rect.center().y);
        p.circle_filled(dot_c, dot_r + 2.0, Palette::ACCENT_GLOW);
        p.circle_filled(dot_c, dot_r, Palette::ACCENT_BRAND);

        let text_pos = egui::pos2(
            dot_c.x + dot_r + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        let text_col = if hovered {
            Color32::from_rgb(255, 92, 104)
        } else {
            Palette::ACCENT_BRAND
        };
        p.galley(text_pos, galley, text_col);
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Compact navbar link item with subtle hover pill and bottom crimson indicator when active.
pub fn nav_item(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let font = egui::FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Palette::TEXT_PRIMARY);
    let pad_x = 6.0_f32;
    let desired = egui::vec2((galley.size().x + pad_x * 2.0).ceil(), 20.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let p = ui.painter();

        let bg = if selected {
            Color32::from_rgba_unmultiplied(230, 57, 70, 26)
        } else if hovered {
            Color32::from_rgba_unmultiplied(255, 255, 255, 11)
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            p.rect_filled(rect, CornerRadius::same(4), bg);
        }

        if selected {
            let bar = egui::Rect::from_min_max(
                egui::pos2(rect.left() + 5.0, rect.bottom() - 2.0),
                egui::pos2(rect.right() - 5.0, rect.bottom()),
            );
            p.rect_filled(bar, CornerRadius::same(1), Palette::ACCENT_BRAND);
        }

        let text_col = if selected || hovered {
            Color32::WHITE
        } else {
            Palette::TEXT_TITLE
        };
        let text_pos = egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        p.galley(text_pos, galley, text_col);
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Custom compact dropdown menu button for the desktop navbar reusing [`nav_item`] so every
/// menu button matches the exact `20 px` height with zero vertical padding bloat.
pub fn nav_menu_button(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    let popup_id = ui.make_persistent_id(id_salt);
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let resp = nav_item(ui, is_open, label);
    egui::Popup::menu(&resp).id(popup_id).show(|ui| {
        ui.set_min_width(132.0);
        add_contents(ui);
    });
}

/// Compact split pill for Maid (`[● | Maid]`):
/// left segment toggles Maid running state; right segment toggles the Maid window.
/// Returns `(toggled_running, clicked_window)`.
pub fn maid_split_pill(ui: &mut Ui, running: bool, window_open: bool) -> (bool, bool) {
    let mut toggled = false;
    let mut open_clicked = false;

    let border = if running {
        Palette::SUCCESS_DIM
    } else if window_open {
        Palette::ACCENT_PRIMARY_BORDER
    } else {
        Palette::BORDER_SUBTLE
    };
    let fill = if running {
        Palette::SUCCESS_BG
    } else if window_open {
        Color32::from_rgba_unmultiplied(230, 57, 70, 22)
    } else {
        Palette::BG_PILL
    };

    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(2, 1))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // Left toggle segment (status dot)
                let (dot_rect, dot_resp) =
                    ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
                if ui.is_rect_visible(dot_rect) {
                    let p = ui.painter();
                    if dot_resp.hovered() {
                        p.rect_filled(
                            dot_rect,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 14),
                        );
                    }
                    let c = dot_rect.center();
                    if running {
                        p.circle_filled(c, 4.8, Color32::from_rgba_unmultiplied(74, 222, 128, 65));
                        p.circle_filled(c, 3.0, Palette::SUCCESS);
                    } else {
                        let col = if dot_resp.hovered() {
                            Palette::ACCENT_BRAND
                        } else {
                            Palette::TEXT_MUTED
                        };
                        p.circle_filled(c, 2.8, col);
                    }
                }
                if dot_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if running { "Stop Maid" } else { "Start Maid" })
                    .clicked()
                {
                    toggled = true;
                }

                // Hairline divider between toggle and window label
                let (div_rect, _) =
                    ui.allocate_exact_size(egui::vec2(3.0, 12.0), egui::Sense::hover());
                ui.painter().line_segment(
                    [
                        egui::pos2(div_rect.center().x, div_rect.top() + 1.0),
                        egui::pos2(div_rect.center().x, div_rect.bottom() - 1.0),
                    ],
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
                );

                // Right label segment (opens Maid window)
                let font = egui::FontId::proportional(11.5);
                let galley = ui
                    .painter()
                    .layout_no_wrap("Maid".to_owned(), font, Color32::WHITE);
                let (lbl_rect, lbl_resp) = ui.allocate_exact_size(
                    egui::vec2((galley.size().x + 8.0).ceil(), 16.0),
                    egui::Sense::click(),
                );
                if ui.is_rect_visible(lbl_rect) {
                    let p = ui.painter();
                    if lbl_resp.hovered() {
                        p.rect_filled(
                            lbl_rect,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 14),
                        );
                    }
                    let col = if running {
                        Color32::from_rgb(228, 252, 236)
                    } else if window_open || lbl_resp.hovered() {
                        Color32::WHITE
                    } else {
                        Palette::TEXT_PRIMARY
                    };
                    p.galley(
                        egui::pos2(
                            lbl_rect.center().x - galley.size().x * 0.5,
                            lbl_rect.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        col,
                    );
                }
                if lbl_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Open Maid Remake window")
                    .clicked()
                {
                    open_clicked = true;
                }
            });
        });

    (toggled, open_clicked)
}

/// Ultra-compact animated toggle pill designed for dense game-bot toolbars (navbar quick actions).
pub fn compact_toggle_pill(
    ui: &mut Ui,
    active: bool,
    enabled: bool,
    label_off: &str,
    label_on: &str,
    play_stop_icon: bool,
    height: f32,
) -> Response {
    let label = if active { label_on } else { label_off };
    let font = egui::FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::WHITE);

    let icon_r = 2.9_f32;
    let icon_gap = 5.0_f32;
    let pad_x = 7.0_f32;
    let content_w = icon_r * 2.0 + icon_gap + galley.size().x;
    let desired = egui::vec2((content_w + pad_x * 2.0).ceil(), height);

    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let t = ui.ctx().animate_bool_responsive(response.id, active);
        let painter = ui.painter();

        let mix = |a: Color32, b: Color32, f: f32| {
            let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
            Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
        };

        let off_fill = if pressed {
            Palette::BG_BUTTON_ACTIVE
        } else if hovered {
            Palette::BG_BUTTON_HOVER
        } else {
            Palette::BG_BUTTON
        };
        let on_fill = if pressed {
            Palette::SUCCESS_BG_ACTIVE
        } else if hovered {
            Palette::SUCCESS_BG_HOVER
        } else {
            Palette::SUCCESS_BG
        };

        let mut fill = mix(off_fill, on_fill, t);
        let off_border = if hovered {
            Palette::BORDER_HOVER
        } else {
            Palette::BORDER_SUBTLE
        };
        let on_border = if hovered {
            Palette::SUCCESS
        } else {
            Palette::SUCCESS_DIM
        };
        let mut border = mix(off_border, on_border, t);
        if !enabled {
            fill = fill.gamma_multiply(0.55);
            border = border.gamma_multiply(0.45);
        }

        painter.rect(
            rect,
            CornerRadius::same(4),
            fill,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        if enabled && !pressed {
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 3.0, rect.top() + 1.0),
                    egui::pos2(rect.right() - 3.0, rect.top() + 1.0),
                ],
                Stroke::new(1.0, Palette::GLASS_HIGHLIGHT),
            );
        }

        let start_x = rect.center().x - content_w * 0.5;
        let icon_c = egui::pos2(start_x + icon_r, rect.center().y);

        if t > 0.05 && enabled {
            painter.circle_filled(
                icon_c,
                icon_r + 2.2,
                Color32::from_rgba_unmultiplied(74, 222, 128, (55.0 * t) as u8),
            );
        }

        let off_icon = if hovered {
            Palette::ACCENT_BRAND
        } else if play_stop_icon {
            Palette::TEXT_PRIMARY
        } else {
            Palette::TEXT_MUTED
        };
        let mut icon_col = mix(off_icon, Palette::SUCCESS, t);
        if !enabled {
            icon_col = icon_col.gamma_multiply(0.45);
        }

        if play_stop_icon {
            if active {
                painter.rect_filled(
                    egui::Rect::from_center_size(icon_c, egui::vec2(6.0, 6.0)),
                    CornerRadius::same(1),
                    icon_col,
                );
            } else {
                let pts = vec![
                    egui::pos2(icon_c.x - 2.4, icon_c.y - 3.6),
                    egui::pos2(icon_c.x + 3.6, icon_c.y),
                    egui::pos2(icon_c.x - 2.4, icon_c.y + 3.6),
                ];
                painter.add(egui::Shape::convex_polygon(pts, icon_col, Stroke::NONE));
            }
        } else {
            painter.circle_filled(icon_c, icon_r, icon_col);
        }

        let text_col = if !enabled {
            Palette::TEXT_MUTED.gamma_multiply(0.65)
        } else if active {
            Color32::from_rgb(228, 252, 236)
        } else if hovered {
            Color32::WHITE
        } else {
            Palette::TEXT_PRIMARY
        };
        let text_pos = egui::pos2(
            icon_c.x + icon_r + icon_gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, text_col);
    }

    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Compact toolbar action button with crisp border and subtle top highlight matching `toolbar_group` height.
pub fn toolbar_action_button(ui: &mut Ui, label: &str, height: f32) -> Response {
    let font = egui::FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Palette::TEXT_PRIMARY);
    let desired = egui::vec2((galley.size().x + 14.0).ceil().max(42.0), height);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let p = ui.painter();

        let bg = if pressed {
            Palette::BG_BUTTON_ACTIVE
        } else if hovered {
            Palette::BG_BUTTON_HOVER
        } else {
            Palette::BG_BUTTON
        };
        let border = if pressed {
            Palette::ACCENT_BRAND
        } else if hovered {
            Palette::BORDER_HOVER
        } else {
            Palette::BORDER_CONTROL
        };

        p.rect(
            rect,
            CornerRadius::same(4),
            bg,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        if !pressed {
            p.line_segment(
                [
                    egui::pos2(rect.left() + 3.0, rect.top() + 1.0),
                    egui::pos2(rect.right() - 3.0, rect.top() + 1.0),
                ],
                Stroke::new(1.0, Palette::GLASS_HIGHLIGHT),
            );
        }

        let text_col = if hovered || pressed {
            Color32::WHITE
        } else {
            Palette::TEXT_PRIMARY
        };
        p.galley(
            egui::pos2(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            text_col,
        );
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Compact vector refresh / sync icon button (replaces plain `"x"` quick-jump sync button).
pub fn refresh_icon_button(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let p = ui.painter();

        let bg = if pressed {
            Palette::BG_BUTTON_ACTIVE
        } else if hovered {
            Palette::BG_BUTTON_HOVER
        } else {
            Palette::BG_BUTTON
        };
        let border = if pressed {
            Palette::ACCENT_BRAND
        } else if hovered {
            Palette::BORDER_HOVER
        } else {
            Palette::BORDER_SUBTLE
        };

        p.rect(
            rect,
            CornerRadius::same(4),
            bg,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let icon_col = if pressed {
            Palette::ACCENT_BRAND
        } else if hovered {
            Color32::WHITE
        } else {
            Palette::TEXT_TITLE
        };
        let c = rect.center();
        let r = (size * 0.25).clamp(3.8, 5.4);
        let stroke = Stroke::new(1.4, icon_col);
        let arm = (r * 0.62).clamp(2.4, 3.4);

        // Two counter-clockwise curved arrows (top-left & bottom-right tips)
        let segments = 10;
        let top_start = -0.15_f32;
        let top_end = -2.42_f32;
        let top_pts: Vec<egui::Pos2> = (0..=segments)
            .map(|i| {
                let a = top_start + (top_end - top_start) * (i as f32 / segments as f32);
                egui::pos2(c.x + r * a.cos(), c.y + r * a.sin())
            })
            .collect();
        p.add(egui::Shape::line(top_pts, stroke));
        let top_tip = egui::pos2(c.x + r * top_end.cos(), c.y + r * top_end.sin());
        p.add(egui::Shape::line(
            vec![
                top_tip + egui::vec2(0.0, -arm),
                top_tip,
                top_tip + egui::vec2(arm, 0.0),
            ],
            stroke,
        ));

        let bot_start = std::f32::consts::PI - 0.15_f32;
        let bot_end = std::f32::consts::PI - 2.42_f32;
        let bot_pts: Vec<egui::Pos2> = (0..=segments)
            .map(|i| {
                let a = bot_start + (bot_end - bot_start) * (i as f32 / segments as f32);
                egui::pos2(c.x + r * a.cos(), c.y + r * a.sin())
            })
            .collect();
        p.add(egui::Shape::line(bot_pts, stroke));
        let bot_tip = egui::pos2(c.x + r * bot_end.cos(), c.y + r * bot_end.sin());
        p.add(egui::Shape::line(
            vec![
                bot_tip + egui::vec2(-arm, 0.0),
                bot_tip,
                bot_tip + egui::vec2(0.0, arm),
            ],
            stroke,
        ));
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_dialog_is_compact() {
        let ctx = Context::default();
        let mut rect = None;
        for _ in 0..4 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            ));
            let mut out = ctx.run_ui(input, |ui| {
                let _ = confirm_dialog(
                    ui.ctx(),
                    "test_confirm_dialog",
                    "Delete Account",
                    "Remove saved account \"remake\"?",
                    "Delete",
                    true,
                );
            });
            out.textures_delta.clear();
            rect = ctx.memory(|m| m.area_rect(egui::Id::new("test_confirm_dialog")));
        }
        let r = rect.expect("confirm dialog should render");
        assert!(
            r.width() <= 310.0 && r.height() <= 130.0,
            "confirm dialog should be compact, got {}x{}",
            r.width(),
            r.height()
        );
    }

    #[test]
    fn escape_closes_only_focused_top_window() {
        let ctx = Context::default();
        let mut back_open = true;
        let mut front_open = true;

        let make_input = |esc: bool| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            if esc {
                input.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            input
        };

        let run_windows = |input: egui::RawInput, back_open: &mut bool, front_open: &mut bool| {
            let mut out = ctx.run_ui(input, |ui| {
                if *back_open {
                    egui::Window::new("Back")
                        .id(egui::Id::new("esc_test_back"))
                        .default_pos([10.0, 10.0])
                        .title_bar(false)
                        .show(ui.ctx(), |ui| {
                            window_header(ui, "Back", None, None, Some(back_open));
                        });
                }
                if *front_open {
                    egui::Window::new("Front")
                        .id(egui::Id::new("esc_test_front"))
                        .default_pos([300.0, 10.0])
                        .title_bar(false)
                        .show(ui.ctx(), |ui| {
                            window_header(ui, "Front", None, None, Some(front_open));
                        });
                }
            });
            out.textures_delta.clear();
        };

        // Frame 1 & 2: open back first, then front (front becomes top of focus stack)
        for _ in 0..2 {
            run_windows(make_input(false), &mut back_open, &mut front_open);
        }
        assert!(back_open && front_open);

        // Simulate pressing and dragging inside front window (must not panic on Context lock)
        let mut press_input = make_input(false);
        press_input
            .events
            .push(egui::Event::PointerMoved(egui::pos2(320.0, 20.0)));
        press_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(320.0, 20.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        run_windows(press_input, &mut back_open, &mut front_open);

        let mut drag_input = make_input(false);
        drag_input
            .events
            .push(egui::Event::PointerMoved(egui::pos2(360.0, 40.0)));
        run_windows(drag_input, &mut back_open, &mut front_open);

        let mut release_input = make_input(false);
        release_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(360.0, 40.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        run_windows(release_input, &mut back_open, &mut front_open);

        // Press Escape once -> only front closes, back stays open
        run_windows(make_input(true), &mut back_open, &mut front_open);
        assert!(!front_open, "focused top window should close on Escape");
        assert!(back_open, "background window should remain open");

        // Next frame (back is now top of stack), press Escape -> back closes
        run_windows(make_input(false), &mut back_open, &mut front_open);
        run_windows(make_input(true), &mut back_open, &mut front_open);
        assert!(!back_open, "now-focused back window should close on Escape");
    }

    #[test]
    fn reorderable_list_box_drags_item_to_new_slot() {
        let ctx = egui::Context::default();
        let items = ["Alpha", "Beta", "Gamma"];
        let indices = [0usize, 1, 2];
        let run_frame = |events: Vec<egui::Event>| -> (Option<ReorderEvent>, Vec<egui::Pos2>) {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(400.0, 300.0),
            ));
            input.events = events;
            let mut evt = None;
            let mut grip_centers = Vec::new();
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    evt = reorderable_list_box(
                        ui,
                        "test_reorder_list",
                        Some(120.0),
                        items.len(),
                        &indices,
                        true,
                        None,
                        "",
                        |_| false,
                        |i| Some(items[i].to_string()),
                        |ui, i| {
                            let r = ui.label(items[i]).rect;
                            // Grip is immediately to the left of the row content inside `list_row`.
                            grip_centers.push(egui::pos2(r.left() - 10.0, r.center().y));
                        },
                    );
                });
            });
            output.textures_delta.clear();
            (evt, grip_centers)
        };

        // Warm-up layout frame
        let (evt, grip_centers) = run_frame(vec![]);
        assert_eq!(evt, None);
        assert_eq!(grip_centers.len(), 3);
        let start = grip_centers[0];
        let target = egui::pos2(grip_centers[2].x, grip_centers[2].y + 8.0);

        // Press on row 0 grip
        assert_eq!(
            run_frame(vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ])
            .0,
            None
        );
        // Drag past row 2 bottom
        assert_eq!(run_frame(vec![egui::Event::PointerMoved(target)]).0, None);
        // Release pointer -> emits ReorderEvent { from: 0, to: 2 }
        let (dropped, _) = run_frame(vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(dropped, Some(ReorderEvent { from: 0, to: 2 }));
    }

    #[test]
    fn compact_toolbar_primitives_render_within_compact_bounds() {
        let ctx = Context::default();
        apply(&ctx);
        let mut group_rect = None;
        let mut pill_rect = None;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 200.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            egui::Panel::top("test_compact_nav").show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let _ = nav_brand_badge(ui, "Grimlite Ri");
                    let _ = nav_item(ui, true, "Bot");
                    let _ = maid_split_pill(ui, true, false);
                    group_rect = Some(
                        toolbar_group(ui, |ui| {
                            pill_rect = Some(
                                compact_toggle_pill(ui, true, true, "Bot", "Botting", true, 20.0)
                                    .rect,
                            );
                            let _ = compact_toggle_pill(
                                ui, false, true, "Auto Atk", "Auto Atk", false, 20.0,
                            );
                            let _ = refresh_icon_button(ui, 20.0);
                        })
                        .rect,
                    );
                    let _ = toolbar_action_button(ui, "Bank", 24.0);
                });
            });
        });
        out.textures_delta.clear();

        let gr = group_rect.expect("toolbar_group should render");
        let pr = pill_rect.expect("compact_toggle_pill should render");
        assert!(
            gr.height() <= 28.0 && gr.width() <= 210.0,
            "toolbar group should remain compact, got {}x{}",
            gr.width(),
            gr.height()
        );
        assert!(
            (pr.height() - 20.0).abs() < 0.5,
            "compact_toggle_pill should honor explicit height, got {}",
            pr.height()
        );
    }

    #[test]
    fn text_input_and_segmented_switch_match_button_height() {
        let ctx = Context::default();
        apply(&ctx);
        let mut btn_h = 0.0_f32;
        let mut input_h = 0.0_f32;
        let mut seg_h = 0.0_f32;
        let mut val = String::from("test");
        let mut flag = false;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 200.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.horizontal(|ui| {
                    btn_h = ui.button("Clear").rect.height();
                    input_h = text_input(ui, &mut val, "Hint", 120.0).rect.height();
                    seg_h = segmented_switch(ui, &mut flag, "A", "B", 100.0)
                        .rect
                        .height();
                });
            });
        });
        out.textures_delta.clear();

        assert!(
            (input_h - btn_h).abs() <= 1.0,
            "text_input height ({input_h}) should match button height ({btn_h})"
        );
        assert!(
            (seg_h - btn_h).abs() <= 0.5,
            "segmented_switch height ({seg_h}) should match button height ({btn_h})"
        );
    }

    #[test]
    fn toolbar_group_shrink_wraps_inside_rtl_parent() {
        let ctx = Context::default();
        apply(&ctx);
        let mut cell_x = 0.0_f32;
        let mut refresh_x = 0.0_f32;
        let mut group_w = 0.0_f32;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 100.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            egui::Panel::top("test_rtl_group").show(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let _ = toolbar_action_button(ui, "Bank", 24.0);
                    group_w = toolbar_group(ui, |ui| {
                        refresh_x = refresh_icon_button(ui, 20.0).rect.left();
                        cell_x = dropdown(ui, "test_cell", "r11", 76.0, |_| {})
                            .response
                            .rect
                            .left();
                    })
                    .rect
                    .width();
                });
            });
        });
        out.textures_delta.clear();

        assert!(
            refresh_x > cell_x,
            "refresh icon ({refresh_x}) must be to the right of cell dropdown ({cell_x})"
        );
        assert!(
            group_w < 160.0,
            "toolbar_group should shrink-wrap its children, got width {group_w}"
        );
    }

    #[test]
    fn compact_navbar_primitives_stay_within_nav_bar_height() {
        let ctx = Context::default();
        apply(&ctx);
        let mut bar_h = 0.0_f32;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(960.0, 200.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let nav_frame = egui::Frame::new()
                .fill(Palette::BG_SURFACE)
                .inner_margin(Margin::symmetric(6, 3))
                .stroke(Stroke::NONE);
            let resp = egui::Panel::top("test_compact_nav")
                .frame(nav_frame)
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 20.0;
                    ui.set_min_height(crate::NAV_BAR_HEIGHT - 6.0);
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let _ = nav_brand_badge(ui, "Grimlite Ri");
                        nav_separator(ui);
                        let _ = nav_item(ui, false, "Accounts");
                        nav_separator(ui);
                        let _ = nav_item(ui, false, "Bot");
                        nav_menu_button(ui, "test_tools", "Tools", |_| {});
                        nav_menu_button(ui, "test_packets", "Packets", |_| {});
                        nav_menu_button(ui, "test_plugins", "Plugins", |_| {});
                        let _ = nav_item(ui, false, "Options");
                        let _ = maid_split_pill(ui, false, false);
                    });
                })
                .response;
            bar_h = resp.rect.height();
        });
        out.textures_delta.clear();

        assert!(
            bar_h <= crate::NAV_BAR_HEIGHT + 1.0,
            "compact navbar height should stay <= {}px, got {bar_h}px",
            crate::NAV_BAR_HEIGHT + 1.0
        );
    }
}
