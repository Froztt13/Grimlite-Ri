//! Item, Shop, Bank, and Drop commands
//! (aligned with Grimlite-Li `Grimoire/Botting/Commands/Item/`).

use super::CommandContext;
use crate::gbot::{BoostEntry, BotCommand};
use crate::host::FlashArg;

pub fn execute(ctx: &mut CommandContext<'_>, cmd: &BotCommand) -> usize {
    match cmd {
        BotCommand::GetDrop { item_name } => {
            let name = ctx.resolve(item_name);
            let trimmed = name.trim();
            for drop in ctx.bot.state.drop_list() {
                if drop.name.trim().eq_ignore_ascii_case(trimmed) {
                    super::send_get_drop(ctx.bot, drop.id);
                }
            }
            ctx.sleep(500);
        }
        BotCommand::LoadShop { shop_id } => {
            let _provoke_guard = ctx.exit_combat(false);
            let _ = ctx.flash.call_bool("loadShop", &[FlashArg::from(*shop_id)]);
            ctx.wait_until(3000, 150, || {
                ctx.flash
                    .call_bool("isShopLoaded", &[FlashArg::from(*shop_id)])
                    .unwrap_or(false)
            });
        }
        BotCommand::Buy {
            shop_id,
            item_name,
            qty,
            by_id,
            item_id,
            shop_item_id,
        } => {
            let item = ctx.resolve(item_name);
            let buy_qty = (*qty).max(1);
            let _provoke_guard = ctx.exit_combat(false);
            if *shop_id > 0
                && !ctx
                    .flash
                    .call_bool("isShopLoaded", &[FlashArg::from(*shop_id)])
                    .unwrap_or(false)
            {
                let _ = ctx.flash.call_bool("loadShop", &[FlashArg::from(*shop_id)]);
                ctx.wait_until(3000, 150, || {
                    ctx.flash
                        .call_bool("isShopLoaded", &[FlashArg::from(*shop_id)])
                        .unwrap_or(false)
                });
            }
            if ctx.is_running() {
                if *by_id {
                    let _ = ctx.flash.call_bool(
                        "buyItemQtyById",
                        &[
                            FlashArg::from(buy_qty),
                            FlashArg::from(*item_id),
                            FlashArg::from(*shop_item_id),
                        ],
                    );
                } else {
                    let _ = ctx.flash.call_bool(
                        "buyItemQty",
                        &[FlashArg::from(item.as_str()), FlashArg::from(buy_qty)],
                    );
                }
                ctx.sleep(600);
            }
        }
        BotCommand::Sell { item_name } => {
            let item = ctx.resolve(item_name);
            if ctx
                .flash
                .call_bool(
                    "hasItem",
                    &[FlashArg::from(item.as_str()), FlashArg::from(1)],
                )
                .unwrap_or(false)
            {
                let _provoke_guard = ctx.exit_combat(false);
                let _ = ctx
                    .flash
                    .call_bool("sellItem", &[FlashArg::from(item.as_str())]);
                ctx.sleep(600);
            }
        }
        BotCommand::Equip { item_name } => {
            let item = ctx.resolve(item_name);
            let _provoke_guard = ctx.exit_combat(false);
            if let Some(inv_item) = find_inventory_item(ctx.flash, &item)
                && is_consumable_item(&inv_item)
            {
                if is_tonic_or_elixir(&inv_item) {
                    if let Some(id) = extract_item_id(&inv_item) {
                        let room_id = ctx.bot.state.room_id();
                        let _ = ctx
                            .bot
                            .capture
                            .send_to_server(&format!("%xt%zm%serverUseItem%{room_id}%+%{id}%"));
                        ctx.sleep(500);
                    }
                } else {
                    equip_potion_by_name(ctx.flash, &item);
                }
            } else {
                for _ in 0..3 {
                    if !ctx.is_running() {
                        break;
                    }
                    if ctx
                        .flash
                        .call_bool("isEquipped", &[FlashArg::from(item.as_str())])
                        .unwrap_or(false)
                    {
                        break;
                    }
                    let _ = ctx
                        .flash
                        .call_bool("equipItem", &[FlashArg::from(item.as_str())]);
                    ctx.sleep(500);
                }
            }
        }
        BotCommand::BankTransfer { item_name, to_bank } => {
            let item = ctx.resolve(item_name);
            let _provoke_guard = ctx.exit_combat(false);
            if *to_bank {
                let in_inv = ctx
                    .flash
                    .call_bool(
                        "hasItem",
                        &[FlashArg::from(item.as_str()), FlashArg::from(1)],
                    )
                    .unwrap_or(false);
                if in_inv {
                    let _ = ctx
                        .flash
                        .call_bool("transferToBank", &[FlashArg::from(item.as_str())]);
                    ctx.wait_until(3000, 200, || {
                        !ctx.flash
                            .call_bool(
                                "hasItem",
                                &[FlashArg::from(item.as_str()), FlashArg::from(1)],
                            )
                            .unwrap_or(false)
                    });
                }
            } else {
                let in_bank = ctx
                    .flash
                    .call_bool(
                        "hasBankItem",
                        &[FlashArg::from(item.as_str()), FlashArg::from(1)],
                    )
                    .unwrap_or(false);
                if in_bank {
                    let _ = ctx
                        .flash
                        .call_bool("transferToInv", &[FlashArg::from(item.as_str())]);
                    ctx.wait_until(3000, 200, || {
                        ctx.flash
                            .call_bool(
                                "hasItem",
                                &[FlashArg::from(item.as_str()), FlashArg::from(1)],
                            )
                            .unwrap_or(false)
                    });
                }
            }
        }
        BotCommand::MapItem { item_id } => {
            let _ = ctx
                .flash
                .call_bool("getMapItem", &[FlashArg::from(*item_id)]);
            // Grimlite-Li CmdMapItem.cs uses 1500ms delay to avoid server rate limit
            ctx.sleep(1500);
        }
        BotCommand::Whitelist { item_name, add } => {
            let name = ctx.resolve(item_name);
            let trimmed = name.trim();
            if trimmed.is_empty() {
                ctx.config.enable_pickup = *add;
                ctx.bot.runner.set_enable_pickup(*add);
            } else if *add {
                if !ctx
                    .config
                    .drops
                    .iter()
                    .any(|d| d.trim().eq_ignore_ascii_case(trimmed))
                {
                    ctx.config.drops.push(trimmed.to_string());
                    ctx.bot.runner.set_drops(ctx.config.drops.clone());
                }
            } else {
                ctx.config
                    .drops
                    .retain(|d| !d.trim().eq_ignore_ascii_case(trimmed));
                ctx.bot.runner.set_drops(ctx.config.drops.clone());
            }
        }
        _ => {}
    }
    ctx.idx + 1
}

