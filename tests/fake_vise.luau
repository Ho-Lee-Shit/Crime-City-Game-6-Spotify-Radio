-- A stand-in for the OFFICIAL VISE (0.8.0, sdk/luau/vise.d.luau): asking for anything it does not
-- have is an error, so a test fails the day a script leans on a private function again.
-- It also plays the .asi's part on "<app>:screen" / "<app>:glass". APP is set by the test.
utf8 = nil -- VISE's sandbox has no utf8 library

LOGS, EMITS, EV = {}, {}, {}
PRESSED, PAD = {}, {}
PHONE_OPEN, TILE, TILE_ID, LAUNCHED, REMOVED = false, nil, nil, false, nil
VK_NAMES = { [0x08] = "BACKSPACE", [0x0D] = "ENTER", [0x1B] = "ESCAPE", [0x20] = "SPACE", [0x25] = "LEFT", [0x26] = "UP", [0x27] = "RIGHT", [0x28] = "DOWN" }
TAKEN = {} -- stock pages already taken by another app
ASI = true -- the .asi answers (false: an .asi that cannot reach the phone's screen)
PICTURE, KEYS, PICTURES, NEWS = nil, 0, 0, 0 -- what the .asi was last told
DRAWN = {}
VIEW_W, VIEW_H = 1920, 1080
STORE = STORE or {} -- vise.storage, kept between games by VISE
PAD_INFO = { type = "xbox", backend = "xinput", name = "XInput Controller" }

local function strict(name, t)
    return setmetatable(t, { __index = function(_, k) error(name .. "." .. tostring(k) .. " is not in the official VISE", 2) end })
end
local noop = function() end
local in_hud = false
local function hud_only(f)
    return function(...)
        assert(in_hud, "this drawing call only works in an on_hud callback")
        return f(...)
    end
end

local function to_asi(p)
    local function tell(q) EV[APP .. ":glass"](q) end
    if p.hello then
        local w = {}
        for code = 32, 591 do table.insert(w, code .. ":3000,") end
        tell({ fonts = { regular = { table.concat(w, "", 1, 300), table.concat(w, "", 301) }, bold = { table.concat(w) } } })
    end
    if p.draw then
        local all, nodes = 0, 0
        for _, s in ipairs(p.draw) do
            assert(#s <= 4096, "a string over VISE's 4 KB")
            all += #s
            nodes += 1
        end
        assert(all < 32768 - 2048 and nodes < 500, "over VISE's event limits")
        PICTURE = table.concat(p.draw, "\n")
        PICTURES += 1
        for line in string.gmatch(PICTURE, "[^\n]+") do
            local kind = string.sub(line, 1, 1)
            local _, n = string.gsub(line, " ", "")
            local need = ({ r = 6, o = 7, l = 6, t = 6, i = 6 })[kind]
            assert(need and n >= need, "a shape the .asi cannot read: " .. line)
        end
    end
    if p.draw or p.keep then
        KEYS = p.keys
        NEWS += 1
        if ASI and p.phone ~= false then tell({ live = true, back = 0, keys = true, pads = true }) end
    end
    if p.off then
        PICTURE, KEYS = nil, 0
        tell({ live = false, back = 0, keys = true, pads = true })
    end
end

vise = strict("vise", {
    log = function(s) table.insert(LOGS, s) end,
    on_tick = function(f) TICK = f end,
    on_unload = function(f) UNLOAD = f end,
    events = strict("vise.events", {
        on = function(name, f) EV[name] = f end,
        emit = function(name, p)
            if name == APP .. ":screen" then return to_asi(p) end
            table.insert(EMITS, { name = name, p = p })
        end,
    }),
    input = strict("vise.input", {
        just_pressed = function(k) return PRESSED[k] == true end,
        pad_just_pressed = function(k) return PAD[k] == true end,
        is_key_down = function(vk)
            assert(type(vk) == "number")
            return PRESSED[vk] == true or PRESSED[VK_NAMES[vk]] == true
        end,
        pad_type = function() return PAD_INFO.type end,
        pad_backend = function() return PAD_INFO.backend end,
        pad_name = function() return PAD_INFO.name end,
    }),
    storage = strict("vise.storage", {
        get = function(k) assert(type(k) == "string"); return STORE[k] end,
        set = function(k, v) assert(type(k) == "string"); STORE[k] = v; return true end,
    }),
    ui = strict("vise.ui", {
        on_hud = function(f) HUD = function() in_hud = true; f(); in_hud = false end end,
        viewport_size = function() return VIEW_W, VIEW_H end,
        draw_rect = hud_only(noop), draw_rect_outline = hud_only(noop), draw_line = hud_only(noop),
        draw_text = hud_only(function(x, y, s) assert(type(s) == "string"); table.insert(DRAWN, s) end),
        draw_image = hud_only(function(path) assert(type(path) == "string"); return true end),
        measure_text = hud_only(function(s) return #s * 7, 14 end),
        load_font = function(path, size) assert(size >= 6 and size <= 128); return 1 end,
        push_clip_rect = hud_only(noop), pop_clip_rect = hud_only(noop),
    }),
    gameui = strict("vise.gameui", {
        available = function() return true end,
        picture_load = function(path, name) assert(type(path) == "string" and type(name) == "string"); return "123456789" end,
        phone = strict("vise.gameui.phone", {
            app_add = function(name, label, icon, stock)
                assert(icon == "123456789", "the tile needs its picture")
                if stock ~= nil and TAKEN[stock] then return false, "already_registered" end
                TILE, TILE_ID = { label = label, stock_id = stock }, 7
                return 7
            end,
            app_poll = function(id)
                assert(id == TILE_ID)
                if LAUNCHED then LAUNCHED = false; return id end
                return 0
            end,
            app_remove = function(id) REMOVED = id; return true end,
            is_open = function() return PHONE_OPEN end,
        }),
    }),
})
require = function(name) error("no library is needed any more: " .. name) end

-- one game tick with these keys held for that tick
function press(keys, pad)
    PRESSED, PAD = {}, {}
    if pad ~= nil then for _ = 1, 6 do TICK(1 / 30) end end -- from the keyboard to the gamepad
    for _, k in ipairs(keys or {}) do PRESSED[k] = true end
    for _, k in ipairs(pad or {}) do PAD[k] = true end
    TICK(1 / 30)
    PRESSED, PAD = {}, {}
end
-- a key with vise-mnk: the same press also comes as a gamepad button, on this tick and the next
function press_mnk(key, button)
    PRESSED, PAD = { [key] = true }, { [button] = true }
    TICK(1 / 30)
    PRESSED, PAD = {}, { [button] = true }
    TICK(1 / 30)
    PRESSED, PAD = {}, {}
    for _ = 1, 6 do TICK(1 / 30) end
end
-- the player chooses our tile on the phone
function launch()
    LAUNCHED = true
    TICK(1 / 30)
end
-- the texts on the 3D phone, else on the overlay
function frame()
    TICK(0.06)
    DRAWN = {}
    HUD()
    if PICTURE ~= nil then
        assert(#DRAWN == 0 or not ASI, "drawn twice: on the phone and on the overlay")
        local out = {}
        for line in string.gmatch(PICTURE, "[^\n]+") do
            local s = string.match(line, "^t %S+ %S+ %S+ %S+ %S+ (.*)$")
            if s then table.insert(out, s) end
        end
        return table.concat(out, "|")
    end
    return table.concat(DRAWN, "|")
end
function overlay() DRAWN = {}; HUD(); return table.concat(DRAWN, "|") end
function last_cmd() local e = EMITS[#EMITS]; return e and e.p and e.p.cmd end
function has(s, want) assert(string.find(s, want, 1, true), "no « " .. want .. " » in: " .. s) end
