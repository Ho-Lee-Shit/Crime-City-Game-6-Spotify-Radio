-- Spotify phone app for GTA VI (VISE). Draws the app on the phone screen; the
-- Spotify work is done by plugins/spotify_phone.asi through the event bus:
--   we emit  "spotify:cmd"   { cmd = "...", ... }
--   we get   "spotify:state" / "spotify:list" / "spotify:error"
-- Sound is the game's only: it plays through the Spotify radio station
-- (earbuds on foot, car radio) of the bundled vi_radio.asi, never on the PC.
-- enable_overlay = true in vise.ini is only for the fallback (the phone's 3D screen not found).
--
-- Controls: D-pad left/right = buttons, up/down = volume (player) or list,
-- A / Enter = select, B / Backspace = back. The app opens from its tile on the phone.
-- The player's buttons go round: ← from shuffle reaches the gear (settings), the progress bar and the heart.

local VERSION = "1.3.2"
-- State is read locally by the .asi (Windows media controls, < 1 ms, no
-- network), so polling only while the app is open costs next to nothing.
local POLL_SECONDS = 1.5
local LOW_VOLUME = 80 -- Spotify's own volume under this is said on the player
local DIR = "spotify_phone/"
local LOGO = DIR .. "icon.png"
-- The Spotify tile is a tile of its own that opens a real phone app page (the stock
-- Weather app's), which the app then covers. The game then knows an app is open:
-- B goes back to the home natively and the home's buttons stay with the app.
-- 0 = the old overlay tile (no native page).
local NATIVE_PAGE_APP = 0x5E18DE2B -- Météo

-- Colours are built once: nothing is allocated per frame.
local GREEN = { 0.12, 0.84, 0.38, 1 }
local RED = { 1, 0.28, 0.28, 1 }
local WHITE = { 1, 1, 1, 1 }
local BLACK = { 0, 0, 0, 1 }
local GREY = { 0.70, 0.70, 0.70, 1 }
local DIM = { 0.33, 0.33, 0.33, 1 }
local BG = { 0.07, 0.07, 0.07, 0.98 }
local BG_FULL = { 0.07, 0.07, 0.07, 1 }
local CARD = { 0.16, 0.16, 0.16, 1 }
local SEL = { 1, 1, 1, 0.09 }
local LIKED = { 0.29, 0.20, 0.84, 1 }
local TOAST_BG = { 0.20, 0.20, 0.20, 0.97 }
local GLOW = {} -- soft green wash at the top of the player
for i = 0, 9 do
    GLOW[i + 1] = { 0.11, 0.42, 0.24, 0.30 * (1 - i / 10) }
end
local BUTTON_X = { 0.04, 0.27, 0.5, 0.73, 0.96 } -- the player's five round buttons, fraction of the width
-- Everything the player can select, in the order of ← and →
local B_SHUFFLE, B_PREV, B_PLAY, B_NEXT, B_REPEAT, B_LIBRARY, B_QUEUE, B_LIKE, B_SEEK, B_GEAR = 1, 2, 3, 4, 5, 6, 7, 8, 9, 10

-- ---------------------------------------------------------------- state --

local st: any = { logged_in = false, spotify = true, playing = false, title = "", artist = "", cover = "",
    progress_ms = 0, duration_ms = 0, shuffle = false, repeat_mode = "off", volume = -1, routed = false, radio_mod = true }
local st_at = 0.0 -- clock when st arrived, to move the progress bar between polls
local clock = 0.0
local visible = false
local native_page = false -- shown over a real app page opened from the tile
local screen = "player" -- player | seek (the player, on its bar) | library | tracks | queue | login | search | results | settings
local focus = B_PLAY
local seek_left = 0.0 -- a new position is sent once ← → rest for a moment
local queue: { any } = {}
local queue_sel = 1
local library: { any } = {}
local lib_sel = 1
local tracks: { any } = {}
local tracks_sel = 1
local tracks_ctx = ""
local tracks_name = ""
local toast = ""
local toast_left = 0.0
local vol_left = 0.0
local poll_left = 0.0
local loading = false

-- search: typed on the keyboard, or with the on-screen keyboard on a gamepad
local SEARCH_ROW = { name = "Rechercher", sub = "Un titre, un artiste", search = true }
local KEYS = {
    { "a", "b", "c", "d", "e", "f", "g", "h", "i", "j" },
    { "k", "l", "m", "n", "o", "p", "q", "r", "s", "t" },
    { "u", "v", "w", "x", "y", "z", "0", "1", "2", "3" },
    { "4", "5", "6", "7", "8", "9", "esp", "OK" }, -- OK fills the three remaining key cells
}
local MAX_QUERY = 40
local query = ""
local kx, ky = 1, 1
local results: { any } = {}
local res_sel = 1

local function cmd(name: string, extra: { [string]: any }?)
    local p: { [string]: any } = extra or {}
    p.cmd = name
    vise.events.emit("spotify:cmd", p)
end

local function say(msg: string)
    toast = msg
    toast_left = 4.0
end

-- ---------------------------------------------------------------- language --

-- Chosen in the settings (gear), kept by VISE between games (vise.storage). English unless the
-- player picks French. L(fr, en) returns one of two constant strings: nothing is built per frame.
local lang = "en"
do
    local ok, v = pcall(function()
        return vise.storage.get("lang")
    end)
    if ok and (v == "fr" or v == "en") then
        lang = v
    end
end

local function L(fr: string, en: string): string
    return if lang == "fr" then fr else en
end

local function set_lang(v: string)
    lang = v
    pcall(function()
        vise.storage.set("lang", v)
    end)
end

-- Keys kept from the game while the app uses them (settings). Off = the .asi never touches how
-- the launcher reads the keyboard and pads: for other mods that do the same (compatibility).
local block_keys = true
do
    local ok, v = pcall(function()
        return vise.storage.get("block_keys")
    end)
    if ok and v == false then
        block_keys = false
    end
end

-- The station louder than the game's own ones, in dB (settings): for a PC where it stays quiet.
local boost = 0
do
    local ok, v = pcall(function()
        return vise.storage.get("boost")
    end)
    if ok and (v == 3 or v == 6 or v == 9) then
        boost = v
    end
end

-- Bass boost (settings), in dB from 0 (bypass) to +12, in 2 dB steps. Saved independently for the two outputs:
-- car speakers and headphones / earbuds. The DSP itself lives in vi_radio's station injector.
local bass_car, bass_earbuds = 0, 0
-- Party mode: car-speaker audio heard while outside the vehicle, with oversampled true-peak limiting.
local party_mode = false
do
    local ok, v = pcall(function()
        return vise.storage.get("bass_car")
    end)
    if ok and type(v) == "number" and v >= 0 and v <= 12 and v % 2 == 0 then
        bass_car = v
    end
    ok, v = pcall(function()
        return vise.storage.get("bass_earbuds")
    end)
    if ok and type(v) == "number" and v >= 0 and v <= 12 and v % 2 == 0 then
        bass_earbuds = v
    end
    ok, v = pcall(function()
        return vise.storage.get("party_mode")
    end)
    party_mode = ok and v == true
end

local function send_sound_settings()
    cmd("boost", { db = boost })
    cmd("bass", { car = bass_car, earbuds = bass_earbuds })
    cmd("party", { on = party_mode })
end

-- The .asi writes its messages in French: the known ones are put into English here.
local BRIDGE_EN: { { string } } = {
    { "^Mets tes écouteurs ou la radio sur Spotify", "Put your earbuds or the car radio on the Spotify station" },
    { "^vi_radio%.asi %(version fournie%) introuvable", "vi_radio.asi (the one in this mod) not found" },
    { "^Refusé: Premium requis ou playlist d'un autre compte", "Refused: Premium needed, or another account's playlist" },
    { "^Aucun appareil: ouvre Spotify sur ton PC", "No device: open Spotify on your PC" },
    { "^Compte non relié : Bibliothèque > Se connecter", "Account not linked: Library > Sign in" },
    { "^Compte relié", "Account linked" },
    { "^Relie ton compte à nouveau : Paramètres > Compte Spotify", "Link your account again: Settings > Spotify account" },
    { "^Titre pas reconnu par Spotify, réessaie", "Song not recognised by Spotify, try again" },
    { "^Continue dans le navigateur %(Alt%+Tab%)", "Go on in your browser (Alt+Tab)" },
    { "^connexion expirée", "Sign-in timed out" },
    { "^erreur interne", "Internal error" },
    { "^commande inconnue", "Unknown command" },
    { "^réseau", "Network" },
    { "^navigateur", "Browser" },
    { "^erreur", "Error" },
}

local function bridge_text(msg: string): string
    if lang == "fr" then
        return msg
    end
    for _, t in ipairs(BRIDGE_EN) do
        local s, n = string.gsub(msg, t[1], t[2], 1)
        if n > 0 then
            return s
        end
    end
    return msg
end

-- ---------------------------------------------------------------- draw helpers --

-- Where the drawing goes: VISE's overlay (the fallback), or `rec`, the list
-- of shapes the .asi turns into the picture on the 3D phone. Only official VISE functions are
-- used in this script; the 3D phone and the keys kept from the game are the .asi's (src/phone).
local rec: { string }? = nil
-- Fonts on the 3D phone: the .asi draws them (Segoe UI) and gives each letter's width, in
-- 1/10000 of the font size. These ids never meet VISE's own.
local PHONE_W, PHONE_H = 512, 1024
local PHONE_FONTS: any = { title = 9001, body = 9002, row = 9003, small = 9004, smallb = 9005 }
local FONT_INFO: { [number]: { size: number, bold: boolean } } = {
    [9001] = { size = 44, bold = true },
    [9002] = { size = 30, bold = false },
    [9003] = { size = 28, bold = true },
    [9004] = { size = 24, bold = false },
    [9005] = { size = 22, bold = true },
}
local letter_widths: { [boolean]: { [number]: number } } = { [true] = {}, [false] = {} }

-- Width of a text. VISE's sandbox has no utf8 library: the letters are decoded by hand.
local function measure(s: string, f: number?): number
    local info = if f ~= nil then FONT_INFO[f] else nil
    if info == nil then
        return (vise.ui.measure_text(s, f))
    end
    local widths = letter_widths[info.bold]
    local sum, i, n = 0, 1, #s
    while i <= n do
        local b = string.byte(s, i)
        local code, len = b, 1
        if b >= 0xF0 then
            code, len = b - 0xF0, 4
        elseif b >= 0xE0 then
            code, len = b - 0xE0, 3
        elseif b >= 0xC0 then
            code, len = b - 0xC0, 2
        end
        for k = 1, len - 1 do
            code = code * 64 + (string.byte(s, i + k) or 0x80) % 64
        end
        sum += widths[code] or 5000
        i += len
    end
    return sum * info.size / 10000
end

local hex_of: { [any]: string } = {} -- the colours are the constant tables above
local function hex4(r: number, g: number, b: number, a: number): string
    return string.format("%02x%02x%02x%02x", math.floor(r * 255 + 0.5), math.floor(g * 255 + 0.5),
        math.floor(b * 255 + 0.5), math.floor(a * 255 + 0.5))
end
local function hex(c: { number }): string
    local h = hex_of[c]
    if h == nil then
        h = hex4(c[1], c[2], c[3], c[4])
        hex_of[c] = h
    end
    return h
end

local function outline(x: number, y: number, w: number, h: number, r: number, g: number, b: number, a: number,
    round: number, thick: number)
    if rec ~= nil then
        table.insert(rec, string.format("o %.1f %.1f %.1f %.1f %s %.1f %.1f", x, y, w, h, hex4(r, g, b, a), round, thick))
    else
        vise.ui.draw_rect_outline(x, y, w, h, r, g, b, a, round, thick)
    end
end

local function image(file: string, x: number, y: number, w: number, h: number, a: number): boolean
    if rec ~= nil then
        table.insert(rec, string.format("i %.1f %.1f %.1f %.1f %.2f %s", x, y, w, h, a, file))
        return true
    end
    return vise.ui.draw_image(file, x, y, w, h, 1, 1, 1, a)
end

-- Fonts for the current phone size, loaded once per size (a missing font file
-- is retried every 2 s, not every frame). nil = the overlay's default font.
local F: any = {}
local fonts_h = -1
local fonts_retry = 0.0
local fit_cache: { [string]: { [number]: string } } = {}
local fit_count = 0

local function fonts_for(H: number)
    if rec ~= nil then
        F = PHONE_FONTS
        fonts_h = -1
        return F
    end
    local ok = F.title ~= nil and F.body ~= nil and F.row ~= nil and F.small ~= nil and F.smallb ~= nil
    if H == fonts_h and (ok or clock < fonts_retry) then
        return F
    end
    local function load(file: string, k: number): number?
        return vise.ui.load_font(DIR .. "fonts/" .. file, math.floor(H * k))
    end
    F = {
        title = load("segoeuib.ttf", 0.043),
        body = load("segoeui.ttf", 0.030),
        row = load("segoeuib.ttf", 0.028),
        small = load("segoeui.ttf", 0.024),
        smallb = load("segoeuib.ttf", 0.022),
    }
    fonts_h = H
    fonts_retry = clock + 2.0
    fit_cache = {} -- text widths change with the fonts
    fit_count = 0
    return F
end

local function rect(x: number, y: number, w: number, h: number, c: { number }, r: number?)
    if rec ~= nil then
        if w > 0 and h > 0 then
            table.insert(rec, string.format("r %.1f %.1f %.1f %.1f %s %.1f", x, y, w, h, hex(c), r or 0))
        end
        return
    end
    vise.ui.draw_rect(x, y, w, h, c[1], c[2], c[3], c[4], r)
end

local function line(x1: number, y1: number, x2: number, y2: number, c: { number }, t: number?)
    if rec ~= nil then
        table.insert(rec, string.format("l %.1f %.1f %.1f %.1f %s %.1f", x1, y1, x2, y2, hex(c), t or 1))
        return
    end
    vise.ui.draw_line(x1, y1, x2, y2, c[1], c[2], c[3], c[4], t)
end

-- align: 0 left, 1 centre, 2 right
local function text(x: number, y: number, s: string, c: { number }, f: number?, align: number?)
    if align == 1 or align == 2 then
        local w = measure(s, f)
        x -= if align == 1 then w / 2 else w
    end
    if rec ~= nil then
        local info = FONT_INFO[f or 9004] or FONT_INFO[9004]
        table.insert(rec, string.format("t %.1f %.1f %d %d %s ", x, y, info.size, if info.bold then 1 else 0, hex(c))
            .. (string.gsub(s, "%c", " ")))
        return
    end
    vise.ui.draw_text(x, y, s, c[1], c[2], c[3], c[4], f)
end

-- Shorten s with "..." until it fits maxw (never splits a UTF-8 character).
-- Measured once per text and width, then cached (no string building per frame).
local function fit(s: any, f: number?, maxw: number): string
    local t = if type(s) == "string" then s else tostring(s or "")
    local k = (f or 0) * 100000 + math.floor(maxw)
    local per = fit_cache[t]
    if per ~= nil and per[k] ~= nil then
        return per[k]
    end
    if per == nil then
        if fit_count > 400 then -- songs come and go: keep the cache small
            fit_cache = {}
            fit_count = 0
        end
        per = {}
        fit_cache[t] = per
        fit_count += 1
    end
    local out = t
    if measure(t, f) > maxw then
        local n = #t
        out = ""
        while n > 1 do
            n -= 1
            while n > 1 and bit32.band(string.byte(t, n + 1) or 0, 0xC0) == 0x80 do
                n -= 1
            end
            local cand = string.sub(t, 1, n) .. "..."
            if measure(cand, f) <= maxw then
                out = cand
                break
            end
        end
    end
    per[k] = out
    return out
end

-- A message on two lines at most, cut at a space; the second line is shortened with "..." if
-- needed. Worked out once per message and width.
local wrap_cache: { [string]: { string } } = {}
local wrap_count = 0
local function wrap2(s: string, f: number?, maxw: number): (string, string)
    local key = s .. "\0" .. tostring(f) .. "\0" .. tostring(math.floor(maxw))
    local hit = wrap_cache[key]
    if hit ~= nil then
        return hit[1], hit[2]
    end
    local a, b = s, ""
    if measure(s, f) > maxw then
        a = ""
        local cut = 0
        for i = 1, #s do
            if string.sub(s, i, i) == " " then
                if measure(string.sub(s, 1, i - 1), f) <= maxw then
                    cut = i
                else
                    break
                end
            end
        end
        if cut > 0 then
            a, b = string.sub(s, 1, cut - 1), fit(string.sub(s, cut + 1), f, maxw)
        else
            a = fit(s, f, maxw)
        end
    end
    if wrap_count > 50 then
        wrap_cache, wrap_count = {}, 0
    end
    wrap_cache[key] = { a, b }
    wrap_count += 1
    return a, b
end

-- Filled triangle from 1px lines, pointing right (or left).
local function tri(x: number, y: number, w: number, h: number, c: { number }, left: boolean?)
    for i = 0, math.floor(h) do
        local len = w * (1 - math.abs(i - h / 2) / (h / 2))
        if left then
            line(x + w - len, y + i, x + w, y + i, c, 1.5)
        else
            line(x, y + i, x + len, y + i, c, 1.5)
        end
    end
end

local function icon_play(cx: number, cy: number, s: number, c: { number })
    tri(cx - s * 0.32, cy - s / 2, s * 0.85, s, c)
end

local function icon_pause(cx: number, cy: number, s: number, c: { number })
    rect(cx - s * 0.38, cy - s / 2, s * 0.26, s, c, 1)
    rect(cx + s * 0.12, cy - s / 2, s * 0.26, s, c, 1)
end

local function icon_skip(cx: number, cy: number, s: number, c: { number }, back: boolean)
    if back then
        rect(cx - s / 2, cy - s / 2, s * 0.14, s, c, 1)
        tri(cx - s * 0.36, cy - s / 2, s * 0.86, s, c, true)
    else
        tri(cx - s / 2, cy - s / 2, s * 0.86, s, c)
        rect(cx + s * 0.36, cy - s / 2, s * 0.14, s, c, 1)
    end
end

local function icon_shuffle(cx: number, cy: number, s: number, c: { number })
    local h = s * 0.35
    line(cx - s / 2, cy - h, cx + s / 2, cy + h, c, 2)
    line(cx - s / 2, cy + h, cx + s / 2, cy - h, c, 2)
    local ex, a = cx + s / 2, s * 0.22
    line(ex, cy - h, ex - a, cy - h, c, 2)
    line(ex, cy - h, ex, cy - h + a, c, 2)
    line(ex, cy + h, ex - a, cy + h, c, 2)
    line(ex, cy + h, ex, cy + h - a, c, 2)
end

local function icon_library(cx: number, cy: number, s: number, c: { number })
    rect(cx - s / 2, cy - s / 2, s * 0.16, s, c, 1)
    rect(cx - s * 0.16, cy - s / 2, s * 0.16, s, c, 1)
    line(cx + s * 0.12, cy - s / 2 + 1, cx + s / 2, cy + s / 2, c, s * 0.16)
end

local function icon_repeat(cx: number, cy: number, s: number, c: { number }, one: boolean)
    local w, h, a = s, s * 0.62, s * 0.2
    outline(cx - w / 2, cy - h / 2, w, h, c[1], c[2], c[3], c[4], h * 0.4, 2)
    tri(cx - a * 0.4, cy - h / 2 - a, a * 1.3, a * 2, c)
    tri(cx - a * 0.9, cy + h / 2 - a, a * 1.3, a * 2, c, true)
    if one then
        local bx, by, r = cx + w * 0.55, cy - h * 0.6, s * 0.4
        rect(bx - r - 2, by - r - 2, 2 * r + 4, 2 * r + 4, BG_FULL, r + 2)
        rect(bx - r, by - r, 2 * r, 2 * r, GREEN, r)
        text(bx, by - s * 0.41, "1", BLACK, F.smallb, 1)
    end
end

local function icon_queue(cx: number, cy: number, s: number, c: { number })
    tri(cx - s / 2, cy - s * 0.5, s * 0.34, s * 0.4, c)
    line(cx - s * 0.02, cy - s * 0.3, cx + s / 2, cy - s * 0.3, c, 2.5)
    line(cx - s / 2, cy + s * 0.12, cx + s / 2, cy + s * 0.12, c, 2.5)
    line(cx - s / 2, cy + s * 0.46, cx + s / 2, cy + s * 0.46, c, 2.5)
end

-- Two discs and a point; `hole`: only its edge, on the app's background.
local function icon_heart(cx: number, cy: number, s: number, c: { number }, hole: boolean)
    local function heart(k: number, col: { number })
        local r = k * 0.27
        rect(cx - 2 * r, cy - k * 0.42, 2 * r + 0.5, 2 * r, col, r)
        rect(cx - 0.5, cy - k * 0.42, 2 * r + 0.5, 2 * r, col, r)
        local top, h = cy - k * 0.42 + r * 1.25, k * 0.62
        for i = 0, math.floor(h) do
            local half = 1.94 * r * (1 - i / h)
            line(cx - half, top + i, cx + half, top + i, col, 2.2)
        end
    end
    heart(s, c)
    if hole then
        heart(s * 0.74, BG_FULL)
    end
end

-- The settings gear: eight teeth around a ring.
local GEAR_DIR: { { number } } = {}
for i = 0, 7 do
    GEAR_DIR[i + 1] = { math.cos(i * math.pi / 4), math.sin(i * math.pi / 4) }
end
local function icon_gear(cx: number, cy: number, s: number, c: { number })
    local r = s * 0.30
    for _, d in ipairs(GEAR_DIR) do
        line(cx + d[1] * r, cy + d[2] * r, cx + d[1] * s * 0.5, cy + d[2] * s * 0.5, c, s * 0.17)
    end
    outline(cx - r, cy - r, 2 * r, 2 * r, c[1], c[2], c[3], c[4], r, s * 0.15)
end

local function mmss(ms: number): string
    local sec = math.max(0, math.floor(ms / 1000))
    return string.format("%d:%02d", sec // 60, sec % 60)
end

-- ---------------------------------------------------------------- screens --

local function draw_player(X: number, Y: number, W: number, H: number)
    local pad = W * 0.07
    local f_title, f_body, f_small, f_smallb = F.title, F.body, F.small, F.smallb

    -- soft green glow at the top, like Spotify's colour wash
    for i = 1, 10 do
        rect(X, Y + (i - 1) * H * 0.05, W, H * 0.05, GLOW[i])
    end

    -- top bar
    line(X + pad, Y + 16, X + pad + 7, Y + 23, WHITE, 2)
    line(X + pad + 7, Y + 23, X + pad + 14, Y + 16, WHITE, 2)
    text(X + W / 2, Y + 8, L("LECTURE EN COURS", "NOW PLAYING"), GREY, f_smallb, 1)
    text(X + W / 2, Y + 8 + H * 0.03, if st.routed then L("Son du jeu", "Game sound") else L("Aucun son", "No sound"),
        WHITE, f_small, 1)
    -- settings gear, top right
    local gx, gy, gs = X + W - pad - 12, Y + 30, W * 0.06
    icon_gear(gx, gy, gs, if focus == B_GEAR then GREEN else WHITE)
    if focus == B_GEAR then
        local gr = gs * 0.85
        outline(gx - gr, gy - gr, 2 * gr, 2 * gr, GREEN[1], GREEN[2], GREEN[3], 1, gr, 2)
    end

    -- cover
    local cs = math.min(W - 2 * pad, H * 0.50)
    local cx0, cy0 = X + (W - cs) / 2, Y + H * 0.10
    if st.cover == "" or not image(st.cover, cx0, cy0, cs, cs, 1) then
        rect(cx0, cy0, cs, cs, CARD, 6)
        image(LOGO, cx0 + cs * 0.32, cy0 + cs * 0.32, cs * 0.36, cs * 0.36, 0.9)
    end

    -- title, artist
    local tx, tw = X + pad, W - 2 * pad
    local ty = cy0 + cs + H * 0.03
    local title = if not st.spotify then L("Lance Spotify sur ton PC", "Open Spotify on your PC")
        elseif st.title ~= "" then st.title
        else L("Rien en lecture", "Nothing playing")
    local hs = W * 0.075 -- the heart, right of the title
    local hx, hy = tx + tw - hs / 2, ty + H * 0.042
    text(tx, ty, fit(title, f_title, tw - hs * 1.7), WHITE, f_title)
    text(tx, ty + H * 0.052, fit(st.artist, f_body, tw - hs * 1.7), GREY, f_body)
    icon_heart(hx, hy, hs, if st.liked then GREEN else WHITE, not st.liked)
    if focus == B_LIKE then
        outline(hx - hs * 0.8, hy - hs * 0.8, hs * 1.6, hs * 1.6, GREEN[1], GREEN[2], GREEN[3], 1, hs * 0.8, 2)
    end

    -- progress
    local py = ty + H * 0.11
    local pos = st.progress_ms + (if st.playing and seek_left <= 0 then (clock - st_at) * 1000 else 0)
    local dur = st.duration_ms
    local frac = if dur > 0 then math.clamp(pos / dur, 0, 1) else 0
    frac = math.floor(frac * tw + 0.5) / tw -- whole pixels: the picture changes about once a second
    rect(tx, py, tw, 4, DIM, 2)
    local bar = if focus == B_SEEK then GREEN else WHITE
    rect(tx, py, tw * frac, 4, bar, 2)
    local kr = if screen == "seek" then 11 elseif focus == B_SEEK then 9 else 6
    rect(tx + tw * frac - kr, py + 2 - kr, 2 * kr, 2 * kr, bar, kr)
    if screen == "seek" then
        text(X + W / 2, py + 10, "-10 s   |   +10 s", GREEN, f_small, 1)
    end
    text(tx, py + 10, mmss(math.min(pos, dur)), GREY, f_small)
    text(tx + tw, py + 10, mmss(dur), GREY, f_small, 2)

    -- controls
    local cy = py + H * 0.105
    local R = W * 0.095
    local s = R * 0.62
    local x1, x2, x3, x4, x5 = tx + tw * BUTTON_X[1], tx + tw * BUTTON_X[2], tx + tw * BUTTON_X[3],
        tx + tw * BUTTON_X[4], tx + tw * BUTTON_X[5]
    icon_shuffle(x1, cy, s * 0.9, if st.shuffle then GREEN else WHITE)
    if st.shuffle then
        rect(x1 - 2, cy + s * 0.7, 4, 4, GREEN, 2)
    end
    icon_skip(x2, cy, s, WHITE, true)
    rect(x3 - R, cy - R, 2 * R, 2 * R, WHITE, R)
    if st.playing then
        icon_pause(x3, cy, R * 0.8, BLACK)
    else
        icon_play(x3, cy, R * 0.8, BLACK)
    end
    icon_skip(x4, cy, s, WHITE, false)
    local rep = st.repeat_mode ~= nil and st.repeat_mode ~= "off"
    icon_repeat(x5, cy, s, if rep then GREEN else WHITE, st.repeat_mode == "track")
    -- under them: the library and the queue
    local ly = cy + H * 0.098
    icon_library(x1, ly, s * 0.8, WHITE)
    icon_queue(x5, ly, s * 0.8, WHITE)
    if focus == B_LIBRARY or focus == B_QUEUE then
        local fx, fr = if focus == B_LIBRARY then x1 else x5, s * 0.95
        outline(fx - fr, ly - fr, 2 * fr, 2 * fr, GREEN[1], GREEN[2], GREEN[3], 1, fr, 2)
    end
    if focus <= B_REPEAT then
        local fx = tx + tw * BUTTON_X[focus]
        local fr = if focus == 3 then R + 5 else s * 0.95
        outline(fx - fr, cy - fr, 2 * fr, 2 * fr, GREEN[1], GREEN[2], GREEN[3], 1, fr, 2)
    end

    -- volume, shown for a moment after a change
    if vol_left > 0 and st.volume >= 0 then
        local vh = H * 0.30
        local vx, vy = X + W - 14, Y + H * 0.14
        rect(vx, vy, 5, vh, DIM, 2)
        rect(vx, vy + vh * (1 - st.volume / 100), 5, vh * st.volume / 100, GREEN, 2)
        text(vx + 2, vy + vh + 6, tostring(st.volume), WHITE, f_small, 1)
    end

    -- where the sound goes
    local by = Y + H - H * 0.055
    if st.volume >= 0 and st.volume < LOW_VOLUME then
        -- Spotify's own slider: below 100 the station is quieter than the others, far more than the number says
        text(tx, by, fit(L("Volume Spotify à ", "Spotify volume at ") .. st.volume .. L(" % : appuie sur Haut", "%: press Up"),
            f_small, tw), WHITE, f_small)
    elseif st.routed then
        rect(tx, by + 4, 8, 8, GREEN, 4)
        text(tx + 14, by, fit(L("Son dans tes écouteurs / la radio", "Sound in your earbuds / car radio"), f_small,
            tw - 14), GREEN, f_small)
    elseif st.radio_mod then
        text(tx, by, fit(L("Mets tes écouteurs : radio > Spotify", "To play: earbuds or car radio on Spotify"), f_small,
            tw), GREY, f_small)
    else
        text(tx, by, fit(L("vi_radio.asi manquant", "vi_radio.asi missing"), f_small, tw), GREY, f_small)
    end
end

local function draw_list(X: number, Y: number, W: number, H: number, heading: string, items: { any },
    sel: number, kind: string)
    local pad = W * 0.06
    local f_title, f_row, f_sub = F.title, F.row, F.small
    text(X + pad, Y + 14, fit(heading, f_title, W - 2 * pad), WHITE, f_title)

    local rh = H * 0.088
    local top = Y + H * 0.12
    local n = math.max(1, math.floor((H * 0.83) / rh))
    local first = math.clamp(sel - n + 1, 1, math.max(1, #items - n + 1))
    if sel < first then
        first = sel
    end
    for i = first, math.min(#items, first + n - 1) do
        local it = items[i]
        local y = top + (i - first) * rh
        if i == sel then
            rect(X + 6, y, W - 12, rh - 4, SEL, 6)
        end
        local th = rh - 12
        local tx = X + pad + th + 10
        if kind == "library" then
            if it.search then -- magnifier
                rect(X + pad, y + 4, th, th, CARD, 3)
                local r = th * 0.22
                outline(X + pad + th * 0.42 - r, y + 4 + th * 0.42 - r, 2 * r, 2 * r,
                    1, 1, 1, 1, r, 2)
                line(X + pad + th * 0.42 + r * 0.7, y + 4 + th * 0.42 + r * 0.7, X + pad + th * 0.76, y + 4 + th * 0.76, WHITE, 2.5)
            elseif it.uri == "liked" then
                rect(X + pad, y + 4, th, th, LIKED, 3)
                text(X + pad + th / 2, y + 4 + th * 0.22, "<3", WHITE, f_row, 1)
            else
                rect(X + pad, y + 4, th, th, CARD, 3)
                image(LOGO, X + pad + th * 0.25, y + 4 + th * 0.25, th * 0.5, th * 0.5, 0.6)
            end
        elseif it.play_all then
            rect(X + pad, y + 4, th, th, GREEN, th / 2)
            icon_play(X + pad + th / 2 + 2, y + 4 + th / 2, th * 0.45, BLACK)
        elseif it.now then
            icon_play(X + pad + th / 2, y + 4 + th / 2, th * 0.4, GREEN)
        elseif kind == "results" then
            rect(X + pad, y + 4, th, th, CARD, 3)
            image(LOGO, X + pad + th * 0.25, y + 4 + th * 0.25, th * 0.5, th * 0.5, 0.6)
        else
            text(X + pad + th / 2, y + rh * 0.28, tostring(i - 1), GREY, f_sub, 1)
        end
        local playing_now = kind ~= "library" and kind ~= "queue" and it.name == st.title and st.title ~= ""
        local name_col = if playing_now or it.play_all or it.now then GREEN else WHITE
        local name, sub = it.name, it.sub
        if it.search then
            name, sub = L("Rechercher", "Search"), L("Un titre, un artiste", "A song, an artist")
        elseif it.play_all then
            name = L("Tout lire", "Play all")
        elseif kind == "library" and it.uri == "liked" then
            name = L(it.name, "Liked Songs")
        end
        text(tx, y + rh * 0.12, fit(name, f_row, X + W - pad - tx), name_col, f_row)
        if sub ~= nil and sub ~= "" then
            text(tx, y + rh * 0.48, fit(sub, f_sub, X + W - pad - tx), GREY, f_sub)
        end
    end
    if #items == 0 then
        text(X + W / 2, top + 20, if loading then L("Chargement...", "Loading...") else L("Rien ici", "Nothing here"), GREY, f_sub, 1)
    end
end

local function draw_search(X: number, Y: number, W: number, H: number)
    local pad = W * 0.06
    text(X + pad, Y + 14, L("Rechercher", "Search"), WHITE, F.title)

    -- the text field
    local fy, fh = Y + H * 0.12, H * 0.075
    rect(X + pad, fy, W - 2 * pad, fh, WHITE, 5)
    local shown = if query == "" then L("Titre, artiste...", "Song, artist...") else fit(query, F.body, W - 2 * pad - 24)
    text(X + pad + 10, fy + fh * 0.2, shown, if query == "" then GREY else BLACK, F.body)
    if query ~= "" and clock % 1 < 0.5 then -- blinking caret
        local cw = measure(shown, F.body)
        rect(X + pad + 12 + cw, fy + fh * 0.2, 2, fh * 0.6, BLACK)
    end

    -- on-screen keyboard (gamepad); a real keyboard types straight into the field
    local kw = (W - 2 * pad) / 10
    local kh = kw * 1.05
    local top = fy + fh + H * 0.04
    for r = 1, #KEYS do
        local row = KEYS[r]
        local x = X + pad
        for c = 1, #row do
            local k = row[c]
            local y = top + (r - 1) * kh
            local w = if k == "OK" then kw * 3 else kw
            local sel = r == ky and c == kx
            rect(x + 2, y + 2, w - 4, kh - 4, if k == "OK" then GREEN elseif sel then WHITE else CARD, 4)
            local col = if k == "OK" or sel then BLACK else WHITE
            text(x + w / 2, y + kh * 0.22, if k == "esp" then L("esp", "spc") else k, col, F.small, 1)
            if sel and k == "OK" then
                outline(x + 1, y + 1, w - 2, kh - 2, 1, 1, 1, 1, 4, 2)
            end
            x += w
        end
    end
    local hy = top + #KEYS * kh + 8
    local xb = L("Xbox : A taper  X effacer  Y chercher  B quitter", "Xbox: A type  X erase  Y search  B exit")
    local pc = L("PC : taper  Entrée chercher  Suppr effacer", "PC: type  Enter search  Del erase")
    local pc_erase = L("PC : Pour effacer, appuyez sur Maj droite", "PC: For backspace, press Right Shift")
    local pc_back = L("PC : Retour arrière quitte le téléphone", "PC: Backspace exits the phone")
    text(X + W / 2, hy, fit(xb, F.small, W - 2 * pad), GREY, F.small, 1)
    text(X + W / 2, hy + H * 0.032, fit(pc, F.small, W - 2 * pad), GREY, F.small, 1)
    text(X + W / 2, hy + H * 0.064, fit(pc_erase, F.small, W - 2 * pad), GREY, F.small, 1)
    text(X + W / 2, hy + H * 0.096, fit(pc_back, F.small, W - 2 * pad), GREY, F.small, 1)
end

local function draw_login(X: number, Y: number, W: number, H: number)
    local f_title, f_body = F.title, F.small
    local s = W * 0.38
    image(LOGO, X + (W - s) / 2, Y + H * 0.12, s, s, 1)
    text(X + W / 2, Y + H * 0.12 + s + 20, L("Ta bibliothèque", "Your Library"), WHITE, f_title, 1)
    text(X + W / 2, Y + H * 0.12 + s + 20 + H * 0.06, L("Une seule fois : relie ton compte", "Once only: link your account"), GREY, f_body, 1)
    text(X + W / 2, Y + H * 0.12 + s + 20 + H * 0.10, L("pour tes playlists et le volume", "for your playlists and the volume"), GREY, f_body, 1)
    local bw, bh = W * 0.62, H * 0.075
    local bx, by = X + (W - bw) / 2, Y + H * 0.72
    rect(bx, by, bw, bh, GREEN, bh / 2)
    text(X + W / 2, by + bh * 0.22, L("Se connecter", "Sign in"), BLACK, f_body, 1)
    text(X + W / 2, by + bh + 14, L("S'ouvre dans ton navigateur (Alt+Tab)", "Opens in your browser (Alt+Tab)"), GREY, f_body, 1)
end

-- Settings: one row each. To add one later: a label, its value as shown, and what ← → / A do.
local set_sel = 1
local SETTINGS: { any } = {
    {
        label = function(): string
            return L("Langue", "Language")
        end,
        value = function(): string
            return if lang == "fr" then "Français" else "English"
        end,
        change = function(_dir: number)
            set_lang(if lang == "fr" then "en" else "fr")
        end,
    },
    {
        label = function(): string
            return L("Bloquer les touches du jeu", "Keep keys from the game")
        end,
        value = function(): string
            return if block_keys then L("Oui", "On") else L("Non", "Off")
        end,
        change = function(_dir: number)
            block_keys = not block_keys
            pcall(function()
                vise.storage.set("block_keys", block_keys)
            end)
        end,
    },
    {
        label = function(): string
            return L("Volume de la station", "Station volume")
        end,
        value = function(): string
            return if boost == 0 then "Normal" else "+" .. boost .. " dB"
        end,
        change = function(dir: number)
            boost = (boost + (if dir < 0 then -3 else 3)) % 12
            cmd("boost", { db = boost })
            pcall(function()
                vise.storage.set("boost", boost)
            end)
        end,
    },
    {
        label = function(): string
            return L("Basses · Autoradio", "Bass boost · Car audio")
        end,
        value = function(): string
            return if bass_car == 0 then L("Non", "Off") else "+" .. bass_car .. " dB"
        end,
        change = function(dir: number)
            bass_car = (bass_car + (if dir < 0 then -2 else 2)) % 14
            cmd("bass", { car = bass_car, earbuds = bass_earbuds })
            pcall(function()
                vise.storage.set("bass_car", bass_car)
            end)
        end,
    },
    {
        label = function(): string
            return L("Basses · Écouteurs / oreillettes", "Bass boost · Headphones / earbuds")
        end,
        value = function(): string
            return if bass_earbuds == 0 then L("Non", "Off") else "+" .. bass_earbuds .. " dB"
        end,
        change = function(dir: number)
            bass_earbuds = (bass_earbuds + (if dir < 0 then -2 else 2)) % 14
            cmd("bass", { car = bass_car, earbuds = bass_earbuds })
            pcall(function()
                vise.storage.set("bass_earbuds", bass_earbuds)
            end)
        end,
    },
    {
        label = function(): string
            return L("Mode fête (fort hors voiture)", "Party mode (loud outside car)")
        end,
        note = function(): string
            return L("expérimental, peut ne pas fonctionner comme prévu", "experimental, may not work as intended")
        end,
        value = function(): string
            return if party_mode then L("Oui", "On") else L("Non", "Off")
        end,
        change = function(_dir: number)
            party_mode = not party_mode
            cmd("party", { on = party_mode })
            pcall(function()
                vise.storage.set("party_mode", party_mode)
            end)
        end,
    },
    {
        label = function(): string
            return L("Compte Spotify", "Spotify account")
        end,
        value = function(): string
            return if st.logged_in then L("Relier à nouveau", "Link again") else L("Relier", "Link")
        end,
        action = function() -- A / Enter only
            cmd("login")
            say(L("Connecte-toi dans le navigateur (Alt+Tab)", "Sign in in your browser (Alt+Tab)"))
        end,
    },
}

local function draw_settings(X: number, Y: number, W: number, H: number)
    local pad = W * 0.06
    text(X + pad, Y + 14, L("Paramètres", "Settings"), WHITE, F.title)
    local rh = H * 0.088
    local top = Y + H * 0.12
    for i, it in ipairs(SETTINGS) do
        local y = top + (i - 1) * rh
        if i == set_sel then
            rect(X + 6, y, W - 12, rh - 4, SEL, 6)
        end
        text(X + pad, y + rh * 0.24, it.label(), WHITE, F.row)
        local v = it.value()
        local right = X + W - pad
        if it.action ~= nil then
            text(right, y + rh * 0.24, v, GREEN, F.row, 2)
            continue
        end
        tri(right - 12, y + rh * 0.32, 10, rh * 0.3, if i == set_sel then GREEN else GREY)
        text(right - 22, y + rh * 0.24, v, GREEN, F.row, 2)
        local vw = measure(v, F.row)
        tri(right - 34 - vw - 10, y + rh * 0.32, 10, rh * 0.3, if i == set_sel then GREEN else GREY, true)
        if it.note ~= nil then
            text(X + pad, y + rh * 0.58, fit(it.note(), F.small, W - 2 * pad), RED, F.small)
        end
    end
    local xb = L("Xbox : A changer  B retour", "Xbox: A change  B back")
    local pc = L("PC : Entrée ou flèches changer", "PC: Enter or arrows change")
    local pc_back = L("PC : Retour arrière ou Échap retour", "PC: Backspace or Esc back")
    text(X + W / 2, Y + H - H * 0.20, fit(xb, F.small, W - 2 * pad), GREY, F.small, 1)
    text(X + W / 2, Y + H - H * 0.165, fit(pc, F.small, W - 2 * pad), GREY, F.small, 1)
    text(X + W / 2, Y + H - H * 0.13, fit(pc_back, F.small, W - 2 * pad), GREY, F.small, 1)
    text(X + W / 2, Y + H - H * 0.08, "Spotify APP MOD " .. VERSION, DIM, F.small, 1)
end

-- ---------------------------------------------------------------- events --

vise.events.on("spotify:state", function(p: any)
    local old = st
    local old_volume = st.volume
    st = p
    st.title = p.title or ""
    st.artist = p.artist or ""
    st.cover = p.cover or ""
    st.progress_ms = p.progress_ms or 0
    st.duration_ms = p.duration_ms or 0
    st.repeat_mode = p.repeat_mode or "off"
    local same = st.title == old.title and st.artist == old.artist
    st.liked = same and old.liked == true -- told apart, once per song (spotify:song)
    if not same then
        seek_left = 0.0 -- that move was for the song before
    end
    if seek_left > 0 then -- being moved: not back to where it was
        st.progress_ms = old.progress_ms
    end
    if screen == "queue" and not same then
        cmd("queue")
    end
    -- the volume only comes with a full state (app opened): keep the last one known
    st.volume = if type(p.volume) == "number" then p.volume else (old_volume or -1)
    st_at = clock
    if screen == "login" and p.logged_in then -- account just linked: straight to the library
        loading = true
        library = {}
        screen = "library"
        cmd("playlists")
    end
end)

vise.events.on("spotify:song", function(p: any)
    if type(p) == "table" and p.title == st.title then
        st.liked = p.liked == true
    end
end)

vise.events.on("spotify:error", function(p: any)
    local msg = tostring(p and p.message or "erreur")
    vise.log("spotify_phone: " .. msg)
    loading = false
    say(bridge_text(msg))
end)

vise.events.on("spotify:list", function(p: any)
    loading = false
    if p.kind == "playlists" then
        library = { SEARCH_ROW }
        for _, it in ipairs(p.items or {}) do
            table.insert(library, it)
        end
        -- a late answer (the library opened twice) must not pull the player out of the search or the player
        if screen == "library" then lib_sel = 1 else lib_sel = math.min(lib_sel, #library) end
    elseif p.kind == "search" then
        results = p.items or {}
        res_sel = 1
        screen = "results"
    elseif p.kind == "queue" then
        queue = p.items or {}
        queue_sel = math.clamp(queue_sel, 1, math.max(1, #queue))
    else
        tracks = { { name = "Tout lire", sub = "", play_all = true } }
        for _, it in ipairs(p.items or {}) do
            table.insert(tracks, it)
        end
        tracks_sel = 1
        screen = "tracks"
    end
end)

-- ---------------------------------------------------------------- input --

-- VISE's vise-mnk plugin plays the keyboard as a gamepad (X is X, Enter is A...): each key would
-- count twice, and typing an x would erase. While a key is down, and just after, the pad is not
-- listened to. A real gamepad never notices.
local keyboard_at = -1.0
local function watch_keyboard()
    local down = vise.input.is_key_down
    for vk = 0x30, 0x5A do -- digits, letters
        if down(vk) then keyboard_at = clock return end
    end
    for _, vk in ipairs({ 0x08, 0x09, 0x0D, 0x10, 0x11, 0x12, 0x1B, 0x20, 0x25, 0x26, 0x27, 0x28, 0x2E }) do
        if down(vk) then keyboard_at = clock return end
    end
end
local function pad_pressed(button: string): boolean
    return vise.input.pad_just_pressed(button) and clock - keyboard_at > 0.15
end

local function pressed(key: string, pad: string): boolean
    return vise.input.just_pressed(key) or pad_pressed(pad)
end

-- The .asi keeps pad buttons from the game by filtering XInput only. VODKA reads PlayStation pads
-- (DualSense, DualShock 4) with its own HID reader, and any pad when it uses SDL3: the game then
-- sees B too and leaves the page we cover. VISE's virtual pad (vise-mnk, the keyboard) is not one.
local function pad_filtered(): boolean
    local ok, kind, backend, name = pcall(function()
        local input = vise.input
        return input.pad_type(), input.pad_backend(), input.pad_name()
    end)
    if not ok then
        return true -- older VISE: as before
    end
    if kind == "dualsense" or kind == "dualshock" then
        return false
    end
    if name == "VISE Virtual Controller" then
        return true
    end
    return backend == nil or backend == "" or backend == "xinput" or backend == "none"
end

-- The 3D phone: the .asi (src/phone) puts our picture on it and keeps keys from the game.
-- We send the shapes when they change, and a sign of life twice a second; it answers `live`
-- (our picture is on the phone) and `back` (the game itself saw a Back since we opened: it
-- left the page we cover).
local live = false
local kept_keys, kept_pads = true, true -- false: this launcher's input cannot be filtered
local phone_open, phone_shut = false, 0.0
local opened_at = 0.0
-- Back from the native page: the game takes a moment to slide it away. Our picture stays on it
-- that long, or the stock page (Météo) shows. Seconds left, 0 = not closing.
local PAGE_SHUT_S = 1.0
local closing = 0.0
local hello_at = 0.0
local fonts_known = false
local on_air = false -- the .asi was told the app is open
local sent, sent_keys = "", -1
local paint_at, keep_at = 0.0, 0.0

local SEEK_MS, SEEK_REST = 10000, 0.35
local KEY_BACK, KEY_TYPING, KEY_NAV = 1, 2, 4

local function to_phone(p: { [string]: any })
    vise.events.emit("spotify:screen", p)
end

-- Over a page of the phone, or over its home screen.
local function wants_phone(): boolean
    return native_page or phone_open
end

-- VISE's overlay takes over when the phone is closed, or its screen is not found in time.
local function use_overlay(): boolean
    return not wants_phone() or (not live and clock - opened_at > 0.7)
end

local function open_app()
    visible = true
    seek_left = 0.0
    closing = 0.0
    native_page = false
    screen = "player"
    focus = B_PLAY
    opened_at = clock
    poll_left = POLL_SECONDS
    send_sound_settings()
    cmd("state", { full = true }) -- full: also the volume (one Web API call per opening)
end

local function close_now()
    visible = false
    native_page = false
    screen = "player"
    closing = 0.0
end

local function close_app()
    if visible and native_page and phone_open then
        if closing <= 0 then
            closing = PAGE_SHUT_S
        end
        return
    end
    close_now()
end

-- Characters captured natively while ViceHook blocks the same keys from VISE's input API. The phone worker
-- delivers them on the existing glass event; queue them until handle_search on the next tick.
local native_typed: { any } = {}

vise.events.on("spotify:glass", function(p: any)
    if type(p) ~= "table" then
        return
    end
    if type(p.typed) == "table" then
        if visible and closing <= 0 and screen == "search" then
            for _, item in ipairs(p.typed) do
                if type(item) == "table" then table.insert(native_typed, item) end
            end
        end
        return
    end
    if type(p.fonts) == "table" then
        for name, bold in pairs({ regular = false, bold = true }) do
            for _, part in ipairs(p.fonts[name] or {}) do
                for code, width in string.gmatch(part, "(%d+):(%d+)") do
                    letter_widths[bold][tonumber(code) :: number] = tonumber(width) :: number
                end
            end
        end
        fonts_known = true
        fit_cache = {}
        send_sound_settings() -- the .asi is there: apply the saved station volume and both bass boosts
        return
    end
    live = p.live == true
    kept_keys = block_keys and p.keys ~= false
    kept_pads = block_keys and p.pads ~= false and pad_filtered()
    if visible and native_page and (p.back or 0) > 0 then
        close_app() -- a press too short for this script, not for the game
    end
end)

-- Keys the game must not see now.
local function keys_to_keep(): number
    if not block_keys or closing > 0 then
        return 0 -- the game's home is coming back: everything is for it
    end
    -- Search keeps only the typing keys away from gameplay. Backspace, Escape and pad B stay with the
    -- native phone page so its normal Back action (and the game's own page transition) keep working.
    local k = if screen == "player" or screen == "search" then 0 else KEY_BACK
    if screen == "search" then
        k += KEY_TYPING
    end
    if phone_open and not native_page then
        k = KEY_BACK + KEY_NAV + (if k >= KEY_TYPING then KEY_TYPING else 0) -- the home screen is under us
    end
    return k
end

-- From the phone tile: the game has opened a real app page, which we cover.
local function open_from_tile()
    open_app()
    native_page = NATIVE_PAGE_APP ~= 0
end

local function type_char(ch: string)
    if #query < MAX_QUERY then
        query ..= ch
    end
end

local function submit_search()
    local q = string.gsub(query, "^%s+", "")
    if q ~= "" then
        results = {}
        res_sel = 1
        loading = true
        screen = "results"
        cmd("search", { q = q })
    end
end

-- Search field: on the native phone the separately captured text feed types; Enter is never blocked and
-- comes straight from VISE input. A gamepad uses the on-screen keyboard. The overlay fallback uses VISE's
-- input API directly here.
local function handle_search(up: boolean, down: boolean, left: boolean, right: boolean)
    local input = vise.input
    for _, typed in ipairs(native_typed) do
        if screen ~= "search" then break end
        if typed.delete == true then
            query = string.sub(query, 1, -2)
        end
        if type(typed.text) == "string" and typed.text ~= "" then
            local room = MAX_QUERY - #query
            if room > 0 then
                query ..= string.sub(typed.text, 1, room)
            end
        end
    end
    table.clear(native_typed)
    if not native_page then
        for vk = 0x41, 0x5A do -- A..Z
            if input.just_pressed(vk) then type_char(string.char(vk + 32)) end
        end
        for vk = 0x30, 0x39 do -- 0..9
            if input.just_pressed(vk) then type_char(string.char(vk)) end
        end
        for vk = 0x60, 0x69 do -- numpad 0..9
            if input.just_pressed(vk) then type_char(string.char(vk - 0x30)) end
        end
        if input.just_pressed("SPACE") then type_char(" ") end
    end
    -- On the native phone page, Escape and Backspace are deliberately left visible to the game: its
    -- own Back action closes the phone. The script only backs out in the overlay fallback.
    if not native_page and input.just_pressed("ESCAPE") then
        screen = "library"
        return
    end
    if not native_page and input.just_pressed("BACKSPACE") then
        if query == "" then screen = "library" else query = string.sub(query, 1, -2) end
        return
    end
    if not native_page then
        if input.just_pressed(0x2E) then -- overlay fallback: Delete does not invoke the game's Back action
            query = string.sub(query, 1, -2)
            return
        end
    end
    -- Enter is deliberately never in TYPING: it stays available to normal input and submits here.
    if input.just_pressed("ENTER") then
        submit_search()
        return
    end

    if up then ky = math.max(1, ky - 1) end
    if down then ky = math.min(#KEYS, ky + 1) end
    if left then kx = math.max(1, kx - 1) end
    if right then kx = kx + 1 end
    kx = math.min(kx, #KEYS[ky])
    if pad_pressed("A") then
        local k = KEYS[ky][kx]
        if k == "OK" then
            submit_search()
        else
            type_char(if k == "esp" then " " else k)
        end
    end
    if pad_pressed("X") then query = string.sub(query, 1, -2) end
    if pad_pressed("Y") then submit_search() end
    if pad_pressed("B") and not native_page then screen = "library" end
end

local function handle_input()
    local up, down = pressed("UP", "DPAD_UP"), pressed("DOWN", "DPAD_DOWN")
    local left, right = pressed("LEFT", "DPAD_LEFT"), pressed("RIGHT", "DPAD_RIGHT")

    -- Over a native page, on the player the game gets B/Backspace and goes back to
    -- the home: the app closes with it. On our other screens the game does not see
    -- B, Backspace or Escape (keys_to_keep), so they go back inside the app; where they
    -- cannot be kept from the game, it left its page all the same: the app closes too.
    if native_page and ((vise.input.just_pressed("BACKSPACE") and (screen == "player" or screen == "search" or not kept_keys))
        or (pad_pressed("B") and (screen == "player" or not kept_pads))) then
        close_app()
        return
    end

    if screen == "search" then
        handle_search(up, down, left, right)
        return
    end
    local ok, back = pressed("ENTER", "A"), pressed("BACKSPACE", "B") or vise.input.just_pressed("ESCAPE")

    if screen == "settings" then
        if up then set_sel = math.max(1, set_sel - 1) end
        if down then set_sel = math.min(#SETTINGS, set_sel + 1) end
        local it = SETTINGS[set_sel]
        if it ~= nil and it.action ~= nil then
            if ok then it.action() end
        elseif it ~= nil and (ok or left or right) then
            it.change(if left then -1 else 1)
        end
        if back then
            screen = "player"
            focus = B_GEAR
        end
        return
    end

    if screen == "results" then
        if up then res_sel = math.max(1, res_sel - 1) end
        if down then res_sel = math.min(#results, res_sel + 1) end
        if ok and results[res_sel] ~= nil then
            local it = results[res_sel]
            cmd("play", { context = it.context, uri = it.uri })
            screen = "player"
            focus = B_PLAY
        end
        if back then screen = "search" end
        return
    end

    if screen == "login" then
        if ok then
            cmd("login")
            say(L("Connecte-toi dans le navigateur (Alt+Tab)", "Sign in in your browser (Alt+Tab)"))
        elseif back then
            screen = "player"
        end
        return
    end

    if screen == "seek" then
        if (left or right) and st.duration_ms > 0 then
            local pos = st.progress_ms + (if st.playing and seek_left <= 0 then (clock - st_at) * 1000 else 0)
            st.progress_ms = math.clamp(pos + (if left then -SEEK_MS else SEEK_MS), 0, math.max(0, st.duration_ms - 1000))
            st_at = clock
            seek_left = SEEK_REST
        end
        if ok or back then screen = "player" end
        return
    end

    if screen == "queue" then
        if up then queue_sel = math.max(1, queue_sel - 1) end
        if down then queue_sel = math.min(math.max(1, #queue), queue_sel + 1) end
        if back then screen = "player" end
        return
    end

    if screen == "player" then
        if left then focus = if focus == 1 then B_GEAR else focus - 1 end
        if right then focus = if focus == B_GEAR then 1 else focus + 1 end
        if up or down then
            if st.volume >= 0 then
                st.volume = math.clamp(st.volume + (if up then 10 else -10), 0, 100)
                vol_left = 2.0
                cmd("volume", { percent = st.volume })
            elseif not st.logged_in then
                say(L("Volume : relie ton compte (Bibliothèque)", "Volume: link your account (Library)"))
            end
        end
        if ok then
            if focus == B_SHUFFLE then
                st.shuffle = not st.shuffle
                cmd("shuffle")
            elseif focus == B_PREV then
                cmd("prev")
            elseif focus == B_PLAY then
                if st.playing or st.routed then
                    st.playing = not st.playing -- feels instant; the next state confirms
                end
                cmd("toggle")
            elseif focus == B_NEXT then
                cmd("next")
            elseif focus == B_REPEAT then
                st.repeat_mode = if st.repeat_mode == "context" then "track"
                    elseif st.repeat_mode == "track" then "off" else "context"
                say(if st.repeat_mode == "track" then L("Répéter ce titre", "Repeat this song")
                    elseif st.repeat_mode == "context" then L("Répéter la playlist", "Repeat the playlist")
                    else L("Répétition désactivée", "Repeat off"))
                cmd("repeat")
            elseif focus == B_SEEK then
                if st.duration_ms > 0 then screen = "seek" end
            elseif focus == B_GEAR then
                screen = "settings"
                set_sel = 1
            elseif not st.logged_in then
                screen = "login"
            elseif focus == B_LIKE then
                st.liked = not st.liked -- feels instant; spotify:song confirms or puts it back
                say(if st.liked then L("Ajouté aux titres likés", "Added to your Liked Songs")
                    else L("Retiré des titres likés", "Removed from your Liked Songs"))
                cmd("like")
            elseif focus == B_QUEUE then
                loading = true
                queue, queue_sel = {}, 1
                screen = "queue"
                cmd("queue")
            else
                loading = true
                library = {}
                screen = "library"
                cmd("playlists")
            end
        end
        if back then
            visible = false
        end
    elseif screen == "library" then
        if up then lib_sel = math.max(1, lib_sel - 1) end
        if down then lib_sel = math.min(#library, lib_sel + 1) end
        if ok and library[lib_sel] ~= nil and library[lib_sel].search then
            screen = "search"
            kx, ky = 1, 1
        elseif ok and library[lib_sel] ~= nil then
            local it = library[lib_sel]
            tracks_ctx = it.uri
            tracks_name = it.name
            tracks = {}
            loading = true
            screen = "tracks"
            cmd("tracks", { context = it.uri })
        end
        if back then screen = "player" end
    else
        if up then tracks_sel = math.max(1, tracks_sel - 1) end
        if down then tracks_sel = math.min(#tracks, tracks_sel + 1) end
        if ok and tracks[tracks_sel] ~= nil then
            local it = tracks[tracks_sel]
            cmd("play", { context = tracks_ctx, uri = if it.play_all then nil else it.uri })
            screen = "player"
            focus = B_PLAY
        end
        if back then screen = "library" end
    end
end

-- ---------------------------------------------------------------- loop --

local tile_id: number? = nil
local tile_icon: any = nil
local tile_at = 0.0
local tile_said = ""

-- Our tile on the phone's home: VISE's own phone functions, asked again every 15 s until they
-- are ready. With a stock page's id (4th argument) the game opens that real page under us.
local function add_tile()
    local gameui = vise.gameui
    if tile_id ~= nil or clock < tile_at or type(gameui) ~= "table" or not gameui.available()
        or type(gameui.phone) ~= "table" or type(gameui.phone.app_add) ~= "function" then
        return
    end
    tile_at = clock + 15
    local id: any, why: any = nil, "?"
    if tile_icon == nil then
        local key, err = gameui.picture_load(LOGO, "spotify_phone")
        tile_icon = if key == false then nil else key
        why = err
    end
    local page = 0
    if tile_icon ~= nil then
        for _, stock in ipairs({ NATIVE_PAGE_APP }) do
            id, why = gameui.phone.app_add("spotify_phone", "Spotify", tile_icon, stock)
            if type(id) == "number" then
                page = stock
                break
            end
            vise.log(string.format("spotify_phone: page native 0x%08X refusée (%s)", stock, tostring(why)))
        end
        if type(id) ~= "number" then -- a plain tile: the app then lies over the home screen
            id, why = gameui.phone.app_add("spotify_phone", "Spotify", tile_icon)
        end
    end
    local said: string
    if type(id) == "number" then
        tile_id = id
        NATIVE_PAGE_APP = page
        said = "ajoutée" .. (if page ~= 0 then string.format(" (page native 0x%08X)", page) else "")
    else
        said = "refusée: " .. tostring(why)
    end
    if said ~= tile_said then
        tile_said = said
        vise.log("spotify_phone: tuile téléphone " .. said)
    end
end

-- What is on the phone or on the overlay, at any size.
local function draw_app(X: number, Y: number, W: number, H: number, round: number)
    fonts_for(H)
    rect(X, Y, W, H, BG, round)
    if screen == "login" then
        draw_login(X, Y, W, H)
    elseif screen == "player" or screen == "seek" then
        draw_player(X, Y, W, H)
    elseif screen == "library" then
        draw_list(X, Y, W, H, L("Ta bibliothèque", "Your Library"), library, lib_sel, "library")
    elseif screen == "queue" then
        draw_list(X, Y, W, H, L("File d'attente", "Queue"), queue, queue_sel, "queue")
    elseif screen == "settings" then
        draw_settings(X, Y, W, H)
    elseif screen == "search" then
        draw_search(X, Y, W, H)
    elseif screen == "results" then
        draw_list(X, Y, W, H, "« " .. query .. " »", results, res_sel, "results")
    else
        draw_list(X, Y, W, H, tracks_name, tracks, tracks_sel, "tracks")
    end
    if toast_left > 0 then
        local f = F.small
        local l1, l2 = wrap2(toast, f, W - 40)
        local lh = H * 0.032
        local th = H * 0.07 + (if l2 ~= "" then lh else 0)
        local ty = Y + H - th - 10
        rect(X + 10, ty, W - 20, th, TOAST_BG, 8)
        text(X + 20, ty + H * 0.07 * 0.28, l1, WHITE, f)
        if l2 ~= "" then
            text(X + 20, ty + H * 0.07 * 0.28 + lh, l2, WHITE, f)
        end
    end
end

-- Sends the app to the 3D phone: the shapes when they changed (looked at 20 times a second), else
-- a sign of life. VISE takes 4 KB a string, 32 KB an event: a screen is 2 to 6 KB.
local function update_phone()
    if not fonts_known and clock >= hello_at then
        hello_at = clock + 2
        to_phone({ hello = true })
    end
    if not visible then
        if on_air then
            on_air, live, sent, sent_keys = false, false, "", -1
            to_phone({ off = true })
        end
        return
    end
    local keys = keys_to_keep()
    if fonts_known and wants_phone() and clock >= paint_at then
        paint_at = clock + 0.05
        local shapes: { string } = {}
        rec = shapes
        draw_app(0, 0, PHONE_W, PHONE_H, 0)
        rec = nil
        local parts, part, size = {}, {}, 0
        for _, s in ipairs(shapes) do
            if size + #s + 1 > 3900 then
                table.insert(parts, table.concat(part, "\n"))
                part, size = {}, 0
            end
            table.insert(part, s)
            size += #s + 1
        end
        table.insert(parts, table.concat(part, "\n"))
        local all = table.concat(parts, "\n")
        if all ~= sent and #all < 28000 then
            sent, sent_keys, on_air = all, keys, true
            keep_at = clock + 0.4
            to_phone({ draw = parts, keys = keys })
            return
        end
    end
    if keys ~= sent_keys or clock >= keep_at then
        sent_keys, on_air = keys, true
        keep_at = clock + 0.4
        if not wants_phone() then
            sent = ""
        end
        to_phone({ keep = true, keys = keys, phone = wants_phone() })
    end
end

vise.on_tick(function(dt: number)
    clock += dt
    rec = nil
    toast_left = math.max(0, toast_left - dt)
    vol_left = math.max(0, vol_left - dt)
    add_tile()

    local gameui = vise.gameui
    local phone = if type(gameui) == "table" and type(gameui.phone) == "table" then gameui.phone else nil
    if tile_id ~= nil and phone ~= nil and phone.app_poll(tile_id) == tile_id then
        open_from_tile()
    end

    if seek_left > 0 then
        seek_left -= dt
        if seek_left <= 0 then
            seek_left = 0
            st_at = clock
            cmd("seek", { ms = math.floor(st.progress_ms) })
        end
    end

    -- Closing the game phone closes the app too. Going from the home to an app page can look
    -- like a closed phone for a few frames: only a quarter of a second counts.
    if phone ~= nil then
        if phone.is_open() == true then
            phone_open, phone_shut = true, 0
        elseif phone_open then
            phone_shut += dt
            if phone_shut > 0.25 then
                phone_open = false
                if visible then
                    close_app()
                end
            end
        end
    end

    if closing > 0 then
        closing -= dt
        if closing <= 0 then
            close_now()
        end
    end
    -- Native typing protection through ViceHook (the layer LMB actually reads). blockGameKey lasts for one
    -- frame, so ask again every tick while Search is open. Only TYPING keys are blocked; Backspace, Escape,
    -- the mouse and every other key stay with the game. No OS-wide hook is involved.
    if visible and closing <= 0 and native_page and wants_phone() and block_keys and screen == "search" then
        vise.events.emit("spotify:cmd", { cmd = "block_typing" })
    end
    if visible and closing <= 0 then
        watch_keyboard()
        handle_input()
    end
    update_phone()
    if visible then
        poll_left -= dt
        if poll_left <= 0 then
            poll_left = POLL_SECONDS
            cmd("state")
        end
    end
end)

-- The overlay: the phone's place on a 16:9 screen (measured in game, phone held in hand).
vise.ui.on_hud(function()
    if not visible or not use_overlay() then
        return
    end
    local vw, vh = vise.ui.viewport_size()
    if vw <= 0 or vh <= 0 then
        return
    end
    local X, Y, W, H = vw * 0.381, vh * 0.180, vw * 0.188, vh * 0.632
    vise.ui.push_clip_rect(X, Y, W, H)
    draw_app(X, Y, W, H, 14)
    vise.ui.pop_clip_rect()
end)

vise.on_unload(function()
    if on_air then
        to_phone({ off = true })
    end
    local gameui = vise.gameui
    if tile_id ~= nil and type(gameui) == "table" and type(gameui.phone) == "table" then
        gameui.phone.app_remove(tile_id)
    end
end)
