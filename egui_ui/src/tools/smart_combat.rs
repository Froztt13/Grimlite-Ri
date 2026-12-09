//! Smart Combat Config window — customizable per-class rotation rules & safety guards.

use crate::{show_detached_window_sized, theme};
use egui::{ComboBox, Context, DragValue, RichText, ScrollArea, TextEdit, Ui};
use grimlite_bot::Bot;
use grimlite_bot::smart_combat::{
    CompareOp, ConditionKind, CounterAction, MAX_SKILL_IDX, RotationMode, SmartClassProfile,
    SmartCondition, SmartGuard, SmartRule, default_class_profiles, find_matching_profile,
};
use std::sync::Arc;

pub struct SmartCombatWindow {
    bot: Arc<Bot>,
    pub open: bool,
    profiles: Vec<SmartClassProfile>,
    loaded: bool,
    selected_idx: usize,
    search: String,
    aliases_buf: String,
    last_selected_for_buf: Option<usize>,
    dirty: bool,
    status: String,
}

impl SmartCombatWindow {
    pub fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot,
            open: false,
            profiles: Vec::new(),
            loaded: false,
            selected_idx: 0,
            search: String::new(),
            aliases_buf: String::new(),
            last_selected_for_buf: None,
            dirty: false,
            status: String::new(),
        }
    }

    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.profiles = self.bot.smart_combat_store.profiles();
        self.loaded = true;
        self.selected_idx = 0;
        self.last_selected_for_buf = None;
    }

    fn sync_aliases_buf(&mut self) {
        if self.last_selected_for_buf != Some(self.selected_idx) {
            self.last_selected_for_buf = Some(self.selected_idx);
            self.aliases_buf = self
                .profiles
                .get(self.selected_idx)
                .map(|p| p.aliases.join(", "))
                .unwrap_or_default();
        }
    }

    pub fn show(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }
        self.ensure_loaded();
        let equipped_class = self.bot.smart_combat.lock().last_class_raw.clone();

        let mut open = self.open;
        show_detached_window_sized(
            ctx,
            "grimlite_smart_combat",
            "Smart Combat Config",
            [780.0, 450.0],
            Some([620.0, 320.0]),
            &mut open,
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                ui.spacing_mut().interact_size.y = 20.0;

                egui::Panel::left("smart_combat_left_list")
                    .default_size(205.0)
                    .min_size(175.0)
                    .max_size(260.0)
                    .show(ui, |ui| {
                        self.show_left_panel(ui, &equipped_class);
                    });

                egui::CentralPanel::default().show(ui, |ui| {
                    self.show_right_panel(ui, &equipped_class);
                });
            },
        );
        self.open = open;
    }

    fn show_left_panel(&mut self, ui: &mut Ui, equipped_class: &str) {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text("Search classes...")
                    .desired_width((ui.available_width() - 62.0).max(60.0)),
            );
            if theme::primary_button(ui, "+ Add", [56.0, 20.0]).clicked() {
                let name = if !equipped_class.trim().is_empty()
                    && !self
                        .profiles
                        .iter()
                        .any(|p| p.matches_class(equipped_class))
                {
                    equipped_class.trim().to_string()
                } else {
                    format!("Custom Class {}", self.profiles.len() + 1)
                };
                self.profiles.push(SmartClassProfile {
                    name,
                    aliases: Vec::new(),
                    mode: RotationMode::Rotating,
                    rules: Vec::new(),
                    guards: Vec::new(),
                });
                self.selected_idx = self.profiles.len() - 1;
                self.last_selected_for_buf = None;
                self.dirty = true;
            }
        });
        ui.add_space(4.0);

        let query = self.search.trim().to_ascii_lowercase();
        let list_h = (ui.available_height() - 32.0).max(120.0);
        theme::list_box(ui, Some(list_h), |ui| {
            ScrollArea::vertical()
                .id_salt("smart_combat_class_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut row_idx = 0usize;
                    for (idx, prof) in self.profiles.iter().enumerate() {
                        if !query.is_empty()
                            && !prof.name.to_ascii_lowercase().contains(&query)
                            && !prof
                                .aliases
                                .iter()
                                .any(|a| a.to_ascii_lowercase().contains(&query))
                        {
                            continue;
                        }
                        let is_equipped =
                            !equipped_class.is_empty() && prof.matches_class(equipped_class);
                        let label = if is_equipped {
                            format!("{} *", prof.name)
                        } else {
                            prof.name.clone()
                        };
                        let color = if is_equipped {
                            Some(theme::Palette::SUCCESS)
                        } else {
                            None
                        };
                        if theme::list_text_row(
                            ui,
                            row_idx,
                            idx == self.selected_idx,
                            2,
                            label,
                            color,
                        )
                        .clicked()
                        {
                            self.selected_idx = idx;
                            self.last_selected_for_buf = None;
                        }
                        row_idx += 1;
                    }
                });
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let can_edit = self.selected_idx < self.profiles.len();
            if ui
                .add_enabled(can_edit, egui::Button::new("Duplicate"))
                .clicked()
                && let Some(cur) = self.profiles.get(self.selected_idx).cloned()
            {
                let mut copy = cur;
                copy.name = format!("{} (Copy)", copy.name);
                copy.aliases.clear();
                self.profiles.push(copy);
                self.selected_idx = self.profiles.len() - 1;
                self.last_selected_for_buf = None;
                self.dirty = true;
            }
            if theme::danger_button(ui, "Delete", can_edit && self.profiles.len() > 1, [54.0, 20.0])
                .clicked()
            {
                self.profiles.remove(self.selected_idx);
                if self.selected_idx >= self.profiles.len() {
                    self.selected_idx = self.profiles.len().saturating_sub(1);
                }
                self.last_selected_for_buf = None;
                self.dirty = true;
            }
            if ui
                .button("Reset All")
                .on_hover_text("Restore all built-in class presets")
                .clicked()
            {
                match self.bot.smart_combat_store.reset_defaults() {
                    Ok(defaults) => {
                        self.profiles = defaults;
                        self.selected_idx = 0;
                        self.last_selected_for_buf = None;
                        self.dirty = false;
                        self.bot.smart_combat.lock().reset();
                        self.status = "Restored default presets.".into();
                    }
                    Err(e) => self.status = format!("Reset failed: {e}"),
                }
            }
        });
    }

    fn show_right_panel(&mut self, ui: &mut Ui, equipped_class: &str) {
        self.sync_aliases_buf();
        if self.selected_idx >= self.profiles.len() {
            ui.label(RichText::new("Select or add a class profile.").weak());
            return;
        }

        let mut changed = false;
        let mut reset_this_class = false;
        let mut save_clicked = false;

        let prof_name = self.profiles[self.selected_idx].name.clone();
        let has_default = find_matching_profile(&default_class_profiles(), &prof_name).is_some();

        // Top metadata bar
        theme::card(ui, "Class Profile", |ui| {
            let prof = &mut self.profiles[self.selected_idx];
            ui.horizontal(|ui| {
                ui.label(RichText::new("Name").small().weak());
                if ui
                    .add(
                        TextEdit::singleline(&mut prof.name)
                            .hint_text("Exact AQW class name")
                            .desired_width(180.0),
                    )
                    .changed()
                {
                    changed = true;
                }
                if !equipped_class.trim().is_empty()
                    && ui
                        .small_button("Use Equipped")
                        .on_hover_text(format!("Set name to {equipped_class}"))
                        .clicked()
                {
                    prof.name = equipped_class.trim().to_string();
                    changed = true;
                }

                ui.add_space(6.0);
                ui.label(RichText::new("Mode").small().weak());
                let mut is_priority = prof.mode == RotationMode::Priority;
                if theme::segmented_switch(ui, &mut is_priority, "Rotating", "Priority", 150.0)
                    .changed()
                {
                    prof.mode = if is_priority {
                        RotationMode::Priority
                    } else {
                        RotationMode::Rotating
                    };
                    changed = true;
                }
            });

            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Aliases").small().weak());
                if ui
                    .add(
                        TextEdit::singleline(&mut self.aliases_buf)
                            .hint_text("Optional comma-separated aliases (e.g. Chrono ShadowHunter)")
                            .desired_width(ui.available_width()),
                    )
                    .changed()
                {
                    prof.aliases = self
                        .aliases_buf
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    changed = true;
                }
            });
        });

        ui.add_space(4.0);

        let body_h = (ui.available_height() - 30.0).max(120.0);
        ScrollArea::vertical()
            .id_salt(("smart_combat_editor_scroll", self.selected_idx))
            .max_height(body_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let prof = &mut self.profiles[self.selected_idx];

                // Priority Rules section
                theme::card(ui, "", |ui| {
                    ui.horizontal(|ui| {
                        card_title_with_bar(
                            ui,
                            if prof.mode == RotationMode::Priority {
                                "Priority Rules (Top-to-Bottom)"
                            } else {
                                "Priority Overrides (Before Rotation)"
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::primary_button(ui, "+ Add Rule", [78.0, 20.0]).clicked() {
                                prof.rules.push(SmartRule {
                                    skill_idx: 1,
                                    ..Default::default()
                                });
                                changed = true;
                            }
                        });
                    });
                    ui.add_space(4.0);

                    if prof.rules.is_empty() {
                        ui.label(
                            RichText::new("No priority rules configured.")
                                .small()
                                .weak()
                                .italics(),
                        );
                    } else {
                        changed |= edit_rules_list(ui, prof.mode, &mut prof.rules);
                    }
                });

                ui.add_space(6.0);

                // Skill Guards section
                theme::card(ui, "", |ui| {
                    ui.horizontal(|ui| {
                        card_title_with_bar(ui, "Skill Guards (Block Skill When)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::primary_button(ui, "+ Add Guard", [84.0, 20.0]).clicked() {
                                prof.guards.push(SmartGuard {
                                    skill_idx: 1,
                                    match_any: false,
                                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 50)],
                                });
                                changed = true;
                            }
                        });
                    });
                    ui.add_space(4.0);

                    if prof.guards.is_empty() {
                        ui.label(
                            RichText::new("No safety guards configured.")
                                .small()
                                .weak()
                                .italics(),
                        );
                    } else {
                        changed |= edit_guards_list(ui, &mut prof.guards);
                    }
                });
            });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let save_label = if self.dirty || changed {
                "Save *"
            } else {
                "Save"
            };
            if theme::primary_button(ui, save_label, [84.0, 22.0]).clicked() {
                save_clicked = true;
            }
            if has_default
                && ui
                    .button("Reset Class")
                    .on_hover_text("Reset this class to built-in preset")
                    .clicked()
            {
                reset_this_class = true;
            }
            if !self.status.is_empty() {
                ui.label(RichText::new(&self.status).small().weak());
            }
        });

        if changed {
            self.dirty = true;
        }
        if reset_this_class {
            let defaults = default_class_profiles();
            if let Some(def) = find_matching_profile(&defaults, &prof_name).cloned() {
                self.profiles[self.selected_idx] = def;
                self.last_selected_for_buf = None;
                self.dirty = true;
                self.status = format!("Reset `{prof_name}` (click Save to apply).");
            }
        }
        if save_clicked {
            match self.bot.smart_combat_store.save_profiles(self.profiles.clone()) {
                Ok(()) => {
                    self.dirty = false;
                    self.bot.smart_combat.lock().reset();
                    self.status = "Saved & applied.".into();
                }
                Err(e) => self.status = format!("Save error: {e}"),
            }
        }
    }
}

