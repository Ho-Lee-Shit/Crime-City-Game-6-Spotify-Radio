//! Runs scripts/spotify_phone.luau for real (Luau VM) against a strict stand-in for the official
//! VISE (fake_vise.luau): the tile, the player, the link screen, the library, the search, the 3D
//! phone and its fallbacks. Catches runtime errors and any use of a function VISE does not have.

const FAKE_VISE: &str = include_str!("fake_vise.luau");

const SCENARIO: &str = r##"
PLAYING = { logged_in = true, spotify = true, playing = true, title = "X", artist = "Y", cover = "",
    progress_ms = 0, duration_ms = 240000, routed = true, radio_mod = true }
function TO_LIBRARY() for _ = 1, 3 do press({ "RIGHT" }) end; press({ "ENTER" }) end

-- 1. the tile opens the Weather page under the app
TICK(1 / 30)
assert(TILE ~= nil and TILE.label == "Spotify", "no tile")
assert(TILE.stock_id == EXPECT_STOCK, "stock page " .. tostring(TILE.stock_id))
PHONE_OPEN = true
TICK(1 / 30)
launch()
assert(last_cmd() == "state" and EMITS[#EMITS].name == "spotify:cmd", "full state on open")

-- 2. the player
EV["spotify:state"]({ logged_in = false, spotify = true, playing = true, title = "Blinding Lights", artist = "The Weeknd",
    cover = "spotify_phone/covers/a.jpg", progress_ms = 71000, duration_ms = 200000, routed = true, radio_mod = true, volume = 80 })
local f = frame()
has(f, "Blinding Lights"); has(f, "1:11"); has(f, "Son du jeu")
assert(string.find(PICTURE, "spotify_phone/covers/a.jpg", 1, true), "the cover is in the picture")
press({ "ENTER" })
assert(last_cmd() == "toggle")
press({ "DOWN" })
assert(last_cmd() == "volume" and EMITS[#EMITS].p.percent == 70)

-- 3. the library, not linked then linked
TO_LIBRARY()
has(frame(), "Se connecter")
assert(KEYS == 1, "Back kept from the game on sub-pages")
press({ "ENTER" })
assert(last_cmd() == "login")
EV["spotify:state"]({ logged_in = true, spotify = true, playing = false, title = "Été « à Lyon »", artist = "Z", cover = "",
    progress_ms = 0, duration_ms = 0, routed = true, radio_mod = true })
assert(last_cmd() == "playlists", "library asked once linked")
EV["spotify:list"]({ kind = "playlists", items = { { name = "Titres likés", sub = "", uri = "liked" }, { name = "Road trip", sub = "Playlist", uri = "spotify:playlist:a" } } })
has(frame(), "Road trip")

-- 4. the search: typing keys kept from the game, then back to it
press({ "ENTER" })
has(frame(), "Rechercher")
has(frame(), "Xbox : A taper"); has(frame(), "PC : taper"); has(frame(), "Maj droite"); has(frame(), "Retour arrière quitte")
assert(KEYS == 2, "search blocks typing keys only, leaving native Back to the game: " .. KEYS)
local block_typing_count = 0
for _, e in ipairs(EMITS) do if e.p and e.p.cmd == "block_typing" then block_typing_count += 1 end end
assert(block_typing_count > 0, "search asks ViceHook to block typing keys every frame")
press({ 0x44 }); press({ 0x41 }); press({ 0x46 }); press({ 0x54 }) -- blocked at the ViceHook layer: no typing from VISE
EV[APP .. ":glass"]({ typed = { { text = "daft", delete = false } } }) -- the native physical-key capture feeds the field
has(frame(), "daft")
-- gamepad X erases one character; the old BKSP button is gone, so OK cannot be mistaken for it
press({}, { "X" })
has(frame(), "daf")
EV[APP .. ":glass"]({ typed = { { text = "t", delete = false } } })
has(frame(), "daft")
press({ "ENTER" }) -- Enter stays unblocked and uses normal VISE input to submit
assert(last_cmd() == "search" and EMITS[#EMITS].p.q == "daft")
EV["spotify:list"]({ kind = "search", items = { { name = "One More Time", sub = "Daft Punk", uri = "spotify:track:1", context = "spotify:album:1" } } })
has(frame(), "One More Time")
press({ "ENTER" })
assert(last_cmd() == "play" and EMITS[#EMITS].p.uri == "spotify:track:1")
f = frame()
has(f, "LECTURE EN COURS"); has(f, "Été « à Lyon »")
assert(KEYS == 0, "keys given back on the player")

-- 9. only what changes is sent: a still screen costs nothing, a playing song one picture a second
for _ = 1, 100 do TICK(0.06) end -- toasts and the volume bar are gone
local pictures, news = PICTURES, NEWS
for _ = 1, 60 do TICK(1 / 30) end
assert(PICTURES == pictures, "a still screen was sent " .. (PICTURES - pictures) .. " times")
assert(NEWS - news >= 4 and NEWS - news <= 7, "signs of life: " .. (NEWS - news))
EV[APP .. ":state"](PLAYING)
pictures = PICTURES
for _ = 1, 90 do TICK(1 / 30) end -- 3 s
assert(PICTURES - pictures >= 3 and PICTURES - pictures <= 12, "a playing song: " .. (PICTURES - pictures) .. " pictures in 3 s")

-- 10. the phone put away closes the app; a few closed frames (a page opening) do not
PHONE_OPEN = false
TICK(0.1)
PHONE_OPEN = true
TICK(0.1)
assert(PICTURE ~= nil, "a blink of the phone is not a closed phone")
PHONE_OPEN = false
TICK(0.2); TICK(0.2)
assert(PICTURE == nil and overlay() == "", "hidden when the phone closes")
assert(KEYS == 0, "keys given back")

-- 11. no hotkey any more: the app opens from the phone only
press({ "F8" })
assert(PICTURE == nil and overlay() == "", "F8 does nothing")
PHONE_OPEN = true
TICK(1 / 30)
press({ "F8" })
assert(PICTURE == nil and overlay() == "", "F8 does nothing over the home either")

-- 13. a Back too short for the script but seen by the game closes the app with its page
launch()
has(frame(), "LECTURE EN COURS")
assert(KEYS == 0, "over its page, on the player, the game sees Back")
EV[APP .. ":glass"]({ live = true, back = 1, keys = true, pads = true })
TICK(1 / 30)
assert(PICTURE ~= nil and KEYS == 0, "1.1.1: the picture stays while the game slides its page away (else Météo shows)")
for _ = 1, 36 do TICK(1 / 30) end
assert(PICTURE == nil and overlay() == "", "closed with the game's page")

-- 14. the phone's screen cannot be reached: VISE's overlay after 0.7 s, nothing lost
ASI = false
launch()
assert(overlay() == "", "first, a moment to find the screen")
for _ = 1, 30 do TICK(1 / 30) end
has(overlay(), "LECTURE EN COURS")
press({ "BACKSPACE" })
ASI = true

-- 15. keys that cannot be kept from the game: Back in a list left the page too, the app follows
launch()
EV[APP .. ":glass"]({ live = true, back = 0, keys = false, pads = false })
TO_LIBRARY()
EV[APP .. ":glass"]({ live = true, back = 0, keys = false, pads = false })
press({ "BACKSPACE" })
for _ = 1, 36 do TICK(1 / 30) end
assert(PICTURE == nil and overlay() == "", "Back closes everything there")

-- 16. vise-mnk (the keyboard as a gamepad): no key counts twice, an x is a letter, not "erase"
launch()
press_mnk("ENTER", "A")
assert(last_cmd() == "toggle")
local n = #EMITS
press_mnk("ENTER", "A")
assert(#EMITS - n <= 2 and last_cmd() == "toggle", "one press, one command")
TO_LIBRARY()
EV["spotify:list"]({ kind = "playlists", items = {} })
press_mnk("ENTER", "A") -- the first row: search, and nothing typed by the A
EV["spotify:list"]({ kind = "playlists", items = { { name = "Late", sub = "", uri = "liked" } } }) -- a second, late answer
assert(KEYS == 2, "a late playlists answer keeps the search open: " .. KEYS)
has(frame(), "Xbox : A taper"); has(frame(), "PC : taper"); has(frame(), "Retour arrière quitte")
for _ = 1, 45 do EV[APP .. ":glass"]({ typed = { { text = "", delete = true } } }) end -- native Delete erases without Back
assert(KEYS == 2, "still in search after Delete")
press({ "ENTER" })
press_mnk(0x41, "LB"); press_mnk(0x58, "X"); press_mnk("SPACE", "X"); press_mnk(0x59, "Y")
EV[APP .. ":glass"]({ typed = { { text = "ax y", delete = false } } }) -- MNK keys were blocked, so only this arrives once
has(frame(), "ax y")
-- Backspace is no longer swallowed by search: the native phone gets it and closes through its own Back path
local blocked_before_close = 0
for _, e in ipairs(EMITS) do if e.p and e.p.cmd == "block_typing" then blocked_before_close += 1 end end
press({ "BACKSPACE" })
for _ = 1, 36 do TICK(1 / 30) end
assert(PICTURE == nil and overlay() == "", "Backspace on search quits the phone through native Back")
assert(KEYS == 0, "keys returned after native Back")
local blocked_after_close = 0
for _, e in ipairs(EMITS) do if e.p and e.p.cmd == "block_typing" then blocked_after_close += 1 end end
assert(blocked_after_close >= blocked_before_close and blocked_after_close <= blocked_before_close + 1, "per-frame typing blocks stop with search; only the closing tick may still block")

-- 17. the gear: settings, language and "keep keys from the game", kept in vise.storage
launch()
EV[APP .. ":state"](PLAYING)
for _ = 1, 3 do press({ "LEFT" }) end -- previous, shuffle, round to the gear
press({ "ENTER" })
f = frame()
    has(f, "Paramètres"); has(f, "Français"); has(f, "Bloquer les touches du jeu"); has(f, "Mode fête (fort hors voiture)")
    has(f, "expérimental, peut ne pas fonctionner comme prévu")
has(f, "Xbox : A changer"); has(f, "PC : Entrée ou flèches changer")
assert(KEYS == 1, "Back kept on the settings page: " .. KEYS)
press({ "ENTER" })
    f = frame(); has(f, "Settings"); has(f, "English"); has(f, "Xbox: A change"); has(f, "PC: Enter or arrows change")
    has(f, "experimental, may not work as intended")
assert(STORE.lang == "en", "language kept")
EV[APP .. ":error"]({ message = "Mets tes écouteurs ou la radio sur Spotify" })
has(frame(), "Put your earbuds or the car radio on the Spotify station")
press({ "DOWN" }); press({ "RIGHT" })
has(frame(), "Off")
assert(STORE.block_keys == false and KEYS == 0, "nothing kept from the game: " .. KEYS)
press({ "LEFT" })
assert(STORE.block_keys == true and KEYS == 1)
press({ "DOWN" }); press({ "RIGHT" })
has(frame(), "Station volume"); has(frame(), "+3 dB")
assert(STORE.boost == 3 and last_cmd() == "boost" and EMITS[#EMITS].p.db == 3)
press({ "LEFT" }); press({ "LEFT" })
assert(STORE.boost == 9 and EMITS[#EMITS].p.db == 9, "wraps round")
press({ "RIGHT" })
assert(STORE.boost == 0 and EMITS[#EMITS].p.db == 0)
-- bass boost: two independent rows directly under station volume, both kept in vise.storage
press({ "DOWN" }); press({ "RIGHT" })
has(frame(), "Bass boost · Car audio"); has(frame(), "+2 dB")
assert(STORE.bass_car == 2 and last_cmd() == "bass" and EMITS[#EMITS].p.car == 2 and EMITS[#EMITS].p.earbuds == 0)
press({ "RIGHT" }); press({ "LEFT" }); press({ "LEFT" })
assert(STORE.bass_car == 0 and EMITS[#EMITS].p.car == 0, "car bass steps around")
press({ "LEFT" })
assert(STORE.bass_car == 12 and EMITS[#EMITS].p.car == 12, "car bass wraps to +12")
press({ "DOWN" }); press({ "RIGHT" })
has(frame(), "Bass boost · Headphones / earbuds"); has(frame(), "+2 dB")
assert(STORE.bass_earbuds == 2 and last_cmd() == "bass" and EMITS[#EMITS].p.car == 12 and EMITS[#EMITS].p.earbuds == 2, "earbuds change without touching car")
press({ "LEFT" }); press({ "LEFT" })
assert(STORE.bass_earbuds == 12 and EMITS[#EMITS].p.earbuds == 12 and EMITS[#EMITS].p.car == 12)
-- Party mode: outside car only, a plain saved on/off toggle (arrows or Enter/A)
local function last_party()
    for i = #EMITS, 1, -1 do if EMITS[i].p and EMITS[i].p.cmd == "party" then return EMITS[i].p end end
end
press({ "DOWN" })
f = frame(); has(f, "Party mode (loud outside car)"); has(f, "Settings")
press({ "RIGHT" })
assert(STORE.party_mode == true, "Party mode saved on: " .. tostring(STORE.party_mode))
assert(last_party() and last_party().on == true, "Party mode command on")
has(frame(), "On")
press({ "ENTER" })
assert(STORE.party_mode == false and last_party().on == false, "A/Enter toggles Party mode off")
press({ "LEFT" })
assert(STORE.party_mode == true and last_party().on == true, "left toggles Party mode back on")
for _ = 1, 5 do press({ "UP" }) end
press({ "ENTER" })
has(frame(), "Paramètres")
press({ "BACKSPACE" })
has(frame(), "LECTURE EN COURS")
-- Spotify's own volume turned down: said on the player, gone once it is up again
local quiet = table.clone(PLAYING)
quiet.volume = 40
EV[APP .. ":state"](quiet)
has(frame(), "Volume Spotify à 40 %")
for _ = 1, 4 do press({ "UP" }) end
assert(last_cmd() == "volume" and EMITS[#EMITS].p.percent == 80)
has(frame(), "Son dans tes écouteurs")

-- 17b. the account row: only A / Enter asks for the browser
press({ "ENTER" }); for _ = 1, 6 do press({ "DOWN" }) end
local before = #EMITS
press({ "RIGHT" }); press({ "LEFT" })
for i = before + 1, #EMITS do assert(EMITS[i].p.cmd ~= "login", "arrows do not link") end
has(frame(), "Compte Spotify"); has(frame(), "Relier à nouveau")
press({ "ENTER" })
assert(last_cmd() == "login")
press({ "BACKSPACE" })

-- 17c. like, position, queue, repeat
local function sent_cmd(name, from) for i = from + 1, #EMITS do if EMITS[i].p.cmd == name then return EMITS[i].p end end end
launch()
EV[APP .. ":state"](PLAYING)
for _ = 1, 5 do press({ "RIGHT" }) end -- play, next, repeat, library, queue, like
press({ "ENTER" })
assert(last_cmd() == "like"); has(frame(), "Ajouté aux titres likés")
EV[APP .. ":state"](PLAYING)
press({ "ENTER" })
has(frame(), "Retiré des titres likés") -- the poll in between kept the heart
EV[APP .. ":song"]({ title = "X", liked = true })
EV[APP .. ":song"]({ title = "another song", liked = false }) -- late: ignored
press({ "ENTER" })
has(frame(), "Retiré des titres likés")
EV[APP .. ":error"]({ message = "Relie ton compte à nouveau : Paramètres > Compte Spotify" })
has(frame(), "Relie ton compte à nouveau")
press({ "RIGHT" }); press({ "ENTER" }) -- the bar
has(frame(), "+10 s")
assert(KEYS == 1, "Back kept from the game while seeking: " .. KEYS)
before = #EMITS
press({ "RIGHT" }); press({ "RIGHT" }); press({ "RIGHT" }); press({ "LEFT" })
assert(sent_cmd("seek", before) == nil, "nothing sent while it moves")
for _ = 1, 15 do TICK(1 / 30) end
local s = sent_cmd("seek", before)
assert(s ~= nil and s.ms >= 20000 and s.ms <= 22000, "one position sent: " .. tostring(s and s.ms))
before = #EMITS
for _ = 1, 30 do TICK(1 / 30) end
assert(sent_cmd("seek", before) == nil, "sent once")
press({ "BACKSPACE" })
has(frame(), "LECTURE EN COURS")
assert(KEYS == 0 and not string.find(frame(), "+10 s", 1, true), "Back leaves the bar, not the app")
press({ "LEFT" }); press({ "LEFT" }); press({ "ENTER" }) -- the queue
assert(last_cmd() == "queue" and KEYS == 1)
EV[APP .. ":list"]({ kind = "queue", items = { { name = "Now song", sub = "A", now = true }, { name = "Next song", sub = "B", now = false } } })
has(frame(), "File d'attente"); has(frame(), "Next song")
press({ "DOWN" }); press({ "DOWN" }); press({ "ENTER" })
has(frame(), "Next song")
local other = table.clone(PLAYING)
other.title = "Z"
EV[APP .. ":state"](other)
assert(last_cmd() == "queue", "a new song: the queue is asked again")
press({ "BACKSPACE" })
press({ "LEFT" }); press({ "LEFT" }) -- library, repeat
for _, want in ipairs({ "Répéter la playlist", "Répéter ce titre", "Répétition désactivée" }) do
    press({ "ENTER" })
    assert(last_cmd() == "repeat"); has(frame(), want)
end
for _ = 1, 5 do press({ "LEFT" }) end -- next, play, previous, shuffle, round to the gear

-- 18. a PlayStation pad: VODKA reads it without XInput, the game sees B too: B on a sub-page
-- closes the app with the game's page instead of leaving it over the home screen
PAD_INFO = { type = "dualsense", backend = "sdl3", name = "DualSense Wireless Controller" }
EV[APP .. ":glass"]({ live = true, back = 0, keys = true, pads = true })
press({ "ENTER" }) -- the gear still has the focus
has(frame(), "Paramètres")
press({}, { "B" })
for _ = 1, 40 do TICK(1 / 30) end
assert(PICTURE == nil and overlay() == "", "B closed the app as the game left its page")
-- VISE's own virtual pad (the keyboard through vise-mnk) is still filtered by the .asi
PAD_INFO = { type = "xbox", backend = "sdl3", name = "VISE Virtual Controller" }
launch()
EV[APP .. ":glass"]({ live = true, back = 0, keys = true, pads = true })
TO_LIBRARY()
press({}, { "B" })
has(frame(), "LECTURE EN COURS")
PAD_INFO = { type = "xbox", backend = "xinput", name = "XInput Controller" }

UNLOAD()
assert(REMOVED == 7, "tile removed on unload")
return #EMITS
"##;

fn run(taken: &str, expect_stock: &str) {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/spotify_phone.luau")).unwrap();
    let lua = mlua::Lua::new();
    lua.globals().set("APP", "spotify").unwrap();
    lua.load("STORE = { lang = 'fr' }").exec().unwrap(); // the scenario reads the French texts
    lua.load(FAKE_VISE).set_name("fake_vise").exec().unwrap();
    lua.load(taken).exec().unwrap();
    lua.load(&src).set_name("spotify_phone.luau").exec().unwrap_or_else(|e| panic!("load: {e}"));
    lua.load(format!("EXPECT_STOCK = {expect_stock}")).exec().unwrap();
    let n = lua.load(SCENARIO).set_name("scenario").eval::<i64>().unwrap_or_else(|e| panic!("{e}"));
    assert!(n > 10);
}

#[test]
fn app_runs_on_the_weather_page() {
    run("", "0x5E18DE2B");
}

/// A first install speaks English; the bridge's French messages are put into English.
#[test]
fn english_by_default() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/spotify_phone.luau")).unwrap();
    let lua = mlua::Lua::new();
    lua.globals().set("APP", "spotify").unwrap();
    lua.load(FAKE_VISE).set_name("fake_vise").exec().unwrap();
    lua.load("STORE = { bass_car = 4, bass_earbuds = 10, party_mode = true }").exec().unwrap();
    lua.load(&src).set_name("spotify_phone.luau").exec().unwrap_or_else(|e| panic!("load: {e}"));
    lua.load(r#"
        PHONE_OPEN = true
        for _ = 1, 3 do TICK(1 / 30) end
        launch()
        has(frame(), "NOW PLAYING")
        local bass
        for _, e in ipairs(EMITS) do if e.p and e.p.cmd == "bass" then bass = e.p end end
        assert(bass and bass.car == 4 and bass.earbuds == 10, "saved bass boosts are sent when the app opens")
        local party
        for _, e in ipairs(EMITS) do if e.p and e.p.cmd == "party" then party = e.p end end
        assert(party and party.on == true, "saved Party mode is sent when the app opens")
        EV["spotify:error"]({ message = "Refusé: Premium requis ou playlist d'un autre compte" })
        has(frame(), "Refused: Premium needed")
        assert(STORE.lang == nil, "nothing written until the player chooses")
    "#).set_name("english").exec().unwrap_or_else(|e| panic!("{e}"));
}
