-- Spotify phone app for GTA VI (VISE). Draws the app on the phone screen; the
-- Spotify work is done by plugins/spotify_phone.asi through the event bus:
--   we emit  "spotify:cmd"   { cmd = "...", ... }
--   we get   "spotify:state" / "spotify:list" / "spotify:error"
-- Sound is the game's only: it plays through the Spotify radio station
-- (earbuds on foot, car radio) of the bundled vi_radio.asi, never on the PC.
-- Needs enable_overlay = true in vise.ini.
--
-- Controls: D-pad left/right = buttons, up/down = volume (player) or list,
-- A / Enter = select, B / Backspace = back. F8 opens the app anywhere.

local PhoneApp = require("phone_app")
local GameUI = require("game_ui")

local HOTKEY = "F8"
-- State is read locally by the .asi (Windows media controls, < 1 ms, no
-- network), so polling only while the app is open costs next to nothing.
local POLL_SECONDS = 1.5
local DIR = "spotify_phone/"
local LOGO = DIR .. "icon.png"
-- The Spotify tile is a tile of its own that opens a real phone app page (the stock
-- Weather app's), which the app then covers. The game then knows an app is open:
-- B goes back to the home natively and the home's buttons stay with the app.
-- 0 = the old overlay tile (no native page).
local NATIVE_PAGE_APP = 0x5E18DE2B -- Météo

-- Colours are built once: nothing is allocated per frame.
local GREEN = { 0.12, 0.84, 0.38, 1 }
local WHITE = { 1, 1, 1, 1 }
local BLACK = { 0, 0, 0, 1 }
local GREY = { 0.70, 0.70, 0.70, 1 }
local DIM = { 0.33, 0.33, 0.33, 1 }
local BG = { 0.07, 0.07, 0.07, 0.98 }
local CARD = { 0.16, 0.16, 0.16, 1 }
local SEL = { 1, 1, 1, 0.09 }
local LIKED = { 0.29, 0.20, 0.84, 1 }
local TOAST_BG = { 0.20, 0.20, 0.20, 0.97 }
local GLOW = {} -- soft green wash at the top of the player
for i = 0, 9 do
    GLOW[i + 1] = { 0.11, 0.42, 0.24, 0.30 * (1 - i / 10) }
end
local BUTTON_X = { 0.04, 0.27, 0.5, 0.73, 0.96 } -- player buttons, fraction of the width

-- ---------------------------------------------------------------- state --

local st: any = { logged_in = false, spotify = true, playing = false, title = "", artist = "", cover = "",
    progress_ms = 0, duration_ms = 0, shuffle = false, volume = -1, routed = false, radio_mod = true }
local st_at = 0.0 -- clock when st arrived, to move the progress bar between polls
local clock = 0.0
local visible = false
local native_page = false -- shown over a real app page opened from the tile
local screen = "player" -- player | library | tracks | login
local focus = 3 -- player buttons: 1 shuffle, 2 prev, 3 play, 4 next, 5 library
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
    { "4", "5", "6", "7", "8", "9", "esp", "<-", "OK" }, -- OK is two keys wide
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

-- ---------------------------------------------------------------- draw helpers --

-- Fonts for the current phone size, loaded once per size (a missing font file
-- is retried every 2 s, not every frame). nil = the overlay's default font.
local F: any = {}
local fonts_h = -1
local fonts_retry = 0.0
local fit_cache: { [string]: { [number]: string } } = {}
local fit_count = 0

local function fonts_for(H: number)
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
    vise.ui.draw_rect(x, y, w, h, c[1], c[2], c[3], c[4], r)
end

local function line(x1: number, y1: number, x2: number, y2: number, c: { number }, t: number?)
    vise.ui.draw_line(x1, y1, x2, y2, c[1], c[2], c[3], c[4], t)
end

-- align: 0 left, 1 centre, 2 right
local function text(x: number, y: number, s: string, c: { number }, f: number?, align: number?)
    if align == 1 or align == 2 then
        local w = vise.ui.measure_text(s, f)
        x -= if align == 1 then w / 2 else w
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
    if vise.ui.measure_text(t, f) > maxw then
        local n = #t
        out = ""
        while n > 1 do
            n -= 1
            while n > 1 and bit32.band(string.byte(t, n + 1) or 0, 0xC0) == 0x80 do
                n -= 1
            end
            local cand = string.sub(t, 1, n) .. "..."
            if vise.ui.measure_text(cand, f) <= maxw then
                out = cand
                break
            end
        end
    end
    per[k] = out
    return out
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
    text(X + W / 2, Y + 8, "LECTURE EN COURS", GREY, f_smallb, 1)
    text(X + W / 2, Y + 8 + H * 0.03, if st.routed then "Son du jeu" else "Aucun son", WHITE, f_small, 1)

    -- cover
    local cs = math.min(W - 2 * pad, H * 0.50)
    local cx0, cy0 = X + (W - cs) / 2, Y + H * 0.10
    if st.cover == "" or not vise.ui.draw_image(st.cover, cx0, cy0, cs, cs, 1, 1, 1, 1) then
        rect(cx0, cy0, cs, cs, CARD, 6)
        vise.ui.draw_image(LOGO, cx0 + cs * 0.32, cy0 + cs * 0.32, cs * 0.36, cs * 0.36, 1, 1, 1, 0.9)
    end

    -- title, artist
    local tx, tw = X + pad, W - 2 * pad
    local ty = cy0 + cs + H * 0.03
    local title = if not st.spotify then "Lance Spotify sur ton PC"
        elseif st.title ~= "" then st.title
        else "Rien en lecture"
    text(tx, ty, fit(title, f_title, tw), WHITE, f_title)
    text(tx, ty + H * 0.052, fit(st.artist, f_body, tw), GREY, f_body)

    -- progress
    local py = ty + H * 0.11
    local pos = st.progress_ms + (if st.playing then (clock - st_at) * 1000 else 0)
    local dur = st.duration_ms
    local frac = if dur > 0 then math.clamp(pos / dur, 0, 1) else 0
    rect(tx, py, tw, 4, DIM, 2)
    rect(tx, py, tw * frac, 4, WHITE, 2)
    rect(tx + tw * frac - 6, py - 4, 12, 12, WHITE, 6)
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
    icon_library(x5, cy, s * 0.9, WHITE)
    local fx = tx + tw * BUTTON_X[focus]
    local fr = if focus == 3 then R + 5 else s * 0.95
    vise.ui.draw_rect_outline(fx - fr, cy - fr, 2 * fr, 2 * fr, GREEN[1], GREEN[2], GREEN[3], 1, fr, 2)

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
    if st.routed then
        rect(tx, by + 4, 8, 8, GREEN, 4)
        text(tx + 14, by, "Son dans tes écouteurs / la radio", GREEN, f_small)
    elseif st.radio_mod then
        text(tx, by, fit("Mets tes écouteurs : radio > Spotify", f_small, tw), GREY, f_small)
    else
        text(tx, by, fit("vi_radio.asi manquant", f_small, tw), GREY, f_small)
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
                vise.ui.draw_rect_outline(X + pad + th * 0.42 - r, y + 4 + th * 0.42 - r, 2 * r, 2 * r,
                    1, 1, 1, 1, r, 2)
                line(X + pad + th * 0.42 + r * 0.7, y + 4 + th * 0.42 + r * 0.7, X + pad + th * 0.76, y + 4 + th * 0.76, WHITE, 2.5)
            elseif it.uri == "liked" then
                rect(X + pad, y + 4, th, th, LIKED, 3)
                text(X + pad + th / 2, y + 4 + th * 0.22, "<3", WHITE, f_row, 1)
            else
                rect(X + pad, y + 4, th, th, CARD, 3)
                vise.ui.draw_image(LOGO, X + pad + th * 0.25, y + 4 + th * 0.25, th * 0.5, th * 0.5, 1, 1, 1, 0.6)
            end
        elseif it.play_all then
            rect(X + pad, y + 4, th, th, GREEN, th / 2)
            icon_play(X + pad + th / 2 + 2, y + 4 + th / 2, th * 0.45, BLACK)
        elseif kind == "results" then
            rect(X + pad, y + 4, th, th, CARD, 3)
            vise.ui.draw_image(LOGO, X + pad + th * 0.25, y + 4 + th * 0.25, th * 0.5, th * 0.5, 1, 1, 1, 0.6)
        else
            text(X + pad + th / 2, y + rh * 0.28, tostring(i - 1), GREY, f_sub, 1)
        end
        local playing_now = kind ~= "library" and it.name == st.title and st.title ~= ""
        local name_col = if playing_now or it.play_all then GREEN else WHITE
        text(tx, y + rh * 0.12, fit(it.name, f_row, X + W - pad - tx), name_col, f_row)
        if it.sub ~= nil and it.sub ~= "" then
            text(tx, y + rh * 0.48, fit(it.sub, f_sub, X + W - pad - tx), GREY, f_sub)
        end
    end
    if #items == 0 then
        text(X + W / 2, top + 20, if loading then "Chargement..." else "Rien ici", GREY, f_sub, 1)
    end
end

local function draw_search(X: number, Y: number, W: number, H: number)
    local pad = W * 0.06
    text(X + pad, Y + 14, "Rechercher", WHITE, F.title)

    -- the text field
    local fy, fh = Y + H * 0.12, H * 0.075
    rect(X + pad, fy, W - 2 * pad, fh, WHITE, 5)
    local shown = if query == "" then "Titre, artiste..." else fit(query, F.body, W - 2 * pad - 24)
    text(X + pad + 10, fy + fh * 0.2, shown, if query == "" then GREY else BLACK, F.body)
    if query ~= "" and clock % 1 < 0.5 then -- blinking caret
        local cw = vise.ui.measure_text(shown, F.body)
        rect(X + pad + 12 + cw, fy + fh * 0.2, 2, fh * 0.6, BLACK)
    end

    -- on-screen keyboard (gamepad); a real keyboard types straight into the field
    local kw = (W - 2 * pad) / 10
    local kh = kw * 1.05
    local top = fy + fh + H * 0.04
    for r = 1, #KEYS do
        local row = KEYS[r]
        for c = 1, #row do
            local k = row[c]
            local x, y = X + pad + (c - 1) * kw, top + (r - 1) * kh
            local w = if k == "OK" then kw * 2 else kw
            local sel = r == ky and c == kx
            rect(x + 2, y + 2, w - 4, kh - 4, if k == "OK" then GREEN elseif sel then WHITE else CARD, 4)
            local col = if k == "OK" or sel then BLACK else WHITE
            text(x + w / 2, y + kh * 0.22, k, col, F.small, 1)
            if sel and k == "OK" then
                vise.ui.draw_rect_outline(x + 1, y + 1, w - 2, kh - 2, 1, 1, 1, 1, 4, 2)
            end
        end
    end
    local hy = top + #KEYS * kh + 8
    text(X + W / 2, hy, "A taper  X effacer  Y chercher  B retour", GREY, F.small, 1)
end

local function draw_login(X: number, Y: number, W: number, H: number)
    local f_title, f_body = F.title, F.small
    local s = W * 0.38
    vise.ui.draw_image(LOGO, X + (W - s) / 2, Y + H * 0.12, s, s, 1, 1, 1, 1)
    text(X + W / 2, Y + H * 0.12 + s + 20, "Ta bibliothèque", WHITE, f_title, 1)
    text(X + W / 2, Y + H * 0.12 + s + 20 + H * 0.06, "Une seule fois : relie ton compte", GREY, f_body, 1)
    text(X + W / 2, Y + H * 0.12 + s + 20 + H * 0.10, "pour tes playlists et le volume", GREY, f_body, 1)
    local bw, bh = W * 0.62, H * 0.075
    local bx, by = X + (W - bw) / 2, Y + H * 0.72
    rect(bx, by, bw, bh, GREEN, bh / 2)
    text(X + W / 2, by + bh * 0.22, "Se connecter", BLACK, f_body, 1)
    text(X + W / 2, by + bh + 14, "S'ouvre dans ton navigateur (Alt+Tab)", GREY, f_body, 1)
end

-- ---------------------------------------------------------------- events --

vise.events.on("spotify:state", function(p: any)
    local old_volume = st.volume
    st = p
    st.title = p.title or ""
    st.artist = p.artist or ""
    st.cover = p.cover or ""
    st.progress_ms = p.progress_ms or 0
    st.duration_ms = p.duration_ms or 0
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

vise.events.on("spotify:error", function(p: any)
    local msg = tostring(p and p.message or "erreur")
    vise.log("spotify_phone: " .. msg)
    loading = false
    say(msg)
end)

vise.events.on("spotify:list", function(p: any)
    loading = false
    if p.kind == "playlists" then
        library = { SEARCH_ROW }
        for _, it in ipairs(p.items or {}) do
            table.insert(library, it)
        end
        lib_sel = 1
        screen = "library"
    elseif p.kind == "search" then
        results = p.items or {}
        res_sel = 1
        screen = "results"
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

local function pressed(key: string, pad: string): boolean
    return vise.input.just_pressed(key) or vise.input.pad_just_pressed(pad)
end

-- Native phone screen (VISE phone glass, local addition). The phone's screen is a
-- 512x1024 sRGB render target (measured on 1.0.2.1); the app is drawn into it so the
-- game shows it on the 3D phone. Without it, the old overlay is drawn instead.
local glass_sel = -1
local glass_wait = 0

local function pick_glass(): boolean
    local ui = vise.ui
    if type(ui.glass_debug) ~= "function" then
        return false
    end
    glass_wait -= 1
    if glass_wait > 0 then
        return glass_sel >= 0
    end
    glass_wait = 30 -- frames between checks
    -- The phone's screen: a 512x1024 sRGB render target with live views. Slots of the
    -- list are reused (VISE), so the one the game used last wins, not the highest.
    local best, best_last = -1, math.huge
    local n = ui.glass_debug(0)
    for i = 0, n - 1 do
        local _, line = ui.glass_debug(2, i)
        if string.find(line, " 512x1024 fmt=29 flags=0x1 ", 1, true) then
            local slots = tonumber(string.match(line, "slots=(%d+)")) or 0
            local last = tonumber(string.match(line, "last=([%d%.]+)s")) or math.huge
            if slots > 0 and last <= best_last then
                best, best_last = i, last
            end
        end
    end
    if best ~= ui.glass_debug(3) then
        ui.glass_debug(1, best)
        vise.log("spotify_phone: écran du téléphone " .. (if best >= 0 then "trouvé (#" .. tostring(best) .. ")" else "introuvable, overlay"))
    end
    glass_sel = best
    return best >= 0
end

-- The home screen's own arrows/buttons are off while the app is shown.
local inputs_off = false
local home_hold = 0.0
local inputs_logged = false
local function home_inputs(on: boolean)
    if inputs_off == not on then
        return
    end
    local gameui = vise.gameui
    if type(gameui) == "table" and type(gameui.phone) == "table" and type(gameui.phone.set_inputs) == "function" then
        local ok, why = gameui.phone.set_inputs(on)
        if not ok and not inputs_logged then
            inputs_logged = true
            vise.log("spotify_phone: touches de l'accueil non coupées: " .. tostring(why))
        end
        if ok or on then
            inputs_off = not on
        end
    end
end

local function open_app()
    visible = true
    native_page = false
    screen = "player"
    focus = 3
    poll_left = POLL_SECONDS
    cmd("state", { full = true }) -- full: also the volume (one Web API call per opening)
end

-- The home sends a focus event when it takes the focus back from an app page:
-- VISE counts them (nil on a VISE without the counter).
local function home_focus_seq(): number?
    local gameui = vise.gameui
    if type(gameui) == "table" and type(gameui.phone) == "table" and type(gameui.phone.focus_seq) == "function" then
        return gameui.phone.focus_seq()
    end
    return nil
end
local page_seq: number? = nil -- the count when the native page opened

-- Keys kept from the game (VISE local addition): over a native page the game would
-- take B/Backspace as its back and the letters as its own actions. 0 none, 1
-- B/Backspace/Escape (lists), 2 also the typing keys (search).
local key_block = 0
local function update_key_block()
    local want = 0
    if visible and native_page then
        if screen == "search" then
            want = 2
        elseif screen ~= "player" then
            want = 1
        end
    end
    if want == key_block then
        return
    end
    local set = vise.input.block_game_keys
    if set == nil then
        return -- older VISE: nothing to do
    end
    if not set(want) and want ~= 0 then
        vise.log("spotify_phone: blocage des touches du jeu indisponible")
    end
    key_block = want
end

-- From the phone tile: with a native page, the game has opened a real app page.
local function open_from_tile()
    open_app()
    native_page = NATIVE_PAGE_APP ~= 0
    page_seq = home_focus_seq()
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

-- Search field: a real keyboard types straight in (letters, digits, space),
-- a gamepad uses the on-screen keyboard. Keys are only polled on this screen.
local function handle_search(up: boolean, down: boolean, left: boolean, right: boolean)
    local input = vise.input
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
    if input.just_pressed("ESCAPE") then -- cancel the search, keep what was typed
        screen = "library"
        return
    end
    if input.just_pressed("BACKSPACE") then
        if query == "" then screen = "library" else query = string.sub(query, 1, -2) end
        return
    end
    if input.just_pressed("ENTER") then
        submit_search()
        return
    end

    if up then ky = math.max(1, ky - 1) end
    if down then ky = math.min(#KEYS, ky + 1) end
    if left then kx = math.max(1, kx - 1) end
    if right then kx = kx + 1 end
    kx = math.min(kx, #KEYS[ky])
    if input.pad_just_pressed("A") then
        local k = KEYS[ky][kx]
        if k == "OK" then
            submit_search()
        elseif k == "<-" then
            query = string.sub(query, 1, -2)
        else
            type_char(if k == "esp" then " " else k)
        end
    end
    if input.pad_just_pressed("X") then query = string.sub(query, 1, -2) end
    if input.pad_just_pressed("Y") then submit_search() end
    if input.pad_just_pressed("B") then screen = "library" end
end

local function handle_input()
    local up, down = pressed("UP", "DPAD_UP"), pressed("DOWN", "DPAD_DOWN")
    local left, right = pressed("LEFT", "DPAD_LEFT"), pressed("RIGHT", "DPAD_RIGHT")

    -- Over a native page, on the player the game gets B/Backspace and goes back to
    -- the home: the app closes with it. On our other screens the game does not see
    -- B, Backspace or Escape (block_game_keys), so they go back inside the app.
    if native_page and screen == "player" and pressed("BACKSPACE", "B") then
        visible = false
        native_page = false
        screen = "player"
        return
    end

    if screen == "search" then
        handle_search(up, down, left, right)
        return
    end
    local ok, back = pressed("ENTER", "A"), pressed("BACKSPACE", "B") or vise.input.just_pressed("ESCAPE")

    if screen == "results" then
        if up then res_sel = math.max(1, res_sel - 1) end
        if down then res_sel = math.min(#results, res_sel + 1) end
        if ok and results[res_sel] ~= nil then
            local it = results[res_sel]
            cmd("play", { context = it.context, uri = it.uri })
            screen = "player"
            focus = 3
        end
        if back then screen = "search" end
        return
    end

    if screen == "login" then
        if ok then
            cmd("login")
            say("Connecte-toi dans le navigateur (Alt+Tab)")
        elseif back then
            screen = "player"
        end
        return
    end

    if screen == "player" then
        if left then focus = math.max(1, focus - 1) end
        if right then focus = math.min(5, focus + 1) end
        if up or down then
            if st.volume >= 0 then
                st.volume = math.clamp(st.volume + (if up then 10 else -10), 0, 100)
                vol_left = 2.0
                cmd("volume", { percent = st.volume })
            elseif not st.logged_in then
                say("Volume : relie ton compte (Bibliothèque)")
            end
        end
        if ok then
            if focus == 1 then
                st.shuffle = not st.shuffle
                cmd("shuffle")
            elseif focus == 2 then
                cmd("prev")
            elseif focus == 3 then
                if st.playing or st.routed then
                    st.playing = not st.playing -- feels instant; the next state confirms
                end
                cmd("toggle")
            elseif focus == 4 then
                cmd("next")
            elseif not st.logged_in then
                screen = "login"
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
            focus = 3
        end
        if back then screen = "library" end
    end
end

-- ---------------------------------------------------------------- loop --

local tile_id: number? = nil
local tile_tried = false
local was_open = false

vise.on_tick(function(dt: number)
    clock += dt
    toast_left = math.max(0, toast_left - dt)
    vol_left = math.max(0, vol_left - dt)
    GameUI.update()

    local gameui = vise.gameui
    if not tile_tried and type(gameui) == "table" and gameui.available() then
        tile_tried = true
        local opts: any = { id = "spotify_phone", label = "Spotify", icon_path = LOGO, on_open = open_from_tile }
        if NATIVE_PAGE_APP ~= 0 then
            opts.stock_id = NATIVE_PAGE_APP
        end
        local id, why = GameUI.phone.app(opts)
        if id == nil and NATIVE_PAGE_APP ~= 0 then
            -- No clone tile on this VISE: fall back to the overlay tile.
            vise.log("spotify_phone: page native refusée (" .. tostring(why) .. "), tuile simple")
            NATIVE_PAGE_APP = 0
            opts.stock_id = nil
            id, why = GameUI.phone.app(opts)
        end
        tile_id = id
        vise.log("spotify_phone: tuile téléphone " .. (if id ~= nil then "ajoutée" else "refusée: " .. tostring(why))
            .. (if NATIVE_PAGE_APP ~= 0 then string.format(" (page native 0x%08X)", NATIVE_PAGE_APP) else ""))
        -- Phone screen measured in game (VODKA borderless 16:9, phone held in hand): VISE's default
        -- rect (0.775, 0.445) is to the right of the phone.
        local ok, err = PhoneApp.calibrate(0.381, 0.180, 0.188, 0.632)
        vise.log("spotify_phone: zone écran " .. (if ok then "calée" else "non calée: " .. tostring(err)))
    end

    if vise.input.just_pressed(HOTKEY) then
        if visible then
            visible = false
            native_page = false
        else
            open_app()
        end
    end

    -- Closing the game phone closes the app too.
    if type(gameui) == "table" and type(gameui.phone) == "table" then
        local open = gameui.phone.is_open()
        if was_open and not open then
            visible = false
            native_page = false
        end
        -- The native page closed (B on the pad, Backspace, anything): the home took the focus back.
        if visible and native_page and page_seq ~= nil then
            local seq = home_focus_seq()
            if seq ~= nil and seq ~= page_seq then
                visible = false
                native_page = false
                screen = "player"
            end
        end
        was_open = open
    end

    -- The B that closed the app may reach the phone a few frames later: the home
    -- gets its buttons back 0.3 s after the app is hidden.
    -- Over a native page the game already keeps the home's buttons away from the app.
    if visible and not native_page then
        home_hold = 0.3
        home_inputs(false)
    else
        home_hold -= dt
        if home_hold <= 0 then
            home_inputs(true)
        end
    end

    if visible then
        handle_input()
    end
    update_key_block()
    if visible then
        poll_left -= dt
        if poll_left <= 0 then
            poll_left = POLL_SECONDS
            cmd("state")
        end
    end
end)

vise.ui.on_hud(function()
    if not visible then
        return
    end
    local X, Y, W, H
    local on_glass = false
    if pick_glass() then
        local gw, gh = vise.ui.glass_begin()
        if gw ~= nil then
            X, Y, W, H = 0, 0, gw, gh
            on_glass = true
        end
    end
    if not on_glass then
        local r = PhoneApp.screen_pixels()
        X, Y, W, H = r.x, r.y, r.w, r.h
    end
    fonts_for(H)
    vise.ui.push_clip_rect(X, Y, W, H)
    rect(X, Y, W, H, BG, if on_glass then 0 else 14)
    if screen == "login" then
        draw_login(X, Y, W, H)
    elseif screen == "player" then
        draw_player(X, Y, W, H)
    elseif screen == "library" then
        draw_list(X, Y, W, H, "Ta bibliothèque", library, lib_sel, "library")
    elseif screen == "search" then
        draw_search(X, Y, W, H)
    elseif screen == "results" then
        draw_list(X, Y, W, H, "« " .. query .. " »", results, res_sel, "results")
    else
        draw_list(X, Y, W, H, tracks_name, tracks, tracks_sel, "tracks")
    end
    if toast_left > 0 then
        local f = F.small
        local th = H * 0.07
        rect(X + 10, Y + H - th - 10, W - 20, th, TOAST_BG, 8)
        text(X + 20, Y + H - th - 10 + th * 0.28, fit(toast, f, W - 40), WHITE, f)
    end
    vise.ui.pop_clip_rect()
    if on_glass then
        vise.ui.glass_end()
    end
end)

vise.on_unload(function()
    home_inputs(true)
    if tile_id ~= nil then
        GameUI.phone.remove("app", tile_id)
    end
end)