fn card_title_with_bar(ui: &mut Ui, title: &str) {
    ui.spacing_mut().item_spacing.x = 6.0;
    let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(2.5, 11.0), egui::Sense::hover());
    ui.painter().rect_filled(
        bar_rect,
        egui::CornerRadius::same(1),
        theme::Palette::ACCENT_BRAND,
    );
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(theme::Palette::TEXT_TITLE),
    );
}

fn skill_combo(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    skill_idx: &mut usize,
) -> bool {
    let mut changed = false;
    let label = format!("Skill {}", (*skill_idx).min(MAX_SKILL_IDX) + 1);
    ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(72.0)
        .show_ui(ui, |ui| {
            for idx in 0..=MAX_SKILL_IDX {
                if ui
                    .selectable_value(skill_idx, idx, format!("Skill {}", idx + 1))
                    .changed()
                {
                    changed = true;
                }
            }
        });
    changed
}

fn logic_combo(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    match_any: &mut bool,
) -> bool {
    let mut changed = false;
    let label = if *match_any { "Any (OR)" } else { "All (AND)" };
    ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(82.0)
        .show_ui(ui, |ui| {
            changed |= ui.selectable_value(match_any, false, "All (AND)").changed();
            changed |= ui.selectable_value(match_any, true, "Any (OR)").changed();
        });
    changed
}

