//! From the real script to the real picture on the 3D phone: the script runs on the stand-in VISE
//! with the real letter widths, its shapes are drawn by src/phone/raster.rs.
//! The pictures are written to target/phone/*.png to look at.

use std::time::Instant;
use spotify_phone::phone::raster::Raster;

const SCENARIO: &str = r##"
SHOTS = {}
local function shot(name) for _ = 1, 120 do TICK(0.06) end; SHOTS[name] = PICTURE end
TICK(1 / 30); PHONE_OPEN = true; TICK(1 / 30); launch()
EV["spotify:state"]({ logged_in = true, spotify = true, playing = false, title = "Été à « Paris » – l’amour", artist = "Édith & Zoé",
    cover = "spotify_phone/icon.png", progress_ms = 71000, duration_ms = 200000, routed = true, radio_mod = true, volume = 80, shuffle = true })
shot("1-player")
for _ = 1, 3 do press({ "RIGHT" }) end; press({ "ENTER" })
EV["spotify:list"]({ kind = "playlists", items = { { name = "Titres likés", sub = "", uri = "liked" }, { name = "Road trip", sub = "Playlist", uri = "spotify:playlist:a" } } })
shot("2-library")
press({ "ENTER" })
for _, k in ipairs({ 0x44, 0x41, 0x46, 0x54 }) do press({ k }) end
shot("3-search")
press({ "ENTER" })
EV["spotify:list"]({ kind = "search", items = { { name = "One More Time", sub = "Daft Punk • Discovery", uri = "spotify:track:1", context = "spotify:album:1" } } })
shot("4-results")
launch()
for _ = 1, 3 do press({ "LEFT" }) end
press({ "ENTER" })
shot("5-settings")
press({ "BACKSPACE" })
EV["spotify:state"]({ logged_in = true, spotify = true, playing = false, title = "One More Time", artist = "Daft Punk",
    cover = "spotify_phone/icon.png", progress_ms = 0, duration_ms = 320000, routed = false, radio_mod = true, volume = 80 })
for _ = 1, 30 do TICK(0.06) end
EV["spotify:error"]({ message = "Mets tes écouteurs ou la radio sur Spotify" })
for _ = 1, 3 do TICK(0.06) end
SHOTS["6-play-refused"] = PICTURE
launch()
EV["spotify:state"]({ logged_in = true, spotify = true, playing = false, title = "One More Time", artist = "Daft Punk", repeat_mode = "track",
    cover = "spotify_phone/icon.png", progress_ms = 90000, duration_ms = 320000, routed = true, radio_mod = true, volume = 100 })
EV["spotify:song"]({ title = "One More Time", liked = true })
for _ = 1, 5 do press({ "RIGHT" }) end
shot("7-liked")
press({ "RIGHT" }); press({ "ENTER" })
shot("8-seek")
press({ "BACKSPACE" }); press({ "LEFT" }); press({ "LEFT" })
shot("9-queue-button")
press({ "ENTER" })
EV["spotify:list"]({ kind = "queue", items = { { name = "One More Time", sub = "Daft Punk", now = true }, { name = "Aerodynamic", sub = "Daft Punk", now = false }, { name = "Digital Love", sub = "Daft Punk", now = false } } })
shot("10-queue")
"##;

#[test]
fn the_script_draws_the_3d_phone() {
    let root = env!("CARGO_MANIFEST_DIR");
    let lua = mlua::Lua::new();
    lua.globals().set("APP", "spotify").unwrap();
    lua.load(include_str!("fake_vise.luau")).set_name("fake_vise").exec().unwrap();
    let src = std::fs::read_to_string(format!("{root}/scripts/spotify_phone.luau")).unwrap();
    lua.load(&src).set_name("app").exec().unwrap();
    let mut art = Raster::new(format!("{root}/scripts").into());
    // the stand-in answers "hello" with made-up widths; the real ones come right after
    lua.load("TICK(1 / 30)").exec().unwrap();
    let fonts = lua.create_table().unwrap();
    fonts.set("regular", art.widths(false)).unwrap();
    fonts.set("bold", art.widths(true)).unwrap();
    lua.globals().set("REAL", fonts).unwrap();
    lua.load(r#"EV["spotify:glass"]({ fonts = REAL })"#).exec().unwrap();
    lua.load(SCENARIO).set_name("scenario").exec().unwrap_or_else(|e| panic!("{e}"));
    let out = format!("{root}/target/phone");
    std::fs::create_dir_all(&out).unwrap();
    let shots: mlua::Table = lua.globals().get("SHOTS").unwrap();
    let mut n = 0;
    for pair in shots.pairs::<String, String>() {
        let (name, picture) = pair.unwrap();
        art.draw(picture.split('\n')); // first time: letters and images are prepared
        let t = Instant::now();
        let px = art.draw(picture.split('\n'));
        let took = t.elapsed();
        let lit = px.chunks(4).filter(|p| p[0] > 60 || p[1] > 60 || p[2] > 60).count();
        assert!(lit > 2000, "{name}: almost empty ({lit})");
        println!("{name}: {} bytes of shapes, drawn in {took:?}", picture.len());
        std::fs::write(format!("{out}/{name}.png"), art.png()).unwrap();
        n += 1;
    }
    assert_eq!(n, 10);
}
