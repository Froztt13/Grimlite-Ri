//! Customizable class-aware Smart Combat configuration, presets, and rule evaluator.
//!
//! Replaces hardcoded class `match` blocks with a single JSON-serializable rule schema
//! (`SmartClassProfile`) persisted to `<app_data_dir>/smart_combat.json`, while preserving
//! full parity with the built-in class combos (CSH, Arcana Invoker, VHL, HBV, etc.).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use parking_lot::RwLock;

/// Maximum 0-based skill slot index supported by Smart Combat (`0..=5` for Skills 1-6).
pub const MAX_SKILL_IDX: usize = 5;

/// Live combat snapshot returned in a single JSON call from Flash (`getCombatState`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatState {
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub hp: i32,
    #[serde(default = "default_max_hp")]
    pub max_hp: i32,
    #[serde(default)]
    pub mp: i32,
    #[serde(default)]
    pub has_target: bool,
    #[serde(default)]
    pub counter_attack: bool,
    #[serde(default)]
    pub ready: Vec<bool>,
    #[serde(default)]
    pub self_auras: HashMap<String, i32>,
    #[serde(default)]
    pub target_auras: HashMap<String, i32>,
}

fn default_max_hp() -> i32 {
    1
}

pub fn normalize_aura_key(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

impl CombatState {
    pub fn hp_pct(&self) -> i32 {
        let max_hp = self.max_hp.max(1) as f64;
        ((self.hp as f64 / max_hp) * 100.0) as i32
    }

    pub fn self_aura(&self, name: &str) -> i32 {
        let key = normalize_aura_key(name);
        self.self_auras.get(&key).copied().unwrap_or(0)
    }

    pub fn target_aura(&self, name: &str) -> i32 {
        if !self.has_target {
            return 0;
        }
        let key = normalize_aura_key(name);
        self.target_auras.get(&key).copied().unwrap_or(0)
    }

    pub fn normalized_class(&self) -> String {
        self.class_name.trim().to_ascii_lowercase()
    }

    pub fn is_skill_ready(&self, skill_idx: usize) -> bool {
        self.ready.get(skill_idx).copied().unwrap_or(false)
    }

    /// Evaluates class-specific HP/MP/aura safety guards against the built-in default presets.
    pub fn can_use_skill(&self, skill_idx: usize) -> bool {
        let defaults = default_class_profiles();
        let profile = find_matching_profile(&defaults, &self.class_name);
        is_skill_allowed_by_profile(self, &HashMap::new(), profile, skill_idx)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompareOp {
    Lt,
    Le,
    Eq,
    #[default]
    Ge,
    Gt,
}

impl CompareOp {
    pub const ALL: &[Self] = &[Self::Lt, Self::Le, Self::Eq, Self::Ge, Self::Gt];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Eq => "==",
            Self::Ge => ">=",
            Self::Gt => ">",
        }
    }

    pub fn eval(self, lhs: i32, rhs: i32) -> bool {
        match self {
            Self::Lt => lhs < rhs,
            Self::Le => lhs <= rhs,
            Self::Eq => lhs == rhs,
            Self::Ge => lhs >= rhs,
            Self::Gt => lhs > rhs,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionKind {
    #[default]
    HpPct,
    Mp,
    SelfAura,
    TargetAura,
    Counter,
    SkillReady,
}

impl ConditionKind {
    pub const ALL: &[Self] = &[
        Self::HpPct,
        Self::Mp,
        Self::SelfAura,
        Self::TargetAura,
        Self::Counter,
        Self::SkillReady,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::HpPct => "HP %",
            Self::Mp => "MP",
            Self::SelfAura => "Self Aura",
            Self::TargetAura => "Target Aura",
            Self::Counter => "Counter",
            Self::SkillReady => "Skill Ready (1-6)",
        }
    }

    pub fn uses_key(self) -> bool {
        matches!(self, Self::SelfAura | Self::TargetAura | Self::Counter)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartCondition {
    pub kind: ConditionKind,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub op: CompareOp,
    #[serde(default)]
    pub value: i32,
}

impl SmartCondition {
    pub fn hp(op: CompareOp, value: i32) -> Self {
        Self {
            kind: ConditionKind::HpPct,
            key: String::new(),
            op,
            value,
        }
    }

    pub fn mp(op: CompareOp, value: i32) -> Self {
        Self {
            kind: ConditionKind::Mp,
            key: String::new(),
            op,
            value,
        }
    }

    pub fn self_aura(name: &str, op: CompareOp, value: i32) -> Self {
        Self {
            kind: ConditionKind::SelfAura,
            key: name.to_string(),
            op,
            value,
        }
    }

    pub fn target_aura(name: &str, op: CompareOp, value: i32) -> Self {
        Self {
            kind: ConditionKind::TargetAura,
            key: name.to_string(),
            op,
            value,
        }
    }

    pub fn counter(name: &str, op: CompareOp, value: i32) -> Self {
        Self {
            kind: ConditionKind::Counter,
            key: name.to_string(),
            op,
            value,
        }
    }

    pub fn eval(&self, state: &CombatState, counters: &HashMap<String, i32>) -> bool {
        let lhs = match self.kind {
            ConditionKind::HpPct => state.hp_pct(),
            ConditionKind::Mp => state.mp,
            ConditionKind::SelfAura => state.self_aura(&self.key),
            ConditionKind::TargetAura => state.target_aura(&self.key),
            ConditionKind::Counter => counters.get(&normalize_counter_key(&self.key)).copied().unwrap_or(0),
            ConditionKind::SkillReady => {
                let idx = self.value.saturating_sub(1) as usize;
                let ready = i32::from(state.is_skill_ready(idx));
                return self.op.eval(ready, 1);
            }
        };
        self.op.eval(lhs, self.value)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CounterAction {
    #[default]
    None,
    Increment {
        name: String,
        delta: i32,
    },
    Set {
        name: String,
        value: i32,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RotationMode {
    #[default]
    Rotating,
    Priority,
}

impl RotationMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rotating => "Rotating",
            Self::Priority => "Priority",
        }
    }
}

/// Priority rule: when conditions match, attempt to cast `skill_idx` (`0..=5`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartRule {
    pub skill_idx: usize,
    #[serde(default)]
    pub match_any: bool,
    #[serde(default)]
    pub conditions: Vec<SmartCondition>,
    #[serde(default)]
    pub stop_if_unready: bool,
    #[serde(default)]
    pub counter_action: CounterAction,
}

/// Safety guard: blocks `skill_idx` (`0..=5`) whenever its conditions evaluate to `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartGuard {
    pub skill_idx: usize,
    #[serde(default)]
    pub match_any: bool,
    #[serde(default)]
    pub conditions: Vec<SmartCondition>,
}

/// Customizable combat profile for one class (and optional aliases).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartClassProfile {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub mode: RotationMode,
    #[serde(default)]
    pub rules: Vec<SmartRule>,
    #[serde(default)]
    pub guards: Vec<SmartGuard>,
}

impl SmartClassProfile {
    pub fn matches_class(&self, class_name: &str) -> bool {
        let needle = class_name.trim();
        if needle.is_empty() {
            return false;
        }
        self.name.trim().eq_ignore_ascii_case(needle)
            || self
                .aliases
                .iter()
                .any(|a| a.trim().eq_ignore_ascii_case(needle))
    }
}

fn normalize_counter_key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

fn eval_conditions(
    state: &CombatState,
    counters: &HashMap<String, i32>,
    match_any: bool,
    conditions: &[SmartCondition],
) -> bool {
    if conditions.is_empty() {
        return true;
    }
    if match_any {
        conditions.iter().any(|c| c.eval(state, counters))
    } else {
        conditions.iter().all(|c| c.eval(state, counters))
    }
}

fn is_skill_allowed_by_profile(
    state: &CombatState,
    counters: &HashMap<String, i32>,
    profile: Option<&SmartClassProfile>,
    skill_idx: usize,
) -> bool {
    let Some(prof) = profile else {
        return true;
    };
    !prof
        .guards
        .iter()
        .filter(|g| g.skill_idx == skill_idx)
        .any(|g| eval_conditions(state, counters, g.match_any, &g.conditions))
}

fn is_castable_with_profile(
    state: &CombatState,
    counters: &HashMap<String, i32>,
    profile: Option<&SmartClassProfile>,
    skill_idx: usize,
) -> bool {
    state.is_skill_ready(skill_idx)
        && is_skill_allowed_by_profile(state, counters, profile, skill_idx)
}

fn apply_counter_action(counters: &mut HashMap<String, i32>, action: &CounterAction) {
    match action {
        CounterAction::None => {}
        CounterAction::Increment { name, delta } => {
            let key = normalize_counter_key(name);
            if !key.is_empty() {
                let entry = counters.entry(key).or_insert(0);
                *entry = entry.saturating_add(*delta);
            }
        }
        CounterAction::Set { name, value } => {
            let key = normalize_counter_key(name);
            if !key.is_empty() {
                counters.insert(key, *value);
            }
        }
    }
}

pub fn find_matching_profile<'a>(
    profiles: &'a [SmartClassProfile],
    class_name: &str,
) -> Option<&'a SmartClassProfile> {
    profiles.iter().find(|p| p.matches_class(class_name))
}

/// Persistent per-bot smart class combo state.
#[derive(Clone, Debug, Default)]
pub struct SmartCombatState {
    pub skill_index: usize,
    pub counters: HashMap<String, i32>,
    pub last_class: String,
    pub last_class_raw: String,
}

impl SmartCombatState {
    pub fn reset(&mut self) {
        self.skill_index = 0;
        self.counters.clear();
        self.last_class.clear();
    }

    pub fn counter(&self, name: &str) -> i32 {
        self.counters
            .get(&normalize_counter_key(name))
            .copied()
            .unwrap_or(0)
    }

    /// Evaluates using the built-in default presets (convenient for tests/headless fallback).
    pub fn choose_skill(&mut self, state: &CombatState) -> Option<usize> {
        let defaults = default_class_profiles();
        let profile = find_matching_profile(&defaults, &state.class_name);
        self.choose_skill_with(state, profile)
    }

    /// Picks the next skill index (`0..=5`) using an optional customizable `SmartClassProfile`.
    pub fn choose_skill_with(
        &mut self,
        state: &CombatState,
        profile: Option<&SmartClassProfile>,
    ) -> Option<usize> {
        if !state.has_target || state.counter_attack {
            return None;
        }

        if !state.class_name.trim().is_empty() {
            self.last_class_raw = state.class_name.trim().to_string();
        }
        let profile_key = profile
            .map(|p| p.name.trim().to_ascii_lowercase())
            .unwrap_or_else(|| state.normalized_class());
        if !profile_key.is_empty() && profile_key != self.last_class {
            self.last_class = profile_key;
            self.skill_index = 0;
            self.counters.clear();
        }

        match profile {
            Some(prof) if prof.mode == RotationMode::Priority => {
                for rule in &prof.rules {
                    if eval_conditions(state, &self.counters, rule.match_any, &rule.conditions) {
                        if is_castable_with_profile(state, &self.counters, profile, rule.skill_idx)
                        {
                            apply_counter_action(&mut self.counters, &rule.counter_action);
                            return Some(rule.skill_idx);
                        }
                        if rule.stop_if_unready {
                            return None;
                        }
                    }
                }
                None
            }
            Some(prof) => {
                for rule in &prof.rules {
                    if eval_conditions(state, &self.counters, rule.match_any, &rule.conditions)
                        && is_castable_with_profile(state, &self.counters, profile, rule.skill_idx)
                    {
                        apply_counter_action(&mut self.counters, &rule.counter_action);
                        return Some(rule.skill_idx);
                    }
                }
                self.choose_rotating(state, profile)
            }
            None => self.choose_rotating(state, None),
        }
    }

    fn choose_rotating(
        &mut self,
        state: &CombatState,
        profile: Option<&SmartClassProfile>,
    ) -> Option<usize> {
        for i in 0..5 {
            let idx = (self.skill_index + i) % 5;
            if is_castable_with_profile(state, &self.counters, profile, idx) {
                self.skill_index = (idx + 1) % 5;
                return Some(idx);
            }
        }
        None
    }
}

/// Persistent thread-safe store for user-customizable Smart Combat profiles.
pub struct SmartCombatStore {
    profiles: RwLock<Vec<SmartClassProfile>>,
}

impl Default for SmartCombatStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SmartCombatStore {
    pub fn new() -> Self {
        let loaded = load_profiles_from_disk().unwrap_or_else(default_class_profiles);
        Self {
            profiles: RwLock::new(loaded),
        }
    }

    pub fn from_profiles(profiles: Vec<SmartClassProfile>) -> Self {
        Self {
            profiles: RwLock::new(profiles),
        }
    }

    pub fn profiles(&self) -> Vec<SmartClassProfile> {
        self.profiles.read().clone()
    }

    pub fn find_profile(&self, class_name: &str) -> Option<SmartClassProfile> {
        let guard = self.profiles.read();
        find_matching_profile(&guard, class_name).cloned()
    }

    pub fn save_profiles(&self, profiles: Vec<SmartClassProfile>) -> Result<(), String> {
        save_profiles_to_disk(&profiles)?;
        *self.profiles.write() = profiles;
        Ok(())
    }

    pub fn reset_defaults(&self) -> Result<Vec<SmartClassProfile>, String> {
        let defaults = default_class_profiles();
        self.save_profiles(defaults.clone())?;
        Ok(defaults)
    }
}

pub fn smart_combat_config_path() -> PathBuf {
    crate::options::app_data_dir().join("smart_combat.json")
}

fn load_profiles_from_disk() -> Option<Vec<SmartClassProfile>> {
    let raw = std::fs::read_to_string(smart_combat_config_path()).ok()?;
    let profiles: Vec<SmartClassProfile> = serde_json::from_str(&raw).ok()?;
    if profiles.is_empty() {
        return None;
    }
    Some(profiles)
}

fn save_profiles_to_disk(profiles: &[SmartClassProfile]) -> Result<(), String> {
    let path = smart_combat_config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create dir error: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(profiles).map_err(|e| format!("serialize error: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("write error: {e}"))
}

/// Canonical Single Source of Truth for all built-in Smart Combat class profiles.
pub fn default_class_profiles() -> Vec<SmartClassProfile> {
    vec![
        SmartClassProfile {
            name: "Chrono ShadowSlayer".into(),
            aliases: vec!["Chrono ShadowHunter".into()],
            mode: RotationMode::Priority,
            rules: vec![
                SmartRule {
                    skill_idx: 4,
                    match_any: false,
                    conditions: vec![SmartCondition::counter("rift", CompareOp::Ge, 4)],
                    stop_if_unready: true,
                    counter_action: CounterAction::Set {
                        name: "rift".into(),
                        value: 0,
                    },
                },
                SmartRule {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![SmartCondition::self_aura("Rounds Empty", CompareOp::Gt, 0)],
                    stop_if_unready: true,
                    counter_action: CounterAction::None,
                },
                SmartRule {
                    skill_idx: 2,
                    match_any: false,
                    conditions: vec![SmartCondition::self_aura("Temporal Rift", CompareOp::Lt, 1)],
                    stop_if_unready: true,
                    counter_action: CounterAction::None,
                },
                SmartRule {
                    skill_idx: 3,
                    match_any: false,
                    conditions: vec![],
                    stop_if_unready: false,
                    counter_action: CounterAction::Increment {
                        name: "rift".into(),
                        delta: 1,
                    },
                },
            ],
            guards: vec![],
        },
        SmartClassProfile {
            name: "Arcana Invoker".into(),
            aliases: vec![],
            mode: RotationMode::Priority,
            rules: vec![
                SmartRule {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![
                        SmartCondition::self_aura("XXI - The World", CompareOp::Le, 0),
                        SmartCondition::self_aura("0 - The Fool", CompareOp::Le, 0),
                    ],
                    stop_if_unready: false,
                    counter_action: CounterAction::None,
                },
                SmartRule {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![
                        SmartCondition::self_aura("XXI - The World", CompareOp::Le, 0),
                        SmartCondition::self_aura("XX - Judgement", CompareOp::Gt, 0),
                    ],
                    stop_if_unready: false,
                    counter_action: CounterAction::None,
                },
                SmartRule {
                    skill_idx: 2,
                    match_any: false,
                    conditions: vec![],
                    stop_if_unready: false,
                    counter_action: CounterAction::None,
                },
                SmartRule {
                    skill_idx: 4,
                    match_any: false,
                    conditions: vec![],
                    stop_if_unready: false,
                    counter_action: CounterAction::None,
                },
                SmartRule {
                    skill_idx: 3,
                    match_any: true,
                    conditions: vec![
                        SmartCondition::self_aura("XX - Judgement", CompareOp::Gt, 0),
                        SmartCondition::mp(CompareOp::Gt, 50),
                    ],
                    stop_if_unready: false,
                    counter_action: CounterAction::None,
                },
                SmartRule {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![SmartCondition::self_aura(
                        "End of The World",
                        CompareOp::Gt,
                        10,
                    )],
                    stop_if_unready: false,
                    counter_action: CounterAction::None,
                },
            ],
            guards: vec![],
        },
        SmartClassProfile {
            name: "Void Highlord".into(),
            aliases: vec![],
            mode: RotationMode::Rotating,
            rules: vec![],
            guards: vec![
                SmartGuard {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 60)],
                },
                SmartGuard {
                    skill_idx: 3,
                    match_any: false,
                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 60)],
                },
            ],
        },
        SmartClassProfile {
            name: "Scarlet Sorceress".into(),
            aliases: vec![],
            mode: RotationMode::Rotating,
            rules: vec![],
            guards: vec![
                SmartGuard {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 50)],
                },
                SmartGuard {
                    skill_idx: 4,
                    match_any: false,
                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 50)],
                },
            ],
        },
        SmartClassProfile {
            name: "Dragon of Time".into(),
            aliases: vec![],
            mode: RotationMode::Rotating,
            rules: vec![],
            guards: vec![
                SmartGuard {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 50)],
                },
                SmartGuard {
                    skill_idx: 3,
                    match_any: false,
                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 50)],
                },
            ],
        },
        SmartClassProfile {
            name: "Lich".into(),
            aliases: vec![],
            mode: RotationMode::Rotating,
            rules: vec![],
            guards: vec![
                SmartGuard {
                    skill_idx: 4,
                    match_any: false,
                    conditions: vec![SmartCondition::hp(CompareOp::Lt, 70)],
                },
                SmartGuard {
                    skill_idx: 3,
                    match_any: false,
                    conditions: vec![SmartCondition::mp(CompareOp::Gt, 40)],
                },
            ],
        },
        SmartClassProfile {
            name: "ArchPaladin".into(),
            aliases: vec![],
            mode: RotationMode::Rotating,
            rules: vec![],
            guards: vec![SmartGuard {
                skill_idx: 2,
                match_any: false,
                conditions: vec![SmartCondition::hp(CompareOp::Gt, 60)],
            }],
        },
        SmartClassProfile {
            name: "Hollowborn Vindicator".into(),
            aliases: vec![],
            mode: RotationMode::Rotating,
            rules: vec![],
            guards: vec![
                SmartGuard {
                    skill_idx: 1,
                    match_any: false,
                    conditions: vec![SmartCondition::self_aura("Safeguard", CompareOp::Le, 0)],
                },
                SmartGuard {
                    skill_idx: 3,
                    match_any: false,
                    conditions: vec![SmartCondition::self_aura("Safeguard", CompareOp::Le, 0)],
                },
                SmartGuard {
                    skill_idx: 2,
                    match_any: true,
                    conditions: vec![
                        SmartCondition::self_aura("Safeguard", CompareOp::Gt, 0),
                        SmartCondition::self_aura("Decay", CompareOp::Le, 0),
                    ],
                },
                SmartGuard {
                    skill_idx: 4,
                    match_any: true,
                    conditions: vec![
                        SmartCondition::self_aura("Safeguard", CompareOp::Gt, 0),
                        SmartCondition::self_aura("Decay", CompareOp::Gt, 0),
                    ],
                },
            ],
        },
        SmartClassProfile {
            name: "King's Echo".into(),
            aliases: vec!["Kings Echo".into()],
            mode: RotationMode::Rotating,
            rules: vec![],
            guards: vec![SmartGuard {
                skill_idx: 3,
                match_any: false,
                conditions: vec![SmartCondition::self_aura(
                    "Waiting For Corvak",
                    CompareOp::Gt,
                    0,
                )],
            }],
        },
        SmartClassProfile {
            name: "Master Ranger".into(),
            aliases: vec!["Ranger".into()],
            mode: RotationMode::Rotating,
            rules: vec![SmartRule {
                skill_idx: 3,
                match_any: true,
                conditions: vec![
                    SmartCondition::self_aura("Marks", CompareOp::Ge, 6),
                    SmartCondition::target_aura("Marks", CompareOp::Ge, 6),
                ],
                stop_if_unready: false,
                counter_action: CounterAction::None,
            }],
            guards: vec![
                SmartGuard {
                    skill_idx: 3,
                    match_any: false,
                    conditions: vec![
                        SmartCondition::self_aura("Marks", CompareOp::Lt, 6),
                        SmartCondition::target_aura("Marks", CompareOp::Lt, 6),
                    ],
                },
                SmartGuard {
                    skill_idx: 4,
                    match_any: false,
                    conditions: vec![SmartCondition::self_aura("Vampiric Shot", CompareOp::Gt, 0)],
                },
            ],
        },
        SmartClassProfile {
            name: "Kathool Adept".into(),
            aliases: vec![],
            mode: RotationMode::Rotating,
            rules: vec![SmartRule {
                skill_idx: 3,
                match_any: false,
                conditions: vec![SmartCondition::self_aura("Feeding", CompareOp::Ge, 5)],
                stop_if_unready: false,
                counter_action: CounterAction::None,
            }],
            guards: vec![SmartGuard {
                skill_idx: 3,
                match_any: false,
                conditions: vec![SmartCondition::self_aura("Feeding", CompareOp::Lt, 5)],
            }],
        },
    ]
}