fn edit_rules_list(ui: &mut Ui, mode: RotationMode, rules: &mut Vec<SmartRule>) -> bool {
    let mut changed = false;
    let mut move_up: Option<usize> = None;
    let mut move_down: Option<usize> = None;
    let mut remove_idx: Option<usize> = None;
    let total = rules.len();

    for (idx, rule) in rules.iter_mut().enumerate() {
        egui::Frame::new()
            .fill(theme::Palette::BG_INPUT)
            .stroke(egui::Stroke::new(1.0, theme::Palette::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("#{}", idx + 1)).small().strong());
                    changed |= skill_combo(ui, ("sc_rule_skill", idx), &mut rule.skill_idx);
                    changed |= logic_combo(ui, ("sc_rule_logic", idx), &mut rule.match_any);
                    if mode == RotationMode::Priority {
                        changed |=
                            theme::checkbox(ui, &mut rule.stop_if_unready, "Wait").changed();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("x").on_hover_text("Delete rule").clicked() {
                            remove_idx = Some(idx);
                        }
                        if idx + 1 < total
                            && ui.small_button("v").on_hover_text("Move down").clicked()
                        {
                            move_down = Some(idx);
                        }
                        if idx > 0 && ui.small_button("^").on_hover_text("Move up").clicked() {
                            move_up = Some(idx);
                        }
                        if ui.small_button("+ Cond").clicked() {
                            rule.conditions.push(SmartCondition::default());
                            changed = true;
                        }
                    });
                });

                changed |= edit_counter_action(ui, idx, &mut rule.counter_action);
                changed |= edit_conditions_list(ui, ("sc_rule_conds", idx), &mut rule.conditions);
            });
        ui.add_space(3.0);
    }

    if let Some(i) = remove_idx {
        rules.remove(i);
        changed = true;
    } else if let Some(i) = move_up
        && i > 0
    {
        rules.swap(i, i - 1);
        changed = true;
    } else if let Some(i) = move_down
        && i + 1 < rules.len()
    {
        rules.swap(i, i + 1);
        changed = true;
    }

    changed
}

