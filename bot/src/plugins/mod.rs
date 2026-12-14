//! Cross-platform Lua 5.4 Plugin / Addons system (`mlua` vendored).
//!
//! Plugins are single `.lua` files placed in `Grimlite-Ri/plugins/` and run identically
//! on macOS, Windows, Linux, and Android without recompiling.
//!
//! Each loaded plugin runs on its own dedicated worker thread so `sleep()`, Flash calls,
//! and packet hooks never block the egui UI thread.

mod api;

use crate::Bot;
use crate::network::capture::{Interceptor, MessageInfo};
use mlua::{Function, Lua, Table, Value};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// Metadata declared by a Lua plugin via global `plugin = { ... }`.
#[derive(Clone, Debug)]
pub struct PluginMeta {
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub tick_ms: u64,
}

impl Default for PluginMeta {
    fn default() -> Self {
        Self {
            name: "Unnamed Plugin".to_string(),
            author: "Unknown".to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
            tick_ms: 500,
        }
    }
}

/// Dynamic widget value stored in a plugin's UI state.
#[derive(Clone, Debug, PartialEq)]
pub enum UiValue {
    Text(String),
    Bool(bool),
    Number(f64),
}

/// Declarative UI node returned by a plugin's `function ui()`.
#[derive(Clone, Debug)]
pub enum UiNode {
    Card {
        title: String,
        items: Vec<UiNode>,
    },
    Row {
        items: Vec<UiNode>,
    },
    List {
        id: String,
        height: Option<f32>,
        on_reorder: Option<String>,
        items: Vec<UiNode>,
    },
    Label {
        text: String,
        muted: bool,
        strong: bool,
        color: Option<[u8; 3]>,
    },
    Input {
        id: String,
        hint: String,
        width: Option<f32>,
    },
    Checkbox {
        id: String,
        label: String,
        on_change: Option<String>,
    },
    Toggle {
        id: String,
        label_off: String,
        label_on: String,
        on_change: Option<String>,
        full_width: bool,
    },
    Segmented {
        id: String,
        options: Vec<String>,
        bool_mode: bool,
        on_change: Option<String>,
        width: Option<f32>,
    },
    Button {
        label: String,
        primary: bool,
        danger: bool,
        on_click: String,
        width: Option<f32>,
    },
    Slider {
        id: String,
        label: String,
        min: f64,
        max: f64,
        on_change: Option<String>,
    },
    Separator,
}

/// Thread-safe UI state shared between a plugin's Lua worker thread and the egui renderer.
#[derive(Clone, Debug, Default)]
pub(super) struct PluginSharedState {
    pub meta: PluginMeta,
    pub nodes: Vec<UiNode>,
    pub values: HashMap<String, UiValue>,
    pub has_ui: bool,
    pub last_error: Option<String>,
}

/// Read-only snapshot rendered by `egui_ui` for each open plugin window.
#[derive(Clone, Debug)]
pub struct PluginUiSnapshot {
    pub meta: PluginMeta,
    pub nodes: Vec<UiNode>,
    pub values: HashMap<String, UiValue>,
    pub has_ui: bool,
    pub last_error: Option<String>,
}

/// Entry shown in the Plugin Manager list.
#[derive(Clone, Debug)]
pub struct PluginListEntry {
    pub id: String,
    pub path: PathBuf,
    pub meta: PluginMeta,
    pub loaded: bool,
    pub window_open: bool,
    pub has_ui: bool,
    pub last_error: Option<String>,
}

enum PluginMsg {
    Click {
        callback: String,
    },
    Reorder {
        callback: String,
        from_index: usize,
        to_index: usize,
    },
    Change {
        id: String,
        value: UiValue,
        callback: Option<String>,
    },
    Packet {
        direction: &'static str,
        raw: String,
    },
    Stop,
}

struct LoadedPlugin {
    path: PathBuf,
    tx: mpsc::Sender<PluginMsg>,
    alive: Arc<AtomicBool>,
    has_packet_hook: Arc<AtomicBool>,
    shared: Arc<RwLock<PluginSharedState>>,
    window_open: bool,
}

const DEFAULT_PLUGINS: &[(&str, &str)] = &[
    (
        "silencer.lua",
        include_str!("../../../plugins/examples/silencer.lua"),
    ),
    (
        "message_taunter.lua",
        include_str!("../../../plugins/examples/message_taunter.lua"),
    ),
];

