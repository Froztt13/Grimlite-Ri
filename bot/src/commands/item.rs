//! Item, Shop, Bank, and Drop commands
//! (aligned with Grimlite-Li `Grimoire/Botting/Commands/Item/`).

use super::CommandContext;
use crate::gbot::BotCommand;
use crate::host::FlashArg;

pub fn execute(ctx: &mut CommandContext<'_>, cmd: &BotCommand) -> usize {
    match cmd {
        BotCommand::GetDrop { item_name } => {
            let name = ctx.resolve(item_name);
            let room_id = ctx.bot.state.room_id();
            for drop in ctx.bot.state.drop_list() {
                if drop.name.eq_ignore_ascii_case(&name) {
                    let _ = ctx
                        .bot
                        .capture
                        .send_to_server(&format!("%xt%zm%getDrop%{room_id}%{}%", drop.id));
                }
            }
            ctx.sleep(500);
        }
        BotCommand::LoadShop { shop_id } => {
            ctx.exit_combat_in_place(500);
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
            ctx.exit_combat_in_place(500);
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
                ctx.exit_combat_in_place(500);
                let _ = ctx
                    .flash
                    .call_bool("sellItem", &[FlashArg::from(item.as_str())]);
                ctx.sleep(600);
            }
        }
        BotCommand::Equip { item_name } => {
            let item = ctx.resolve(item_name);
            ctx.exit_combat_in_place(500);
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
            ctx.exit_combat_in_place(500);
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
            } else if *add {
                if !ctx
                    .config
                    .drops
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(trimmed))
                {
                    ctx.config.drops.push(trimmed.to_string());
                }
            } else {
                ctx.config
                    .drops
                    .retain(|d| !d.eq_ignore_ascii_case(trimmed));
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
