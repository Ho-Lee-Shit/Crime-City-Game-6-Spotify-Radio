//! The phone app script must compile with Luau (catches typos before the game sees them).
#[test]
fn spotify_phone_luau_compiles() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/spotify_phone.luau")).unwrap();
    let lua = mlua::Lua::new();
    assert!(lua.load("local x = if then").into_function().is_err(), "the check must catch errors");
    if let Err(e) = lua.load(&src).set_name("spotify_phone.luau").into_function() {
        panic!("{e}");
    }
}