fn edit_counter_action(ui: &mut Ui, rule_idx: usize, action: &mut CounterAction) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Counter").small().weak());
        let kind_label = match action {
            CounterAction::None => "None",
            CounterAction::Increment { .. } => "Increment",
            CounterAction::Set { .. } => "Set",
        };
        ComboBox::from_id_salt(("sc_counter_kind", rule_idx))
            .selected_text(kind_label)
            .width(86.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(matches!(action, CounterAction::None), "None")
                    .clicked()
                {
                    *action = CounterAction::None;
                    changed = true;
                }
                if ui
                    .selectable_label(
                        matches!(action, CounterAction::Increment { .. }),
                        "Increment",
                    )
                    .clicked()
                {
                    *action = CounterAction::Increment {
                        name: "stack".into(),
                        delta: 1,
                    };
                    changed = true;
                }
                if ui
                    .selectable_label(matches!(action, CounterAction::Set { .. }), "Set")
                    .clicked()
                {
                    *action = CounterAction::Set {
                        name: "stack".into(),
                        value: 0,
                    };
                    changed = true;
                }
            });

        match action {
            CounterAction::None => {}
            CounterAction::Increment { name, delta } => {
                changed |= ui
                    .add(
                        TextEdit::singleline(name)
                            .hint_text("Counter name")
                            .desired_width(100.0),
                    )
                    .changed();
                changed |= ui.add(DragValue::new(delta).speed(1)).changed();
            }
            CounterAction::Set { name, value } => {
                changed |= ui
                    .add(
                        TextEdit::singleline(name)
                            .hint_text("Counter name")
                            .desired_width(100.0),
                    )
                    .changed();
                changed |= ui.add(DragValue::new(value).speed(1)).changed();
            }
        }
    });
    changed
}