/// Manages all discovered & loaded Lua plugins for a single `Bot` tab.
#[derive(Default)]
pub struct PluginManager {
    loaded: RwLock<HashMap<String, LoadedPlugin>>,
}

impl PluginManager {
    /// Cross-platform directory where `.lua` plugin files live (`<app_data_dir>/plugins`).
    pub fn plugins_dir() -> PathBuf {
        let dir = crate::options::app_data_dir().join("plugins");
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// Persistent JSON storage path for a plugin (`<app_data_dir>/plugins/data/<id>.json`).
    pub fn plugin_storage_path(id: &str) -> PathBuf {
        let safe_id: String = id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let file_stem = if safe_id.is_empty() {
            "plugin"
        } else {
            safe_id.as_str()
        };
        Self::plugins_dir()
            .join("data")
            .join(format!("{file_stem}.json"))
    }

    /// Seeds built-in default plugins (`silencer.lua`, `message_taunter.lua`) once.
    /// Tracks seeded filenames in `.seeded_defaults` so user-removed plugins are not re-added.
    pub fn seed_default_plugins() {
        let dir = Self::plugins_dir();
        let sentinel = dir.join(".seeded_defaults");
        let existing = std::fs::read_to_string(&sentinel).unwrap_or_default();
        let mut seeded: Vec<String> = existing
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| {
                if l == "1" {
                    "silencer.lua".to_string()
                } else {
                    l.to_string()
                }
            })
            .collect();

        let mut changed = false;
        for &(name, contents) in DEFAULT_PLUGINS {
            if seeded.iter().any(|s| s == name) {
                continue;
            }
            let path = dir.join(name);
            if !path.exists() {
                let _ = std::fs::write(&path, contents);
            }
            seeded.push(name.to_string());
            changed = true;
        }

        if changed {
            let _ = std::fs::write(&sentinel, format!("{}\n", seeded.join("\n")));
        }
    }

    /// Seeds defaults on first run and auto-loads every `.lua` plugin in `plugins/`
    /// (with their windows initially closed so they are ready under the `Plugins` menu).
    pub fn load_all_installed(&self, bot: Arc<Bot>) {
        Self::seed_default_plugins();
        let dir = Self::plugins_dir();
        let Ok(read) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("lua"))
            .collect();
        paths.sort();

