//! Lua API bindings exposed to every Grimlite-Ri plugin (`player`, `options`, `packet`, `flash`, `ui_state`, `storage`, `log`, `sleep`).

use crate::Bot;
use crate::host::FlashArg;
use crate::plugins::{PluginSharedState, UiValue};
use mlua::{Lua, MultiValue, Result as LuaResult, Table, Value};
use parking_lot::{Mutex, RwLock};
use serde_json::{Map as JsonMap, Value as JsonValue};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// Registers all Grimlite-Ri global APIs on a plugin's Lua VM.
pub(super) fn register_api(
    lua: &Lua,
    bot: Arc<Bot>,
    plugin_name: String,
    alive: Arc<AtomicBool>,
    ui_state: Arc<RwLock<PluginSharedState>>,
    storage_path: Option<PathBuf>,
) -> LuaResult<()> {
    let g = lua.globals();

    // ---- log(msg) ----
    {
        let bot = bot.clone();
        let pname = plugin_name.clone();
        g.set(
            "log",
            lua.create_function(move |_, msg: String| {
                bot.logs.push_debug(format!("[Plugin:{pname}] {msg}"));
                Ok(())
            })?,
        )?;
    }

    // ---- sleep(ms) (interruptible on unload) ----
    {
        let alive = alive.clone();
        g.set(
            "sleep",
            lua.create_function(move |_, ms: u64| {
                let total = Duration::from_millis(ms);
                let step = Duration::from_millis(50);
                let mut elapsed = Duration::ZERO;
                while elapsed < total {
                    if !alive.load(Ordering::Acquire) {
                        break;
                    }
                    let d = (total - elapsed).min(step);
                    thread::sleep(d);
                    elapsed += d;
                }
                Ok(())
            })?,
        )?;
    }

    // ---- ui table: ui.get(id), ui.set(id, val) ----
    {
        let ui_tbl = lua.create_table()?;
        {
            let st = ui_state.clone();
            ui_tbl.set(
                "get",
                lua.create_function(move |lua, id: String| {
                    let guard = st.read();
                    match guard.values.get(&id) {
                        Some(UiValue::Text(s)) => Ok(Value::String(lua.create_string(s)?)),
                        Some(UiValue::Bool(b)) => Ok(Value::Boolean(*b)),
                        Some(UiValue::Number(n)) => Ok(Value::Number(*n)),
                        None => Ok(Value::Nil),
                    }
                })?,
            )?;
        }
        {
            let st = ui_state.clone();
            ui_tbl.set(
                "set",
                lua.create_function(move |_, (id, val): (String, Value)| {
                    let parsed = match val {
                        Value::Boolean(b) => Some(UiValue::Bool(b)),
                        Value::Integer(n) => Some(UiValue::Number(n as f64)),
                        Value::Number(n) => Some(UiValue::Number(n)),
                        Value::String(s) => Some(UiValue::Text(s.to_str()?.to_string())),
                        _ => None,
                    };
                    if let Some(v) = parsed {
                        st.write().values.insert(id, v);
                    }
                    Ok(())
                })?,
            )?;
        }
        g.set("ui_state", ui_tbl)?;
    }

    // ---- storage table: persistent key-value JSON store across app restarts ----
    {
        let initial_map = storage_path
            .as_deref()
            .map(load_storage_map)
            .unwrap_or_default();
        let store = Arc::new(Mutex::new(initial_map));
        let storage_tbl = lua.create_table()?;
        {
            let store = store.clone();
            storage_tbl.set(
                "get",
                lua.create_function(move |lua, key: String| {
                    let guard = store.lock();
                    match guard.get(&key) {
                        Some(val) => json_to_lua(lua, val),
                        None => Ok(Value::Nil),
                    }
                })?,
            )?;
        }
        {
            let store = store.clone();
            let path = storage_path.clone();
            storage_tbl.set(
                "set",
                lua.create_function(move |_, (key, val): (String, Value)| {
                    let mut guard = store.lock();
                    if matches!(val, Value::Nil) {
                        guard.remove(&key);
                    } else if let Some(json_val) = lua_to_json(val, 0)? {
                        guard.insert(key, json_val);
                    }
                    if let Some(p) = path.as_deref() {
                        save_storage_map(p, &guard);
                    }
                    Ok(())
                })?,
            )?;
        }
        {
            let store = store.clone();
            let path = storage_path.clone();
            storage_tbl.set(
                "remove",
                lua.create_function(move |_, key: String| {
                    let mut guard = store.lock();
                    if guard.remove(&key).is_some()
                        && let Some(p) = path.as_deref()
                    {
                        save_storage_map(p, &guard);
                    }
                    Ok(())
                })?,
            )?;
        }
        {
            let store = store;
            let path = storage_path;
            storage_tbl.set(
                "clear",
                lua.create_function(move |_, ()| {
                    let mut guard = store.lock();
                    guard.clear();
                    if let Some(p) = path.as_deref() {
                        save_storage_map(p, &guard);
                    }
                    Ok(())
                })?,
            )?;
        }
        g.set("storage", storage_tbl)?;
    }

    // ---- player table ----
    let player = lua.create_table()?;
    {
        let b = bot.clone();
        player.set(
            "is_logged_in",
            lua.create_function(move |_, ()| Ok(b.is_logged_in()))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "username",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().username))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "map",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().map))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "cell",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().cell))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "pad",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().pad))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "hp",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().hp))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "max_hp",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().max_hp))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "mp",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().mp))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "max_mp",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().max_mp))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "level",
            lua.create_function(move |_, ()| Ok(b.player_snapshot().level))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "class_name",
            lua.create_function(move |_, ()| {
                let name = b
                    .flash()
                    .and_then(|f| {
                        f.call_str(
                            "getGameObject",
                            &[FlashArg::from("world.myAvatar.objData.strClassName")],
                        )
                        .ok()
                    })
                    .map(|s| s.trim().trim_matches('"').to_string())
                    .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("null"))
                    .unwrap_or_default();
                Ok(name)
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "has_target",
            lua.create_function(move |_, ()| {
                Ok(b.flash()
                    .and_then(|f| f.call_bool("hasTarget", &[]).ok())
                    .unwrap_or(false))
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "position",
            lua.create_function(move |_, ()| {
                let pos = b
                    .flash()
                    .and_then(|f| f.call_json::<[i32; 2]>("getPosition", &[]).ok())
                    .unwrap_or([0, 0]);
                Ok((pos[0], pos[1]))
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "join_map",
            lua.create_function(
                move |_, (map, cell, pad): (String, Option<String>, Option<String>)| {
                    if let Some(f) = b.flash() {
                        let c = cell.unwrap_or_else(|| "Enter".to_string());
                        let p = pad.unwrap_or_else(|| "Spawn".to_string());
                        let _ = f.call_bool(
                            "joinMap",
                            &[
                                FlashArg::from(map.as_str()),
                                FlashArg::from(c.as_str()),
                                FlashArg::from(p.as_str()),
                            ],
                        );
                    }
                    Ok(())
                },
            )?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "jump",
            lua.create_function(move |_, (cell, pad): (String, Option<String>)| {
                let p = pad.unwrap_or_else(|| "Spawn".to_string());
                b.smart_jump_to_cell(&cell, &p);
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "walk_to",
            lua.create_function(move |_, (x, y): (i32, i32)| {
                if let Some(f) = b.flash() {
                    let _ = f.call_bool("walkTo", &[FlashArg::from(x), FlashArg::from(y)]);
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "set_spawn_point",
            lua.create_function(move |_, ()| {
                if let Some(f) = b.flash() {
                    let _ = f.call_bool("setSpawnPoint", &[]);
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "attack",
            lua.create_function(move |_, target: Option<String>| {
                if let Some(f) = b.flash() {
                    let t = target.unwrap_or_else(|| "*".to_string());
                    let _ = f.call_bool("attackMonster", &[FlashArg::from(t.as_str())]);
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "set_auto_attack",
            lua.create_function(move |_, enabled: bool| {
                if enabled {
                    b.auto_attack.start(b.clone());
                } else {
                    b.auto_attack.stop(b.clone());
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "is_auto_attack",
            lua.create_function(move |_, ()| Ok(b.auto_attack.is_running()))?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "use_skill",
            lua.create_function(move |_, idx: String| {
                if let Some(f) = b.flash() {
                    let _ = f.call_bool("useSkill", &[FlashArg::from(idx.as_str())]);
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "force_use_skill",
            lua.create_function(move |_, idx: String| {
                let pause_guard = b.auto_attack.pause_guard();
                if pause_guard.is_some() {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                }
                if let Some(f) = b.flash() {
                    let _ = f.call_bool("forceUseSkill", &[FlashArg::from(idx.as_str())]);
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    let _ = f.call_bool("forceUseSkill", &[FlashArg::from(idx.as_str())]);
                    if pause_guard.is_some() {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "skill_available",
            lua.create_function(move |_, idx: String| {
                let cd = b
                    .flash()
                    .and_then(|f| {
                        f.call_int("skillAvailable", &[FlashArg::from(idx.as_str())])
                            .ok()
                    })
                    .unwrap_or(1) as i32;
                Ok(cd)
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "get_aura",
            lua.create_function(move |_, (is_self, aura_name): (bool, String)| {
                let val = b
                    .flash()
                    .and_then(|f| {
                        f.call_int(
                            "getAurasValue",
                            &[FlashArg::Bool(is_self), FlashArg::from(aura_name.as_str())],
                        )
                        .ok()
                    })
                    .unwrap_or(0) as i32;
                Ok(val)
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "has_item",
            lua.create_function(move |_, (name, qty): (String, Option<i32>)| {
                let q = qty.unwrap_or(1);
                Ok(b.flash()
                    .and_then(|f| {
                        f.call_bool(
                            "hasItem",
                            &[FlashArg::from(name.as_str()), FlashArg::from(q)],
                        )
                        .ok()
                    })
                    .unwrap_or(false))
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "is_equipped",
            lua.create_function(move |_, name: String| {
                Ok(b.flash()
                    .and_then(|f| {
                        f.call_bool("isEquipped", &[FlashArg::from(name.as_str())])
                            .ok()
                    })
                    .unwrap_or(false))
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "equip_item",
            lua.create_function(move |_, name: String| {
                if let Some(f) = b.flash() {
                    let _ = f.call_bool("equipItem", &[FlashArg::from(name.as_str())]);
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        player.set(
            "equip_potion",
            lua.create_function(move |_, name: String| {
                if let Some(f) = b.flash() {
                    crate::commands::item::equip_potion_by_name(&f, &name);
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        let a = alive.clone();
        player.set(
            "accept_quest",
            lua.create_function(move |_, id: i32| {
                if let Some(f) = b.flash() {
                    crate::commands::quest::accept_quest_direct(&b, &f, &a, id);
                }
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        let a = alive.clone();
        player.set(
            "complete_quest",
            lua.create_function(
                move |_, (id, item_id, qty): (i32, Option<i32>, Option<i32>)| {
                    if let Some(f) = b.flash() {
                        crate::commands::quest::complete_quest_direct(
                            &b,
                            &f,
                            &a,
                            id,
                            item_id.unwrap_or(-1),
                            qty.unwrap_or(1),
                            false,
                            0,
                        );
                    }
                    Ok(())
                },
            )?,
        )?;
    }
    g.set("player", player)?;

    // ---- options table ----
    let options = lua.create_table()?;
    register_option_setter(lua, &options, &bot, "set_infinite_range", |o, v| {
        o.infinite_range = v
    })?;
    register_option_setter(lua, &options, &bot, "set_lag_killer", |o, v| {
        o.lag_killer = v
    })?;
    register_option_setter(lua, &options, &bot, "set_hide_players", |o, v| {
        o.hide_players = v
    })?;
    register_option_setter(lua, &options, &bot, "set_disable_animations", |o, v| {
        o.disable_animations = v
    })?;
    register_option_setter(lua, &options, &bot, "set_provoke_monsters", |o, v| {
        o.provoke_monsters = v
    })?;
    register_option_setter(lua, &options, &bot, "set_enemy_magnet", |o, v| {
        o.enemy_magnet = v
    })?;
    register_option_setter(lua, &options, &bot, "set_skip_cutscenes", |o, v| {
        o.skip_cutscenes = v
    })?;
    {
        let b = bot.clone();
        options.set(
            "set_walk_speed",
            lua.create_function(move |_, speed: i32| {
                let opts = b.options.update(|o| {
                    o.walk_speed = speed.clamp(4, 40);
                    o.walk_speed_enabled = o.walk_speed != 8;
                });
                b.apply_live_options(opts);
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        options.set(
            "set_fps",
            lua.create_function(move |_, fps: i32| {
                let opts = b.options.update(|o| o.fps = fps.clamp(10, 60));
                b.apply_live_options(opts);
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        options.set(
            "set_low_resource",
            lua.create_function(move |_, enabled: bool| {
                b.options.set_low_resource_mode(enabled);
                Ok(())
            })?,
        )?;
    }
    g.set("options", options)?;

    // ---- packet table ----
    let packet = lua.create_table()?;
    {
        let b = bot.clone();
        packet.set(
            "send_server",
            lua.create_function(move |_, raw: String| {
                let _ = b.capture.send_to_server(&raw);
                Ok(())
            })?,
        )?;
    }
    {
        let b = bot.clone();
        packet.set(
            "send_client",
            lua.create_function(move |_, raw: String| {
                let _ = b.capture.send_to_client(&raw);
                Ok(())
            })?,
        )?;
    }
    g.set("packet", packet)?;

    // ---- flash table (raw escape hatch) ----
    let flash_tbl = lua.create_table()?;
    {
        let b = bot.clone();
        flash_tbl.set(
            "call",
            lua.create_function(move |_, (method, args): (String, MultiValue)| {
                let Some(f) = b.flash() else {
                    return Ok(String::new());
                };
                let mut fargs = Vec::with_capacity(args.len());
                for v in args {
                    match v {
                        Value::Boolean(bv) => fargs.push(FlashArg::Bool(bv)),
                        Value::Integer(iv) => fargs.push(FlashArg::from(iv as i32)),
                        Value::Number(nv) => fargs.push(FlashArg::from(nv as i32)),
                        Value::String(sv) => fargs.push(FlashArg::from(sv.to_str()?.to_string())),
                        _ => fargs.push(FlashArg::from("")),
                    }
                }
                Ok(f.call_str(&method, &fargs).unwrap_or_default())
            })?,
        )?;
    }
    {
        let b = bot;
        flash_tbl.set(
            "get_object",
            lua.create_function(move |_, path: String| {
                Ok(b.flash()
                    .and_then(|f| {
                        f.call_str("getGameObject", &[FlashArg::from(path.as_str())])
                            .ok()
                    })
                    .unwrap_or_default())
            })?,
        )?;
    }
    g.set("flash", flash_tbl)?;

    Ok(())
}

fn register_option_setter(
    lua: &Lua,
    table: &Table,
    bot: &Arc<Bot>,
    name: &str,
    updater: impl Fn(&mut crate::options::BotOptions, bool) + Send + Sync + 'static,
) -> LuaResult<()> {
    let b = bot.clone();
    table.set(
        name,
        lua.create_function(move |_, enabled: bool| {
            let opts = b.options.update(|o| updater(o, enabled));
            b.apply_live_options(opts);
            Ok(())
        })?,
    )
}

fn load_storage_map(path: &Path) -> JsonMap<String, JsonValue> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return JsonMap::new();
    };
    match serde_json::from_str::<JsonValue>(&raw) {
        Ok(JsonValue::Object(map)) => map,
        _ => JsonMap::new(),
    }
}

fn save_storage_map(path: &Path, map: &JsonMap<String, JsonValue>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&JsonValue::Object(map.clone())) {
        let _ = std::fs::write(path, json);
    }
}

fn lua_to_json(val: Value, depth: usize) -> LuaResult<Option<JsonValue>> {
    const MAX_DEPTH: usize = 16;
    if depth >= MAX_DEPTH {
        return Ok(None);
    }
    match val {
        Value::Nil => Ok(None),
        Value::Boolean(b) => Ok(Some(JsonValue::Bool(b))),
        Value::Integer(n) => Ok(Some(JsonValue::from(n))),
        Value::Number(n) => Ok(serde_json::Number::from_f64(n).map(JsonValue::Number)),
        Value::String(s) => Ok(Some(JsonValue::String(s.to_str()?.to_string()))),
        Value::Table(tbl) => {
            let mut int_entries: Vec<(i64, JsonValue)> = Vec::new();
            let mut str_entries: JsonMap<String, JsonValue> = JsonMap::new();
            let mut all_positive_ints = true;

            for pair in tbl.pairs::<Value, Value>() {
                let (k, v) = pair?;
                let Some(jv) = lua_to_json(v, depth + 1)? else {
                    continue;
                };
                match k {
                    Value::Integer(i) if i >= 1 => {
                        int_entries.push((i, jv));
                    }
                    Value::String(s) => {
                        all_positive_ints = false;
                        str_entries.insert(s.to_str()?.to_string(), jv);
                    }
                    Value::Integer(i) => {
                        all_positive_ints = false;
                        str_entries.insert(i.to_string(), jv);
                    }
                    Value::Number(n) => {
                        all_positive_ints = false;
                        str_entries.insert(n.to_string(), jv);
                    }
                    _ => {
                        all_positive_ints = false;
                    }
                }
            }

            if int_entries.is_empty() && str_entries.is_empty() {
                return Ok(Some(JsonValue::Array(Vec::new())));
            }

            if all_positive_ints && str_entries.is_empty() {
                int_entries.sort_by_key(|(i, _)| *i);
                let contiguous = int_entries
                    .iter()
                    .enumerate()
                    .all(|(pos, (idx, _))| *idx == (pos as i64) + 1);
                if contiguous {
                    return Ok(Some(JsonValue::Array(
                        int_entries.into_iter().map(|(_, v)| v).collect(),
                    )));
                }
            }

            for (i, v) in int_entries {
                str_entries.insert(i.to_string(), v);
            }
            Ok(Some(JsonValue::Object(str_entries)))
        }
        _ => Ok(None),
    }
}

fn json_to_lua(lua: &Lua, val: &JsonValue) -> LuaResult<Value> {
    match val {
        JsonValue::Null => Ok(Value::Nil),
        JsonValue::Bool(b) => Ok(Value::Boolean(*b)),
        JsonValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(Value::Integer(i))
            } else {
                Ok(Value::Number(n.as_f64().unwrap_or(0.0)))
            }
        }
        JsonValue::String(s) => Ok(Value::String(lua.create_string(s)?)),
        JsonValue::Array(arr) => {
            let tbl = lua.create_table_with_capacity(arr.len(), 0)?;
            for (i, item) in arr.iter().enumerate() {
                tbl.set(i + 1, json_to_lua(lua, item)?)?;
            }
            Ok(Value::Table(tbl))
        }
        JsonValue::Object(map) => {
            let tbl = lua.create_table_with_capacity(0, map.len())?;
            for (k, v) in map {
                tbl.set(k.as_str(), json_to_lua(lua, v)?)?;
            }
            Ok(Value::Table(tbl))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_auto_attack_api_and_loads_message_taunter_example() {
        let bot = Bot::new();
        let lua = Lua::new();
        let alive = Arc::new(AtomicBool::new(true));
        let state = Arc::new(RwLock::new(PluginSharedState::default()));
        register_api(&lua, bot, "test".into(), alive, state, None).expect("register lua api");

        let src = include_str!("../../../plugins/examples/message_taunter.lua");
        lua.load(src).exec().expect("load message_taunter.lua");
        let ui_fn: mlua::Function = lua.globals().get("ui").expect("ui() function");
        let _nodes: mlua::Table = ui_fn.call(()).expect("call ui()");

        let silencer_src = include_str!("../../../plugins/examples/silencer.lua");
        lua.load(silencer_src).exec().expect("load silencer.lua");
        let silencer_ui: mlua::Function = lua.globals().get("ui").expect("silencer ui() function");
        let _silencer_nodes: mlua::Table = silencer_ui.call(()).expect("call silencer ui()");

        let is_aa: bool = lua
            .load("return player.is_auto_attack()")
            .eval()
            .expect("eval player.is_auto_attack");
        assert!(!is_aa);

        lua.load("player.set_auto_attack(false)")
            .exec()
            .expect("call player.set_auto_attack");
    }

    #[test]
    fn storage_persists_welcomer_list_across_vm_restarts() {
        let unique = format!(
            "grimlite_welcomer_storage_test_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let storage_path = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_file(&storage_path);
        let src = include_str!("../../../plugins/examples/welcomer.lua");

        // Session 1: add a custom message, reorder it to #1, switch mode to Random.
        {
            let bot = Bot::new();
            let lua = Lua::new();
            let alive = Arc::new(AtomicBool::new(true));
            let state = Arc::new(RwLock::new(PluginSharedState::default()));
            register_api(
                &lua,
                bot,
                "welcomer".into(),
                alive,
                state,
                Some(storage_path.clone()),
            )
            .expect("register lua api");
            lua.load(src).exec().expect("load welcomer.lua");

            lua.load(
                r#"
                ui_state.set("new_msg", "Hello {PLAYER} from disk!")
                on_add_msg()
                on_reorder_msgs(4, 1)
                on_mode_changed("Random")
                "#,
            )
            .exec()
            .expect("mutate welcomer state");
        }

        // Session 2 (fresh VM, simulating app restart): verify saved list order & pick_mode.
        {
            let bot = Bot::new();
            let lua = Lua::new();
            let alive = Arc::new(AtomicBool::new(true));
            let state = Arc::new(RwLock::new(PluginSharedState::default()));
            register_api(
                &lua,
                bot,
                "welcomer".into(),
                alive,
                state,
                Some(storage_path.clone()),
            )
            .expect("register lua api");
            lua.load(src).exec().expect("reload welcomer.lua");

            let (count, first, mode): (usize, String, String) = lua
                .load(
                    r#"
                    local saved = storage.get("messages")
                    return #saved, saved[1], storage.get("pick_mode")
                    "#,
                )
                .eval()
                .expect("read persisted welcomer state");
            assert_eq!(count, 4);
            assert_eq!(first, "Hello {PLAYER} from disk!");
            assert_eq!(mode, "Random");

            let ui_fn: mlua::Function = lua.globals().get("ui").expect("ui() function");
            let _nodes: mlua::Table = ui_fn.call(()).expect("call ui()");
        }

        let _ = std::fs::remove_file(&storage_path);
    }
}
