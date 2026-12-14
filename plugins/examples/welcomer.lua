-- Grimlite-Ri Example Plugin: Welcomer
-- Install via: Plugins -> Plugin Manager -> Browse & Load...
--
-- Listens for incoming `initUserData` server packets when another player joins
-- the current room and sends a welcome chat message to the server via
-- `%xt%zm%message%{areaId}%{message}%zone%`.

plugin = {
    name = "Welcomer",
    author = "Grimlite-Ri",
    version = "1.1.0",
    description = "Welcomes arriving players using a rotating/random message list via XT zone chat",
    tick_ms = 500,
}

if math and math.randomseed and os and os.time then
    math.randomseed(os.time())
end

local welcomed_count = 0
local last_player = "(none)"
local status_text = "Idle"
local order_idx = 0

local DEFAULT_MESSAGES = {
    "Welcome {PLAYER} (Lv.{LEVEL})! Happy {DAY}!",
    "Hey {PLAYER}, glad to see you here!",
    "Yo {PLAYER}! Enjoy your {DAY} grind!",
}

local messages = {}
local saved_pick_mode = "Order"

local function load_persisted_state()
    local saved = storage and storage.get("messages")
    if type(saved) == "table" then
        messages = {}
        for _, item in ipairs(saved) do
            if type(item) == "string" then
                messages[#messages + 1] = item
            end
        end
    else
        messages = {}
        for i, item in ipairs(DEFAULT_MESSAGES) do
            messages[i] = item
        end
    end

    local mode = storage and storage.get("pick_mode")
    if mode == "Order" or mode == "Random" then
        saved_pick_mode = mode
    end
end

local function save_messages()
    if storage then
        storage.set("messages", messages)
    end
end

load_persisted_state()

local function trim(s)
    return (s or ""):match("^%s*(.-)%s*$")
end

local function extract_json_string(raw, key)
    local pattern = '"' .. key .. '"%s*:%s*"'
    local _, start_pos = raw:find(pattern)
    if not start_pos then
        return nil
    end
    local i = start_pos + 1
    local len = #raw
    local chars = {}
    while i <= len do
        local ch = raw:sub(i, i)
        if ch == "\\" and i < len then
            chars[#chars + 1] = raw:sub(i + 1, i + 1)
            i = i + 2
        elseif ch == '"' then
            break
        else
            chars[#chars + 1] = ch
            i = i + 1
        end
    end
    return table.concat(chars)
end

local function extract_json_int(raw, key)
    local val = raw:match('"' .. key .. '"%s*:%s*(-?%d+)')
    return val and tonumber(val) or nil
end

local function is_init_user_data(raw)
    -- Match `"cmd":"initUserData"` specifically (not `"initUserDatas"`).
    return raw:find('"cmd"%s*:%s*"initUserData"') ~= nil
end

local function next_template()
    if #messages == 0 then
        return "Welcome {PLAYER}!"
    end
    local mode = ui_state.get("pick_mode") or saved_pick_mode
    if mode == "Random" and math and math.random then
        return messages[math.random(1, #messages)]
    end
    order_idx = (order_idx % #messages) + 1
    return messages[order_idx]
end

local function format_welcome(template, username, level)
    local msg = trim(template)
    if msg == "" then
        msg = "Welcome {PLAYER}!"
    end
    local day_name = (os and os.date and os.date("%A")) or "Today"
    local time_str = (os and os.date and os.date("%H:%M")) or "00:00"
    local my_name = (player.is_logged_in() and player.username()) or ""

    msg = msg:gsub("{PLAYER}", username)
    msg = msg:gsub("{LEVEL}", tostring(level or 0))
    msg = msg:gsub("{DAY}", day_name)
    msg = msg:gsub("{TIME}", time_str)
    msg = msg:gsub("{ME}", my_name)
    return msg
end

local function send_zone_chat(msg)
    if not player.is_logged_in() then
        return false
    end
    -- Strip '%' so message content cannot break XT packet framing.
    local safe_msg = msg:gsub("%%", "")
    packet.send_server("%xt%zm%message%1%" .. safe_msg .. "%zone%")
    return true
end

local function remove_message(idx)
    if idx >= 1 and idx <= #messages then
        table.remove(messages, idx)
        if order_idx > #messages then
            order_idx = 0
        end
        save_messages()
        status_text = "Removed message #" .. tostring(idx)
    end
end

function ui()
    local list_items = {}
    if #messages == 0 then
        list_items[#list_items + 1] = {
            type = "label",
            text = "List empty (fallback: Welcome {PLAYER}!)",
            muted = true,
        }
    else
        for i, text in ipairs(messages) do
            local fn_name = "on_remove_" .. tostring(i)
            _G[fn_name] = function()
                remove_message(i)
            end
            list_items[#list_items + 1] = {
                type = "row",
                items = {
                    { type = "button", label = "x", danger = true, on_click = fn_name, width = 24 },
                    { type = "label", text = tostring(i) .. ". " .. text },
                }
            }
        end
    end

    local msg_items = {
        { type = "label", text = "Vars: {PLAYER}, {LEVEL}, {DAY}, {TIME}, {ME}", muted = true },
        {
            type = "row",
            items = {
                { type = "input", id = "new_msg", hint = "Add welcome message...", default = "", width = 186 },
                { type = "button", label = "+ Add", primary = true, on_click = "on_add_msg", width = 62 },
            }
        },
        {
            type = "row",
            items = {
                {
                    type = "segmented",
                    id = "pick_mode",
                    options = { "Order", "Random" },
                    default = saved_pick_mode,
                    on_change = "on_mode_changed",
                    width = 152
                },
                { type = "button", label = "Test Chat", on_click = "on_test_chat", width = 84 },
            }
        },
        { type = "list", id = "msg_list", height = 96, on_reorder = "on_reorder_msgs", items = list_items },
    }

    return {
        { type = "card", title = "Messages (" .. tostring(#messages) .. ")", items = msg_items },
        {
            type = "card",
            title = "Welcomer",
            items = {
                {
                    type = "row",
                    items = {
                        {
                            type = "toggle",
                            id = "enabled",
                            label_off = "Enable Welcomer",
                            label_on = "Welcomer: ON",
                            default = false,
                            on_change = "on_toggle_enabled",
                            full_width = false
                        },
                        { type = "button", label = "Reset", danger = true, on_click = "on_reset", width = 62 },
                    }
                },
                { type = "separator" },
                { type = "label", text = "Welcomed: " .. tostring(welcomed_count), strong = true },
                { type = "label", text = "Last Player: " .. last_player, muted = true },
                { type = "label", text = "Status: " .. status_text, muted = true },
            }
        },
    }
end

function on_mode_changed(mode)
    if mode == "Order" or mode == "Random" then
        saved_pick_mode = mode
        if storage then
            storage.set("pick_mode", mode)
        end
    end
end

function on_add_msg()
    local text = trim(ui_state.get("new_msg"))
    if text == "" then
        return
    end
    messages[#messages + 1] = text
    ui_state.set("new_msg", "")
    save_messages()
    status_text = "Added message #" .. tostring(#messages)
end

function on_reorder_msgs(from_idx, to_idx)
    if from_idx < 1 or from_idx > #messages or to_idx < 1 or to_idx > #messages or from_idx == to_idx then
        return
    end
    local item = table.remove(messages, from_idx)
    table.insert(messages, to_idx, item)
    save_messages()
    status_text = "Moved #" .. tostring(from_idx) .. " -> #" .. tostring(to_idx)
end

function on_toggle_enabled(enabled)
    if enabled then
        if not player.is_logged_in() then
            ui_state.set("enabled", false)
            status_text = "Not logged in"
            return
        end
        status_text = "Listening for initUserData..."
        log("Welcomer enabled")
    else
        status_text = "Stopped"
    end
end

function on_test_chat()
    local me = (player.is_logged_in() and player.username()) or "Adventurer"
    local lv = (player.is_logged_in() and player.level()) or 1
    local msg = format_welcome(next_template(), me, lv)
    if send_zone_chat(msg) then
        status_text = "Sent test: " .. msg
        log("Test chat: " .. msg)
    elseif not player.is_logged_in() then
        status_text = "Not logged in"
    end
end

function on_reset()
    welcomed_count = 0
    order_idx = 0
    last_player = "(none)"
    status_text = "Counter reset"
end

function on_tick()
    if not ui_state.get("enabled") then
        return
    end
    if not player.is_logged_in() then
        ui_state.set("enabled", false)
        status_text = "Disconnected"
    end
end

function on_packet(direction, raw)
    if direction ~= "in" or not ui_state.get("enabled") then
        return
    end
    if not is_init_user_data(raw) then
        return
    end

    local username = extract_json_string(raw, "strUsername")
    if not username or username == "" then
        return
    end

    -- Always ignore our own username.
    local me = player.username() or ""
    if me ~= "" and username:lower() == me:lower() then
        return
    end

    local level = extract_json_int(raw, "intLevel") or 0
    local msg = format_welcome(next_template(), username, level)

    if send_zone_chat(msg) then
        welcomed_count = welcomed_count + 1
        last_player = username .. " (Lv." .. tostring(level) .. ")"
        status_text = "Welcomed " .. username
        log("Welcomed " .. username .. ": " .. msg)
    end
end