fn find_inventory_item(flash: &crate::flash::Flash, item_name: &str) -> Option<serde_json::Value> {
    let items = flash
        .call_json::<Vec<serde_json::Value>>(
            "getGameObject",
            &[FlashArg::from("world.myAvatar.items")],
        )
        .ok()?;
    items.into_iter().find(|it| {
        it.get("sName")
            .and_then(|v| v.as_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(item_name))
    })
}

fn extract_item_id(item: &serde_json::Value) -> Option<String> {
    let id = item.get("ItemID").map(|v| {
        v.as_i64()
            .map(|n| n.to_string())
            .or_else(|| v.as_str().map(str::to_string))
            .unwrap_or_default()
    })?;
    (!id.is_empty()).then_some(id)
}

fn parse_i64_value(val: &serde_json::Value) -> Option<i64> {
    val.as_i64()
        .or_else(|| val.as_f64().map(|f| f as i64))
        .or_else(|| val.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn is_server_use_item(item: &serde_json::Value) -> bool {
    item.get("sType")
        .and_then(|v| v.as_str())
        .is_some_and(|t| t.eq_ignore_ascii_case("ServerUse"))
}

fn parse_boost_entry(item: &serde_json::Value) -> Option<BoostEntry> {
    if !is_server_use_item(item) {
        return None;
    }
    let id = item.get("ItemID").and_then(parse_i64_value).and_then(|n| i32::try_from(n).ok())?;
    let name = item.get("sName").and_then(|v| v.as_str())?.trim().to_string();
    if id <= 0 || name.is_empty() {
        return None;
    }
    Some(BoostEntry { id, name })
}

/// Lists all `ServerUse` boost items currently in `world.myAvatar.items`,
/// matching Grimlite-Li's `Inventory.Items.Where(i => i.Category == "ServerUse")`.
pub fn list_inventory_boosts(flash: &crate::flash::Flash) -> Vec<BoostEntry> {
    let Ok(items) = flash.call_json::<Vec<serde_json::Value>>(
        "getGameObject",
        &[FlashArg::from("world.myAvatar.items")],
    ) else {
        return Vec::new();
    };
    let mut boosts: Vec<BoostEntry> = Vec::new();
    for item in &items {
        if let Some(entry) = parse_boost_entry(item)
            && !boosts.iter().any(|b| b.id == entry.id)
        {
            boosts.push(entry);
        }
    }
    boosts.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    boosts
}

/// Maps a boost name to its `world.myAvatar.objData` countdown field,
/// matching Grimlite-Li's `Player.HasActiveBoost(string name)`.
fn boost_objdata_field(boost_name: &str) -> Option<&'static str> {
    let lower = boost_name.to_ascii_lowercase();
    if lower.contains("gold") {
        Some("iBoostG")
    } else if lower.contains("class") {
        Some("iBoostCP")
    } else if lower.contains("rep") {
        Some("iBoostRep")
    } else if lower.contains("xp") || lower.contains("exp") {
        Some("iBoostXP")
    } else {
        None
    }
}

fn is_boost_active_in_obj(obj_data: &serde_json::Value, boost_name: &str) -> bool {
    let Some(field) = boost_objdata_field(boost_name) else {
        return false;
    };
    obj_data
        .get(field)
        .and_then(parse_i64_value)
        .is_some_and(|secs| secs > 0)
}

/// Returns `true` when a boost matching `boost_name` currently has remaining time in
/// `world.myAvatar.objData`.
pub fn is_boost_active(flash: &crate::flash::Flash, boost_name: &str) -> bool {
    let Ok(obj_data) = flash.call_json::<serde_json::Value>(
        "getGameObject",
        &[FlashArg::from("world.myAvatar.objData")],
    ) else {
        return false;
    };
    is_boost_active_in_obj(&obj_data, boost_name)
}

/// Checks each configured boost: if not active and present in inventory, activates it via
/// `%xt%zm%serverUseItem%{room_id}%+%{item_id}%`.
pub fn check_and_use_boosts(bot: &crate::Bot, boosts: &[BoostEntry]) {
    if boosts.is_empty() {
        return;
    }
    let Some(flash) = bot.flash() else {
        return;
    };
    let room_id = bot.state.room_id();
    if room_id <= 0 {
        return;
    }
    let Ok(items) = flash.call_json::<Vec<serde_json::Value>>(
        "getGameObject",
        &[FlashArg::from("world.myAvatar.items")],
    ) else {
        return;
    };
    let obj_data = flash
        .call_json::<serde_json::Value>(
            "getGameObject",
            &[FlashArg::from("world.myAvatar.objData")],
        )
        .unwrap_or(serde_json::Value::Null);

    for boost in boosts {
        if is_boost_active_in_obj(&obj_data, &boost.name) {
            continue;
        }
        // Match by ItemID first when configured (> 0), else fall back to case-insensitive name.
        let inv_item = items.iter().find(|it| {
            if boost.id > 0 {
                it.get("ItemID")
                    .and_then(parse_i64_value)
                    .is_some_and(|id| id == i64::from(boost.id))
            } else {
                it.get("sName")
                    .and_then(|v| v.as_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(boost.name.trim()))
            }
        });
        let Some(inv_item) = inv_item else {
            continue;
        };
        let Some(item_id) = extract_item_id(inv_item) else {
            continue;
        };
        let display_name = inv_item
            .get("sName")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&boost.name);
        let _ = bot
            .capture
            .send_to_server(&format!("%xt%zm%serverUseItem%{room_id}%+%{item_id}%"));
        bot.logs
            .push_debug(format!("[Bot] Activated boost: {display_name} (ID {item_id})"));
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Returns `true` when `item` has category `sType == "Item"` (consumable: potion, scroll, tonic, elixir),
/// matching `Grimlite-Li` `CmdEquip.cs` (`item.Category == "Item"`).
fn is_consumable_item(item: &serde_json::Value) -> bool {
    item.get("sType")
        .and_then(|v| v.as_str())
        .is_some_and(|t| t.eq_ignore_ascii_case("Item"))
}

/// Returns `true` when `item` is a Tonic or Elixir (activated directly via `serverUseItem`).
fn is_tonic_or_elixir(item: &serde_json::Value) -> bool {
    item.get("sName").and_then(|v| v.as_str()).is_some_and(|n| {
        let lower = n.to_ascii_lowercase();
        lower.contains("tonic") || lower.contains("elixir")
    })
}

/// Finds `item_name` in `world.myAvatar.items` and calls `Player.EquipPotion(id, desc, file, name)`
/// until equipped (bounded to 6 attempts so missing items never hang).
pub fn equip_potion_by_name(flash: &crate::flash::Flash, item_name: &str) {
    let Some(item) = find_inventory_item(flash, item_name) else {
        return;
    };

    let Some(item_id) = extract_item_id(&item) else {
        return;
    };
    let desc = item
        .get("sDesc")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let file = item
        .get("sFile")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let name = item
        .get("sName")
        .and_then(|v| v.as_str())
        .unwrap_or(item_name);

    for _ in 0..6 {
        if flash
            .call_bool("isEquipped", &[FlashArg::from(name)])
            .unwrap_or(false)
        {
            break;
        }
        let _ = flash.call_bool(
            "equipPotion",
            &[
                FlashArg::from(item_id.as_str()),
                FlashArg::from(desc),
                FlashArg::from(file),
                FlashArg::from(name),
            ],
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

fn json_bool_field(val: &serde_json::Value, key: &str) -> bool {
    match val.get(key) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim();
            trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
        }
        _ => false,
    }
}

/// Filters `world.myAvatar.items` matching Grimlite-Li `BotManager.cs::BankingItems`:
/// `!IsEquipped && IsAcItem && Category != "Class" && Name.ToLower() != "treasure potion" && lstItems.Contains(Name)`.
pub fn filter_bankable_items(inv_items: &[serde_json::Value], wanted: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for item in inv_items {
        let name = item
            .get("sName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if name.is_empty() || name.eq_ignore_ascii_case("treasure potion") {
            continue;
        }
        let is_equipped = json_bool_field(item, "bEquip") || json_bool_field(item, "bEquipped");
        let is_ac = json_bool_field(item, "bCoins");
        let category = item
            .get("sType")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if is_equipped || !is_ac || category.eq_ignore_ascii_case("Class") {
            continue;
        }
        if wanted.iter().any(|w| w.trim().eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    }
    out
}

fn is_bank_cache_loaded(flash: &crate::flash::Flash) -> bool {
    flash
        .call_json::<Vec<serde_json::Value>>(
            "getGameObject",
            &[FlashArg::from("world.bankinfo.items")],
        )
        .is_ok_and(|items| !items.is_empty())
}

fn ensure_bank_loaded(
    bot: &std::sync::Arc<crate::Bot>,
    flash: &crate::flash::Flash,
    running: Option<&std::sync::atomic::AtomicBool>,
) {
    if is_bank_cache_loaded(flash) {
        return;
    }
    bot.logs.push_debug("[Bot] Loading bank items...");
    bot.spawn_flash_action("openBank", vec![]);
    for _ in 0..20 {
        if let Some(flag) = running
            && !flag.load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        if let Some(flag) = running {
            super::sleep_interruptible(150, flag);
        } else {
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        if is_bank_cache_loaded(flash) {
            return;
        }
    }
}

/// Transfers every item in `items` that exists in bank to inventory (250ms spacing),
/// loading the bank cache first if it is not yet populated.
/// Mirrors Grimlite-Li `BotManager.cs::UnBankItems`.
pub fn unbank_items(
    bot: &std::sync::Arc<crate::Bot>,
    items: &[String],
    running: Option<&std::sync::atomic::AtomicBool>,
) {
    if items.is_empty() || !bot.is_logged_in() {
        return;
    }
    let Some(flash) = bot.flash() else {
        return;
    };
    ensure_bank_loaded(bot, &flash, running);
    bot.logs.push_debug("[Bot] Unbanking items to inventory...");
    for item in items {
        if let Some(flag) = running
            && !flag.load(std::sync::atomic::Ordering::Acquire)
        {
            break;
        }
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let in_bank = flash
            .call_bool("hasBankItem", &[FlashArg::from(trimmed), FlashArg::from(1)])
            .unwrap_or(false);
        if !in_bank {
            continue;
        }
        let _ = flash.call_bool("transferToInv", &[FlashArg::from(trimmed)]);
        if let Some(flag) = running {
            super::sleep_interruptible(250, flag);
        } else {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    bot.logs.push_debug("[Bot] Unbanking done.");
}

/// Transfers eligible AC items listed in `items` from inventory to bank (100ms spacing),
/// mirroring Grimlite-Li `BotManager.cs::BankingItems`.
pub fn banking_items(bot: &crate::Bot, items: &[String]) {
    if items.is_empty() || !bot.is_logged_in() {
        return;
    }
    let Some(flash) = bot.flash() else {
        return;
    };
    bot.logs.push_debug("[Bot] Banking items from inventory...");
    let inv_items = flash
        .call_json::<Vec<serde_json::Value>>(
            "getGameObject",
            &[FlashArg::from("world.myAvatar.items")],
        )
        .unwrap_or_default();
    let to_bank = filter_bankable_items(&inv_items, items);
    for name in to_bank {
        let _ = flash.call_bool("transferToBank", &[FlashArg::from(name.as_str())]);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    bot.logs.push_debug("[Bot] Banking done.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn filters_bankable_items_matching_grimlite_li_rules() {
        let inv = vec![
            json!({"sName": "Void Highlord", "sType": "Class", "bCoins": 1, "bEquip": 0}),
            json!({"sName": "Treasure Potion", "sType": "Item", "bCoins": 1, "bEquip": 0}),
            json!({"sName": "Equipped Sword", "sType": "Sword", "bCoins": 1, "bEquip": 1}),
            json!({"sName": "Non-AC Helm", "sType": "Helm", "bCoins": 0, "bEquip": 0}),
            json!({"sName": "Unlisted AC Armor", "sType": "Armor", "bCoins": 1, "bEquip": 0}),
            json!({"sName": "Legion Token", "sType": "Item", "bCoins": 1, "bEquip": 0}),
            json!({"sName": "Necrotic Sword of Doom", "sType": "Sword", "bCoins": true, "bEquip": false}),
        ];
        let wanted = vec![
            "Void Highlord".to_string(),
            "Treasure Potion".to_string(),
            "Equipped Sword".to_string(),
            "Non-AC Helm".to_string(),
            "legion token".to_string(),
            "Necrotic Sword of Doom".to_string(),
        ];
        assert_eq!(
            filter_bankable_items(&inv, &wanted),
            vec!["Legion Token".to_string(), "Necrotic Sword of Doom".to_string()]
        );
    }

    #[test]
    fn maps_boost_names_to_objdata_fields() {
        assert_eq!(boost_objdata_field("DAILY XP Boost! (1 hr)"), Some("iBoostXP"));
        assert_eq!(boost_objdata_field("Experience Boost! (20 min)"), Some("iBoostXP"));
        assert_eq!(boost_objdata_field("Gold Boost! (1 hr)"), Some("iBoostG"));
        assert_eq!(boost_objdata_field("Class Points Boost! (1 hr)"), Some("iBoostCP"));
        assert_eq!(boost_objdata_field("Reputation Boost! (1 hr)"), Some("iBoostRep"));
        assert_eq!(boost_objdata_field("Rep Boost! (20 min)"), Some("iBoostRep"));
        assert_eq!(boost_objdata_field("Treasure Potion"), None);
    }

    #[test]
    fn detects_active_boost_from_objdata() {
        let obj = json!({
            "iBoostXP": 1200,
            "iBoostG": "0",
            "iBoostCP": 0,
            "iBoostRep": "45"
        });
        assert!(is_boost_active_in_obj(&obj, "DAILY XP Boost! (1 hr)"));
        assert!(!is_boost_active_in_obj(&obj, "Gold Boost! (1 hr)"));
        assert!(!is_boost_active_in_obj(&obj, "Class Points Boost! (1 hr)"));
        assert!(is_boost_active_in_obj(&obj, "Reputation Boost! (1 hr)"));
    }

    #[test]
    fn parses_only_server_use_items_as_boosts() {
        let xp = json!({
            "ItemID": 27555,
            "sName": "DAILY XP Boost! (1 hr)",
            "sType": "ServerUse"
        });
        let potion = json!({
            "ItemID": 1749,
            "sName": "Fate Tonic",
            "sType": "Item"
        });
        assert_eq!(
            parse_boost_entry(&xp),
            Some(BoostEntry {
                id: 27555,
                name: "DAILY XP Boost! (1 hr)".to_string(),
            })
        );
        assert_eq!(parse_boost_entry(&potion), None);
    }
}