fn edit_guards_list(ui: &mut Ui, guards: &mut Vec<SmartGuard>) -> bool {
    let mut changed = false;
    let mut remove_idx: Option<usize> = None;

    for (idx, guard) in guards.iter_mut().enumerate() {
        egui::Frame::new()
            .fill(theme::Palette::BG_INPUT)
            .stroke(egui::Stroke::new(1.0, theme::Palette::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Block").small().strong());
                    changed |= skill_combo(ui, ("sc_guard_skill", idx), &mut guard.skill_idx);
                    changed |= logic_combo(ui, ("sc_guard_logic", idx), &mut guard.match_any);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("x").on_hover_text("Delete guard").clicked() {
                            remove_idx = Some(idx);
                        }
                        if ui.small_button("+ Cond").clicked() {
                            guard.conditions.push(SmartCondition::default());
                            changed = true;
                        }
                    });
                });

                changed |= edit_conditions_list(ui, ("sc_guard_conds", idx), &mut guard.conditions);
            });
        ui.add_space(3.0);
    }

    if let Some(i) = remove_idx {
        guards.remove(i);
        changed = true;
    }
    changed
}

fn edit_conditions_list(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    conditions: &mut Vec<SmartCondition>,
) -> bool {
    let mut changed = false;
    let mut remove_cond: Option<usize> = None;

    if conditions.is_empty() {
        ui.label(
            RichText::new("Always matches (no conditions).")
                .small()
                .weak()
                .italics(),
        );
        return false;
    }

    for (c_idx, cond) in conditions.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ComboBox::from_id_salt((id_salt, "kind", c_idx))
                .selected_text(cond.kind.label())
                .width(105.0)
                .show_ui(ui, |ui| {
                    for &k in ConditionKind::ALL {
                        changed |= ui
                            .selectable_value(&mut cond.kind, k, k.label())
                            .changed();
                    }
                });

            if cond.kind.uses_key() {
                let hint = if cond.kind == ConditionKind::Counter {
                    "Counter"
                } else {
                    "Aura name"
                };
                changed |= ui
                    .add(
                        TextEdit::singleline(&mut cond.key)
                            .hint_text(hint)
                            .desired_width(115.0),
                    )
                    .changed();
            }

            ComboBox::from_id_salt((id_salt, "op", c_idx))
                .selected_text(cond.op.label())
                .width(44.0)
                .show_ui(ui, |ui| {
                    for &op in CompareOp::ALL {
                        changed |= ui
                            .selectable_value(&mut cond.op, op, op.label())
                            .changed();
                    }
                });

            if cond.kind == ConditionKind::SkillReady {
                let max_skill = MAX_SKILL_IDX as i32 + 1;
                cond.value = cond.value.clamp(1, max_skill);
                changed |= ui
                    .add(DragValue::new(&mut cond.value).range(1..=max_skill))
                    .changed();
            } else {
                changed |= ui.add(DragValue::new(&mut cond.value).speed(1)).changed();
            }

            if ui.small_button("x").on_hover_text("Remove condition").clicked() {
                remove_cond = Some(c_idx);
            }
        });
    }

    if let Some(i) = remove_cond {
        conditions.remove(i);
        changed = true;
    }
    changed
}