        for path in paths {
            match self.load_plugin_with_window(bot.clone(), path.clone(), false) {
                Ok(_) => {}
                Err(err) => {
                    bot.logs.push_debug(format!(
                        "[Plugins] Auto-load failed for {}: {err}",
                        path.display()
                    ));
                }
            }
        }
    }

    /// Returns a sorted list of all `.lua` files in `plugins/` combined with live loaded state.
    pub fn list_entries(&self) -> Vec<PluginListEntry> {
        let dir = Self::plugins_dir();
        let mut by_id: HashMap<String, PluginListEntry> = HashMap::new();

        if let Ok(read) = std::fs::read_dir(&dir) {
            for entry in read.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("lua")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                {
                    let id = stem.to_string();
                    let meta = quick_probe_meta(&path, &id);
                    by_id.insert(
                        id.clone(),
                        PluginListEntry {
                            id,
                            path,
                            meta,
                            loaded: false,
                            window_open: false,
                            has_ui: false,
                            last_error: None,
                        },
                    );
                }
            }
        }

        let loaded = self.loaded.read();
        for (id, plug) in loaded.iter() {
            let st = plug.shared.read();
            by_id.insert(
                id.clone(),
                PluginListEntry {
                    id: id.clone(),
                    path: plug.path.clone(),
                    meta: st.meta.clone(),
                    loaded: true,
                    window_open: plug.window_open,
                    has_ui: st.has_ui,
                    last_error: st.last_error.clone(),
                },
            );
        }

        let mut list: Vec<PluginListEntry> = by_id.into_values().collect();
        list.sort_by(|a, b| a.id.to_lowercase().cmp(&b.id.to_lowercase()));
        list
    }

    /// Loads (or reloads) a `.lua` plugin file onto its own worker thread and opens its UI window.
    pub fn load_plugin(&self, bot: Arc<Bot>, path: PathBuf) -> Result<String, String> {
        self.load_plugin_with_window(bot, path, true)
    }

    fn load_plugin_with_window(
        &self,
        bot: Arc<Bot>,
        path: PathBuf,
        open_window: bool,
    ) -> Result<String, String> {
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "Invalid plugin filename".to_string())?
            .to_string();

        // Unload existing instance first if already loaded.
        self.unload_plugin(&id);

        let source = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;

        // Probe metadata & initial UI synchronously so load errors surface immediately!
        let (init_meta, has_ui_fn, has_packet_fn) = {
            let probe = Lua::new();
            let dummy_alive = Arc::new(AtomicBool::new(true));
            let dummy_shared = Arc::new(RwLock::new(PluginSharedState::default()));
            api::register_api(
                &probe,
                bot.clone(),
                id.clone(),
                dummy_alive,
                dummy_shared,
                None,
            )
            .map_err(|e| format!("API init error: {e}"))?;
            probe
                .load(&source)
                .set_name(&id)
                .exec()
                .map_err(|e| format!("Lua syntax/load error: {e}"))?;
            let meta = parse_meta(&probe, &id);
            let has_ui = probe.globals().get::<Function>("ui").is_ok();
            let has_pkt = probe.globals().get::<Function>("on_packet").is_ok();
            (meta, has_ui, has_pkt)
        };

        let shared = Arc::new(RwLock::new(PluginSharedState {
            meta: init_meta.clone(),
            nodes: Vec::new(),
            values: HashMap::new(),
            has_ui: has_ui_fn,
            last_error: None,
        }));
        let alive = Arc::new(AtomicBool::new(true));
        let has_packet_hook = Arc::new(AtomicBool::new(has_packet_fn));
        let (tx, rx) = mpsc::channel::<PluginMsg>();

        let worker_shared = shared.clone();
        let worker_alive = alive.clone();
        let worker_id = id.clone();
        let worker_bot = bot.clone();

        thread::Builder::new()
            .name(format!("lua-plugin-{id}"))
            .spawn(move || {
                run_plugin_worker(
                    worker_id,
                    source,
                    worker_bot,
                    worker_alive,
                    worker_shared,
                    rx,
                );
            })
            .map_err(|e| format!("Failed to spawn plugin worker: {e}"))?;

        bot.logs.push_debug(format!(
            "[Plugins] Loaded '{}' v{} by {}",
            init_meta.name, init_meta.version, init_meta.author
        ));

        self.loaded.write().insert(
            id.clone(),
            LoadedPlugin {
                path,
                tx,
                alive,
                has_packet_hook,
                shared,
                window_open: open_window && has_ui_fn,
            },
        );

        Ok(id)
    }

    /// Copies an external `.lua` plugin into `<app_data_dir>/plugins/` and immediately loads it.
    /// Validates Lua syntax before copying so broken scripts are not installed into `plugins/`.
    pub fn install_and_load_plugin(
        &self,
        bot: Arc<Bot>,
        src_path: &Path,
    ) -> Result<String, String> {
        let ext_ok = src_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lua"));
        if !ext_ok {
            return Err("Only .lua plugin files are supported".to_string());
        }
        let file_name = src_path
            .file_name()
            .ok_or_else(|| "Invalid plugin file path".to_string())?;
        let id = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "Invalid plugin filename".to_string())?
            .to_string();

        let source = std::fs::read_to_string(src_path)
            .map_err(|e| format!("Failed to read {}: {e}", src_path.display()))?;

        // Validate Lua syntax before installing into plugins/
        {
            let probe = Lua::new();
            let dummy_alive = Arc::new(AtomicBool::new(true));
            let dummy_shared = Arc::new(RwLock::new(PluginSharedState::default()));
            api::register_api(
                &probe,
                bot.clone(),
                id.clone(),
                dummy_alive,
                dummy_shared,
                None,
            )
            .map_err(|e| format!("API init error: {e}"))?;
            probe
                .load(&source)
                .set_name(&id)
                .exec()
                .map_err(|e| format!("Lua syntax/load error: {e}"))?;
        }

        let dest = Self::plugins_dir().join(file_name);
        if dest != src_path {
            std::fs::copy(src_path, &dest)
                .map_err(|e| format!("Failed to copy plugin to {}: {e}", dest.display()))?;
        }

        self.load_plugin(bot, dest)
    }

    pub fn reload_plugin(&self, bot: Arc<Bot>, id: &str) -> Result<String, String> {
        let path = self
            .loaded
            .read()
            .get(id)
            .map(|p| p.path.clone())
            .unwrap_or_else(|| Self::plugins_dir().join(format!("{id}.lua")));
        self.load_plugin(bot, path)
    }

    pub fn unload_plugin(&self, id: &str) {
        if let Some(plug) = self.loaded.write().remove(id) {
            plug.alive.store(false, Ordering::Release);
            let _ = plug.tx.send(PluginMsg::Stop);
        }
    }

    /// Unloads a plugin and deletes its `.lua` file from `<app_data_dir>/plugins/`.
    pub fn unload_and_remove_plugin(&self, id: &str) -> Result<(), String> {
        let loaded_path = self.loaded.read().get(id).map(|p| p.path.clone());
        self.unload_plugin(id);

        let managed_path = Self::plugins_dir().join(format!("{id}.lua"));
        let target = loaded_path.unwrap_or(managed_path);
        if target.exists() {
            std::fs::remove_file(&target)
                .map_err(|e| format!("Failed to remove {}: {e}", target.display()))?;
        }
        Ok(())
    }

    pub fn unload_all(&self) {
        let keys: Vec<String> = self.loaded.read().keys().cloned().collect();
        for id in keys {
            self.unload_plugin(&id);
        }
    }

    pub fn set_window_open(&self, id: &str, open: bool) {
        if let Some(plug) = self.loaded.write().get_mut(id) {
            plug.window_open = open;
        }
    }

    pub fn any_loaded(&self) -> bool {
        !self.loaded.read().is_empty()
    }

    pub fn any_window_open(&self) -> bool {
        self.loaded
            .read()
            .values()
            .any(|p| p.window_open && p.shared.read().has_ui)
    }

    pub fn open_ui_snapshots(&self) -> Vec<(String, PluginUiSnapshot)> {
        let guard = self.loaded.read();
        let mut out = Vec::new();
        for (id, plug) in guard.iter() {
            if !plug.window_open {
                continue;
            }
            let st = plug.shared.read();
            if !st.has_ui {
                continue;
            }
            out.push((
                id.clone(),
                PluginUiSnapshot {
                    meta: st.meta.clone(),
                    nodes: st.nodes.clone(),
                    values: st.values.clone(),
                    has_ui: st.has_ui,
                    last_error: st.last_error.clone(),
                },
            ));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn send_click(&self, id: &str, callback: String) {
        if let Some(plug) = self.loaded.read().get(id) {
            let _ = plug.tx.send(PluginMsg::Click { callback });
        }
    }

    /// Dispatches a 1-based list reorder `(from_index, to_index)` callback to a Lua plugin.
    pub fn send_reorder(&self, id: &str, callback: String, from_index: usize, to_index: usize) {
        if let Some(plug) = self.loaded.read().get(id) {
            let _ = plug.tx.send(PluginMsg::Reorder {
                callback,
                from_index,
                to_index,
            });
        }
    }

    pub fn send_change(
        &self,
        id: &str,
        field_id: String,
        value: UiValue,
        callback: Option<String>,
    ) {
        if let Some(plug) = self.loaded.read().get(id) {
            // Update shared UI value immediately so typing/toggling feels 0ms responsive in egui.
            plug.shared
                .write()
                .values
                .insert(field_id.clone(), value.clone());
            let _ = plug.tx.send(PluginMsg::Change {
                id: field_id,
                value,
                callback,
            });
        }
    }
}

impl Interceptor for PluginManager {
    fn priority(&self) -> i32 {
        50
    }

    fn intercept(&self, message: &mut MessageInfo, outbound: bool) {
        let guard = self.loaded.read();
        if guard.is_empty() {
            return;
        }
        let dir = if outbound { "out" } else { "in" };
        for plug in guard.values() {
            if plug.has_packet_hook.load(Ordering::Relaxed) {
                let _ = plug.tx.send(PluginMsg::Packet {
                    direction: dir,
                    raw: message.content.clone(),
                });
            }
        }
    }
}

fn run_plugin_worker(
    id: String,
    source: String,
    bot: Arc<Bot>,
    alive: Arc<AtomicBool>,
    shared: Arc<RwLock<PluginSharedState>>,
    rx: mpsc::Receiver<PluginMsg>,
) {
    let lua = Lua::new();
    let storage_path = Some(PluginManager::plugin_storage_path(&id));
    if let Err(e) = api::register_api(
        &lua,
        bot.clone(),
        id.clone(),
        alive.clone(),
        shared.clone(),
        storage_path,
    ) {
        shared.write().last_error = Some(format!("API error: {e}"));
        return;
    }

    if let Err(e) = lua.load(&source).set_name(&id).exec() {
        shared.write().last_error = Some(format!("Load error: {e}"));
        return;
    }

    let meta = parse_meta(&lua, &id);
    let tick_interval = Duration::from_millis(meta.tick_ms.clamp(100, 10_000));
    shared.write().meta = meta;

    // Call optional on_load()
    if let Ok(on_load) = lua.globals().get::<Function>("on_load")
        && let Err(e) = on_load.call::<()>(())
    {
        shared.write().last_error = Some(format!("on_load: {e}"));
    }

    refresh_ui_snapshot(&lua, &shared);

    let has_tick = lua.globals().get::<Function>("on_tick").is_ok();
    let mut next_tick = Instant::now() + tick_interval;
    let mut last_ui_refresh = Instant::now();
    let mut ui_dirty = false;
    let packet_ui_throttle = Duration::from_millis(120);

    while alive.load(Ordering::Acquire) {
        let mut wait = if has_tick {
            next_tick.saturating_duration_since(Instant::now())
        } else {
            Duration::from_millis(250)
        };
        if ui_dirty {
            wait = wait.min(packet_ui_throttle);
        }

        match rx.recv_timeout(wait) {
            Ok(PluginMsg::Stop) => break,
            Ok(PluginMsg::Click { callback }) => {
                call_lua_fn(&lua, &callback, (), &shared);
                refresh_ui_snapshot(&lua, &shared);
                last_ui_refresh = Instant::now();
                ui_dirty = false;
            }
            Ok(PluginMsg::Reorder {
                callback,
                from_index,
                to_index,
            }) => {
                call_lua_fn(&lua, &callback, (from_index, to_index), &shared);
                refresh_ui_snapshot(&lua, &shared);
                last_ui_refresh = Instant::now();
                ui_dirty = false;
            }
            Ok(PluginMsg::Change {
                id: field_id,
                value,
                callback,
            }) => {
                if let Some(cb) = callback {
                    let arg = match value {
                        UiValue::Text(s) => lua.create_string(&s).map(Value::String),
                        UiValue::Bool(b) => Ok(Value::Boolean(b)),
                        UiValue::Number(n) => Ok(Value::Number(n)),
                    };
                    if let Ok(v) = arg {
                        call_lua_fn(&lua, &cb, (v, field_id), &shared);
                        refresh_ui_snapshot(&lua, &shared);
                        last_ui_refresh = Instant::now();
                        ui_dirty = false;
                    }
                }
            }
            Ok(PluginMsg::Packet { direction, raw }) => {
                if let Ok(cb) = lua.globals().get::<Function>("on_packet") {
                    if let Err(e) = cb.call::<()>((direction, raw)) {
                        shared.write().last_error = Some(format!("on_packet: {e}"));
                    }
                    if last_ui_refresh.elapsed() >= packet_ui_throttle {
                        refresh_ui_snapshot(&lua, &shared);
                        last_ui_refresh = Instant::now();
                        ui_dirty = false;
                    } else {
                        ui_dirty = true;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let mut refreshed = false;
                if has_tick && Instant::now() >= next_tick {
                    if let Ok(tick_fn) = lua.globals().get::<Function>("on_tick") {
                        if let Err(e) = tick_fn.call::<()>(()) {
                            shared.write().last_error = Some(format!("on_tick: {e}"));
                        } else {
                            shared.write().last_error = None;
                        }
                    }
                    refresh_ui_snapshot(&lua, &shared);
                    last_ui_refresh = Instant::now();
                    ui_dirty = false;
                    refreshed = true;
                    next_tick = Instant::now() + tick_interval;
                }
                if ui_dirty && !refreshed {
                    refresh_ui_snapshot(&lua, &shared);
                    last_ui_refresh = Instant::now();
                    ui_dirty = false;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    // Call optional on_unload()
    if let Ok(on_unload) = lua.globals().get::<Function>("on_unload") {
        let _ = on_unload.call::<()>(());
    }
    bot.logs.push_debug(format!("[Plugins] Unloaded '{id}'"));
}

fn call_lua_fn<A: mlua::IntoLuaMulti>(
    lua: &Lua,
    name: &str,
    args: A,
    shared: &Arc<RwLock<PluginSharedState>>,
) {
    if name.is_empty() {
        return;
    }
    match lua.globals().get::<Function>(name) {
        Ok(f) => {
            if let Err(e) = f.call::<()>(args) {
                shared.write().last_error = Some(format!("{name}: {e}"));
            } else {
                shared.write().last_error = None;
            }
        }
        Err(e) => {
            shared.write().last_error = Some(format!("Missing callback '{name}': {e}"));
        }
    }
}

fn refresh_ui_snapshot(lua: &Lua, shared: &Arc<RwLock<PluginSharedState>>) {
    let Ok(ui_fn) = lua.globals().get::<Function>("ui") else {
        return;
    };
    match ui_fn.call::<Table>(()) {
        Ok(tbl) => {
            let mut st = shared.write();
            st.nodes = parse_ui_nodes(&tbl, &mut st.values);
            st.has_ui = true;
        }
        Err(e) => {
            shared.write().last_error = Some(format!("ui(): {e}"));
        }
    }
}

fn parse_ui_nodes(tbl: &Table, values: &mut HashMap<String, UiValue>) -> Vec<UiNode> {
    let mut out = Vec::new();
    for pair in tbl.pairs::<i64, Table>() {
        let Ok((_, item)) = pair else { continue };
        let kind: String = item.get("type").unwrap_or_default();
        match kind.as_str() {
            "card" => {
                let title: String = item.get("title").unwrap_or_default();
                let children = item
                    .get::<Table>("items")
                    .map(|t| parse_ui_nodes(&t, values))
                    .unwrap_or_default();
                out.push(UiNode::Card {
                    title,
                    items: children,
                });
            }
            "row" => {
                let children = item
                    .get::<Table>("items")
                    .map(|t| parse_ui_nodes(&t, values))
                    .unwrap_or_default();
                out.push(UiNode::Row { items: children });
            }
            "label" => {
                let text: String = item.get("text").unwrap_or_default();
                let muted: bool = item.get("muted").unwrap_or(false);
                let strong: bool = item.get("strong").unwrap_or(false);
                let color = item.get::<Table>("color").ok().and_then(|c| {
                    let r: u8 = c.get(1).ok()?;
                    let g: u8 = c.get(2).ok()?;
                    let b: u8 = c.get(3).ok()?;
                    Some([r, g, b])
                });
                out.push(UiNode::Label {
                    text,
                    muted,
                    strong,
                    color,
                });
            }
            "input" => {
                let id: String = item.get("id").unwrap_or_default();
                let hint: String = item.get("hint").unwrap_or_default();
                let width: Option<f32> = item.get("width").ok();
                if !id.is_empty() && !values.contains_key(&id) {
                    let def: String = item.get("default").unwrap_or_default();
                    values.insert(id.clone(), UiValue::Text(def));
                }
                out.push(UiNode::Input { id, hint, width });
            }
            "checkbox" => {
                let id: String = item.get("id").unwrap_or_default();
                let label: String = item.get("label").unwrap_or_default();
                let on_change: Option<String> = item.get("on_change").ok();
                if !id.is_empty() && !values.contains_key(&id) {
                    let def: bool = item.get("default").unwrap_or(false);
                    values.insert(id.clone(), UiValue::Bool(def));
                }
                out.push(UiNode::Checkbox {
                    id,
                    label,
                    on_change,
                });
            }
            "toggle" => {
                let id: String = item.get("id").unwrap_or_default();
                let label_off: String = item.get("label_off").unwrap_or_else(|_| "Off".to_string());
                let label_on: String = item.get("label_on").unwrap_or_else(|_| "On".to_string());
                let on_change: Option<String> = item.get("on_change").ok();
                let full_width: bool = item.get("full_width").unwrap_or(true);
                if !id.is_empty() && !values.contains_key(&id) {
                    let def: bool = item.get("default").unwrap_or(false);
                    values.insert(id.clone(), UiValue::Bool(def));
                }
                out.push(UiNode::Toggle {
                    id,
                    label_off,
                    label_on,
                    on_change,
                    full_width,
                });
            }
            "segmented" => {
                let id: String = item.get("id").unwrap_or_default();
                let on_change: Option<String> = item.get("on_change").ok();
                let width: Option<f32> = item.get("width").ok();
                let mut options: Vec<String> = Vec::new();
                if let Ok(opts_tbl) = item.get::<mlua::Table>("options") {
                    for opt in opts_tbl.sequence_values::<String>().flatten() {
                        options.push(opt);
                    }
                }
                let bool_mode = options.is_empty();
                if bool_mode {
                    let left: String = item.get("left").unwrap_or_else(|_| "Off".to_string());
                    let right: String = item.get("right").unwrap_or_else(|_| "On".to_string());
                    options = vec![left, right];
                    if !id.is_empty() && !values.contains_key(&id) {
                        let def: bool = item.get("default").unwrap_or(false);
                        values.insert(id.clone(), UiValue::Bool(def));
                    }
                } else if !id.is_empty() && !values.contains_key(&id) {
                    let def: String = item
                        .get("default")
                        .ok()
                        .filter(|s: &String| options.contains(s))
                        .unwrap_or_else(|| options.first().cloned().unwrap_or_default());
                    values.insert(id.clone(), UiValue::Text(def));
                }
                out.push(UiNode::Segmented {
                    id,
                    options,
                    bool_mode,
                    on_change,
                    width,
                });
            }
            "button" => {
                let label: String = item.get("label").unwrap_or_else(|_| "Button".to_string());
                let primary: bool = item.get("primary").unwrap_or(false);
                let danger: bool = item.get("danger").unwrap_or(false);
                let on_click: String = item.get("on_click").unwrap_or_default();
                let width: Option<f32> = item.get("width").ok();
                out.push(UiNode::Button {
                    label,
                    primary,
                    danger,
                    on_click,
                    width,
                });
            }
            "slider" => {
                let id: String = item.get("id").unwrap_or_default();
                let label: String = item.get("label").unwrap_or_default();
                let min: f64 = item.get("min").unwrap_or(0.0);
                let max: f64 = item.get("max").unwrap_or(100.0);
                let on_change: Option<String> = item.get("on_change").ok();
                if !id.is_empty() && !values.contains_key(&id) {
                    let def: f64 = item.get("default").unwrap_or(min);
                    values.insert(id.clone(), UiValue::Number(def));
                }
                out.push(UiNode::Slider {
                    id,
                    label,
                    min,
                    max,
                    on_change,
                });
            }
            "separator" => out.push(UiNode::Separator),
            "list" => {
                let id: String = item.get("id").unwrap_or_default();
                let height: Option<f32> = item.get("height").ok();
                let on_reorder: Option<String> = item.get("on_reorder").ok();
                let items = item
                    .get::<Table>("items")
                    .map(|t| parse_ui_nodes(&t, values))
                    .unwrap_or_default();
                out.push(UiNode::List {
                    id,
                    height,
                    on_reorder,
                    items,
                });
            }
            _ => {}
        }
    }
    out
}

fn parse_meta(lua: &Lua, fallback_id: &str) -> PluginMeta {
    let mut meta = PluginMeta {
        name: fallback_id.to_string(),
        ..PluginMeta::default()
    };
    if let Ok(tbl) = lua.globals().get::<Table>("plugin") {
        if let Ok(v) = tbl.get::<String>("name")
            && !v.trim().is_empty()
        {
            meta.name = v;
        }
        if let Ok(v) = tbl.get::<String>("author") {
            meta.author = v;
        }
        if let Ok(v) = tbl.get::<String>("version") {
            meta.version = v;
        }
        if let Ok(v) = tbl.get::<String>("description") {
            meta.description = v;
        }
        if let Ok(v) = tbl.get::<u64>("tick_ms") {
            meta.tick_ms = v.clamp(100, 10_000);
        }
    }
    meta
}

/// Lightweight text probe for unloaded `.lua` files (extracts `name`/`author`/`version` without running code).
fn quick_probe_meta(path: &Path, fallback_id: &str) -> PluginMeta {
    let mut meta = PluginMeta {
        name: fallback_id.to_string(),
        ..PluginMeta::default()
    };
    let Ok(src) = std::fs::read_to_string(path) else {
        return meta;
    };
    for line in src.lines().take(30) {
        let trimmed = line.trim();
        if let Some(v) = extract_lua_str_field(trimmed, "name") {
            meta.name = v;
        } else if let Some(v) = extract_lua_str_field(trimmed, "author") {
            meta.author = v;
        } else if let Some(v) = extract_lua_str_field(trimmed, "version") {
            meta.version = v;
        } else if let Some(v) = extract_lua_str_field(trimmed, "description") {
            meta.description = v;
        }
    }
    meta
}

fn extract_lua_str_field(line: &str, key: &str) -> Option<String> {
    let rest = line
        .strip_prefix(key)?
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find(quote)?;
    Some(inner[..end].to_string())
}
