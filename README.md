# Crime City Game 6 Spotify Radio + Spotify APP MOD

<p align="center"><img src="docs/images/logo.png" width="140" alt="Spotify APP MOD logo"></p>

A unified source release that puts **Spotify in the game's phone** and on the **Crime City Game 6 radio wheel**. The phone app is [LimPack's Spotify APP MOD](https://github.com/LimPack1/Spotify-app-mod-GTVI); the radio began as [c4k3ss's GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio). Merged source and radio station-label, icon and The Vault fixes: [Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio](https://github.com/Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio).

<p align="center"><a href="README.fr.md">🇫🇷 Version française</a></p>

![Spotify APP MOD screens](docs/images/showcase.png)
<sub>The phone-app screens are rendered from the app's real script with made-up covers (previews, not in-game captures).</sub>

> **Unofficial fan mod.** Not affiliated with or endorsed by Rockstar Games, Take-Two Interactive or Spotify.
> "GTA" and "Spotify" are trademarks of their owners, used only to describe what the mod works with.
> **No game file is included.** Read [Legal and privacy](#legal-and-privacy) before using it: live playback inside a game is against Spotify's developer terms.

## What you get

- **A Spotify phone app** on the in-game phone's *Spotify* tile: cover art, title, artist, progress, play/pause, previous/next, shuffle, repeat, queue, volume and liked-songs control.
- **Library and search** after a one-time account link: liked songs, up to 50 playlists, up to 50 songs per list, the first 10 search results, and playback continuing through the selected album.
- **Sound through the game:** Spotify is routed to a **Spotify** station on the radio wheel, in a car or through the character's earbuds on foot. Tuning in starts it; tuning out pauses it. The PC's speakers do not keep playing on their own.
- **Keyboard and gamepad input**, including an on-screen gamepad keyboard for search. The phone app's language and key handling are configurable in its Settings.
- **Radio wheel identity that leaves The Vault alone:** the custom *Spotify* station name, its own icon, song title/artist text, optional album-cover art, controller skip and beat-driven in-car dancing.
- **A complete, self-contained phone and radio package** for VISE, or a radio-only update for an existing installation. No game files are changed; everything runs in memory while the game is open.

The in-game phone app is available in **English or French** (gear → **Settings** → **Language**). The local browser setup page at `http://127.0.0.1:8888` is **English**.

Under **Station volume**, **Settings** has two independent dynamic bass controls: **Bass boost · Car audio** and **Bass boost · Headphones / earbuds**. Each cycles through Off and +2 to +12 dB in 2 dB steps and is saved between games alongside Station volume. The car curve applies while the player is in a vehicle; otherwise the headphones/earbuds curve applies. Both are bypassed at Off.

**Party mode (loud outside car)** is a saved On/Off setting for the car-speaker audio heard while you are outside the vehicle. It adds an **experimental +50 dB of input drive** in the same gain stage as Station volume and follows the existing bass-boost processing. The +50 dB is input headroom, not a promise of +50 dB more output loudness. Both ordinary radio and Party use independent low/high dynamics after a 513-tap linear-phase split at 160 Hz. Each band has its own stereo-linked, 8× oversampled limiter with slow recovery, so bass peaks cannot duck mids and highs and the bass waveform is not continuously gain-ridden. The two bands recombine only after limiting, then pass through a gentle final true-peak guard. Party owns separate filter and limiter state and currently uses the same balanced low/high ceilings and conservative 0.94 guard without low-band attenuation or high-frequency tilt; bass weight takes priority over the previous Party loudness boost. Ordinary limits the low band at 0.95 and the high band at 0.50; its bass boost still comes from the listener's existing EQ setting. Normal station volume with bass Off keeps its original bit-exact path. Party mode is inactive while you are inside the vehicle.

## Project history and included fixes

The original **vi_radio** is by [c4k3ss](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) (MIT). **LimPack** built the in-phone Spotify app, the VISE integration and scripts, the phone-aware radio engine and the quiet-station audio fixes, and released them as [Spotify APP MOD v1.3.0](https://github.com/LimPack1/Spotify-app-mod-GTVI) (MIT). Version **0.6.0** merges that complete v1.3.0 tree with the earlier Crime City Game 6 Spotify Radio fork v0.4.x.

### Radio UI fixes carried forward from Ho-Lee-Shit v0.4.x

- **The Vault keeps its own name, icon and music.** Earlier radio code renamed The Vault's text object and put the Spotify icon into The Vault's icon slot. That was the cause of The Vault showing Spotify's icon.
- **Spotify uses a separate hidden donor row.** The wheel row is the hidden **Thrillbilly Mud Club Radio** row (label key `0xfd094486`). Its real text label is retargeted to `Spotify`; the original Vault text object is only used as a vtable model and is never renamed.
- **The icon swap is on the donor's icon slot.** The donor row keeps its own icon key; the Spotify texture and optional album cover go there, followed by a radio UI refresh. The Vault's icon slot is not used or overwritten.
- **Song title and artist objects are prepared before the UI patch**, and station label resolution is caught both when already loaded and on later dictionary lookups.
- **The localhost Spotify linking page is translated to English**, along with the related error, success and browser-prompt messages.

### LimPack v1.3.0 retained in the merge

- The whole in-phone app, settings, English/French app text, phone-screen rendering, keyboard handling and VISE integration.
- The phone-aware radio station start/pause behavior and the `vi_spotify_routed` link.
- LimPack's audio fixes: 7.1 capture using only the front pair, the game's mixer volume no longer counted twice, the raised peak gate, the softer station limiter, and phone-controlled station volume boost. The station audio path is unchanged in v0.6.0.

### Intentionally not carried over

The earlier standalone v0.4.x build also added a separate fixed car EQ, bass/treble shelves and gain, a `-100 dB` direct-output change, and streamed-song loudness boosting. Those fixed effects are **not** carried over. In particular, `car_compensation`, `car_gain_db`, `car_bass_db`, `car_treble_db` and `verbose_log` from the old example config are not settings of this build; `car_audio.rs` is not included. The only bass effect is the opt-in, per-route phone control described above, and Off is an exact bypass.

### Updater

`vi_radio.toml` ships with `auto_update = off`; the code also defaults to off when the file is absent. If explicitly enabled, release checks point to **Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio**, not c4k3ss's upstream releases (which would overwrite the phone-integrated build). Keep `plugins/vi_radio.toml` so the setting stays explicit.

## Requirements

- **GTA VI, Xbox Series build 1.0.2.1**, on Windows 11. Upstream Spotify APP MOD targets VODKA and VISE; v0.6.0 was tested on Windows 11 with LARPMoreBetter and VISE 0.9.5. Windows 10 and Linux are untested.
- **VISE 0.8.0 or newer** for the phone app. The complete release includes the official VISE **0.9.8** bundle; LimPack tested v1.3.0 with VISE 0.8.0–0.9.8. A radio-only install needs an ASI loader such as VISE or larp's `mods` folder.
- The **Spotify desktop app** open on the PC. The web player and Spotify Connect from another device are not supported.
- A **Spotify Premium** account for playback control.
- Your own free **Spotify developer app Client ID** for library, search and volume. No Spotify password or shared secret is included.

## Installation

### Option A — complete bundle with VISE 0.9.8

Download `CrimeCityGame6SpotifyRadio-v0.6.0-with-VISE-0.9.8.zip` and check it against `SHA256SUMS.txt`.

1. Close the game.
2. Extract the zip. It contains a documentation folder and `mod-files/`.
3. **VODKA (upstream layout):** if you do not already have VISE, or want to update it, copy everything in `mod-files/` into the folder containing the `vodka.exe` your launcher starts. If you already have a configured VISE, **do not replace your modified `vise.ini`**; use Option B for the mod files instead.
4. **LARPMoreBetter (split layout):** its VISE root is the `bin` folder, not the launcher root. Copy `mod-files/plugins/*` into `larpMoreBetter\bin\plugins\` and `mod-files/scripts/*` into `larpMoreBetter\bin\scripts\`. Only add the bundled VISE core when VISE is not already installed; preserve your existing `vise.ini`.
5. Keep `plugins/vi_radio.toml` (`auto_update = off`). If upgrading from the old standalone radio release, remove the old `vi_radio.dll` and keep only one radio binary.
6. Start the game.

The mod files are:

```text
plugins/spotify_phone.asi
plugins/vi_radio.asi
plugins/vi_radio.toml
scripts/spotify_phone.luau
scripts/spotify_phone/icon.png
```

The optional full bundle adds the official VISE 0.9.8 loader, its Luau engine, profiles and libraries, and `ViceHook.dll`, `vise_core.dll`, `xinput1_4.dll`, `vise.ini`, `vise-bundle.json` and `licenses/`.

### Option B — mod only, or standalone radio

- **Spotify APP MOD on an existing VISE:** download `CrimeCityGame6SpotifyRadio-v0.6.0-mod-only.zip`; copy its `mod-files/plugins/*` and `mod-files/scripts/*` over the corresponding folders of your VISE root. Do not copy a VISE core or replace `vise.ini`.
- **Radio only:** download `vi_radio.zip` or `vi_radio.asi`, check the hash, and put `vi_radio.asi` in your loader's plugin folder (`larpMoreBetter\bin\plugins` here; larp's `mods` folder for that loader). Keep only one `vi_radio.*` loader binary. A `vi_radio.toml` with `auto_update = off` is recommended.

### First Spotify link

Open Spotify on the PC, then in game open the phone's *Spotify* tile → **Library** → **A / Enter** to log in. Alt+Tab back to the browser page at `http://127.0.0.1:8888`. On the Spotify developer dashboard create an app with **Redirect URI** exactly `http://127.0.0.1:8888/callback`, tick **Web API**, copy its **Client ID**, and paste it into the page. Accept Spotify's authorization, then return to the game. Without linking, the basic local media controls still work.

## Controls

### Phone app

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Open / close | *Spotify* phone tile; Backspace closes the player | tile; B closes |
| Select player controls | ← → | D-pad ← → |
| Volume | ↑ ↓ | D-pad ↑ ↓ |
| Like/unlike; change repeat | Enter | A |
| Move in the song | select progress, Enter, ← → (10 s), Enter to leave | A, D-pad ← →, A or B |
| Queue (view only) | ↑ ↓; Backspace leaves | D-pad ↑ ↓; B |
| Select / back | Enter / Backspace or Esc | A / B |
| Settings gear | ← from shuffle wraps to gear, Enter | D-pad ←, then A |
| Search | type letters/digits/Space; **Right Shift erases one character** (Delete also erases); Enter searches; Backspace keeps the game's native Back action and closes the phone | on-screen keyboard: A selects/types, X erases, Y searches, B exits |

The Settings gear controls app language, whether the app withholds its keys from the game, Spotify account re-linking, station volume, bass boost and Party mode. Settings include **Language** (English/French), **Keep keys from the game**, **Spotify account**, **Station volume** (Normal, +3, +6, +9 dB), **Bass boost · Car audio**, **Bass boost · Headphones / earbuds** (each Off, +2 … +12 dB), and **Party mode (loud outside car)** (Off/On; outside the vehicle only, experimental +50 dB).

While search is open, the mod blocks the game from receiving typing keys (letters such as Q/W/E/R/T, digits, Space, Delete, Right Shift and punctuation) so it does not move the character or open gameplay shortcuts. Enter, Backspace, Escape and pad B are not hidden from the native phone page. Search and Settings footers show both Xbox and PC control hints.

### Radio

- Pick the **Spotify** station in the car radio wheel, or use earbuds on foot. On foot, tune the radio to Spotify for sound through the game.
- Hold **D-pad left**, then **B / Circle** for next or **X / Square** for previous song, when `controller_skip = true`.
- The station may show the current Spotify cover as its icon when `album_art = true`; otherwise it uses the built-in Spotify icon.

## Radio configuration

Settings are optional. Copy `vi_radio/asi/vi_radio.toml.example` to `vi_radio.toml` beside `vi_radio.asi` and uncomment values. The format is one `key = value` per line; blanks and text after `#` are ignored; the last value wins.

| Key | Default | What it does |
| --- | --- | --- |
| `album_art` | `false` | Use the Spotify album cover from Windows media controls as the station icon; fall back to the built-in icon when unavailable. |
| `normalize_local_files` | `true` | Measure Spotify local files and lower ones that are too loud, as in LimPack's build. |
| `local_files_lufs` | `-14` | Local-file loudness target, range `-30` to `-5`. |
| `controller_skip` | `true` | Enable the controller next/previous handling above. |
| `pause_on_start` | `true` | Pause Spotify if it was already playing when the game world loaded. `false` leaves an already-playing session alone until the station takes it over. |
| `world_radios` | `false` | Let world radios tuned to Spotify play it too; such a radio can keep Spotify active while out of earshot. |
| `auto_update` | `off` | `off`, `ask` or `on`; default is off and updates target releases of Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio when enabled. Keep off unless a matching release asset exists. |
| `auto_update_rc` | `off` | Release candidates: `off`, `on` or `ask`; never freer than `auto_update`. |

The old v0.4.x `car_compensation`, `car_gain_db`, `car_bass_db`, `car_treble_db` and `verbose_log` options are not part of v0.6.0. `icon_rgba.bin` can still replace the built-in station icon by using a 256×256 RGBA image buffer; omit it to use the built-in Spotify icon. Existing `vi_radio.toml` and optional `icon_rgba.bin` can stay.

## Logs and troubleshooting

- `bin\plugins\vi_radio.log` next to the radio DLL records start-up, station label/icon setup, link state and errors. Look for `UI row ... donor station label 0xfd094486 ... (donor row)` and `radio UI refreshed for the new icon` to confirm the Vault-preserving path is active.
- `vise.log` records VISE plugin loading. The phone plugin logs `spotify-phone: ready`; VISE should report zero failed plugins.
- **No app in the phone:** VISE is missing, older than 0.8.0, or the files are not in its actual plugin/script folders. Check `vise.log`.
- **App is a flat overlay instead of on the 3D phone:** the mod did not find the phone screen in time; close/reopen the phone. Ensure the full v1.3.0+ `spotify_phone.asi` and `scripts/spotify_phone.luau` pair shipped in the release archive are both installed.
- **App opens but play says to select Spotify:** music intentionally plays only through the in-game Spotify station; use earbuds or car radio. Spotify desktop must be open with Premium.
- **Station is quiet:** set Spotify's own volume to 100%, Normalize volume on; raise radio volume in game and in Windows' volume mixer; then use gear → Settings → Station volume.
- **The Vault changed?** It should not. The v0.6.0 log should name donor label `0xfd094486` and the donor icon key, not the Vault icon key `0x718dc4e912037335`. The hidden donor's text label is intentionally changed to Spotify; The Vault's text, icon and music are untouched.
- **Old car/bass settings have no effect:** those options belong to the old standalone 0.4.x fork and were deliberately not ported. See `vi_radio/NOTICE.md`.
- **Another key-reading mod misbehaves:** phone Settings → **Keep keys from the game** → Off; your character may move while typing.
- **Antivirus removed VISE's Luau engine:** restore `plugins\vise-luau.asi` from the official VISE bundle included in the complete package; without it scripts do not load.
- If Spotify's app already runs without the game, the local phone controls use Windows media controls. Library/search/volume need the one-time account link.

## Updates and source

The release tag is **0.6.0**. It merges **LimPack Spotify APP MOD v1.3.0** (`b768a8d`) and the **Ho-Lee-Shit fork v0.4.1** (`b7d535a`). The canonical radio source is `vi_radio/asi/`; the canonical phone source is the repository root Rust crate and `scripts/spotify_phone.luau`. The old standalone v0.4.1 source remains in git history only.

Radio updates are off by default. If enabled in `vi_radio.toml`, `vi_radio` queries GitHub releases of `Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio`; enable them only after a matching release is published. The complete package is self-contained and does not need a network update to use its included components.

## Build from source

Requirements: Rust/rustup and Visual Studio 2022 C++ Build Tools. The radio pins Rust 1.100.1. Run from the repository root:

```powershell
cargo build --release                         # target\release\spotify_phone.dll -> plugins\spotify_phone.asi
cargo test --lib                              # phone crate tests
cd vi_radio\asi
cargo build --release                         # vi_radio.dll -> plugins\vi_radio.asi
cargo test                                    # radio crate tests
```

The release's phone crate passed 12 library tests (2 ignored); the radio crate passed 76 tests (10 ignored). In v0.6.0, `spotify_phone.asi` is the rebuilt English-setup-page main-source binary and `vi_radio.asi` is the merged radio binary. Hashes for the published assets are in the release's `SHA256SUMS.txt`.

## Legal and privacy

- **No game file or game code is distributed.** Single-player only; do not use mods online. The mods run in memory and restore their hooks on unload.
- **Names and logos:** the Spotify name and logo (app icon and station icon) belong to Spotify AB and are used only to identify the service; they are not covered by the MIT license and imply no endorsement.
- **Spotify Developer Terms:** Spotify's terms forbid apps that help capture streamed content, and its Developer Policy forbids synchronizing sound recordings with visual media. The mod plays your live Spotify stream inside a game's radio and saves nothing, but doing so **goes against those terms**. Spotify may act on your account or developer app. Use at your own risk, for personal non-commercial use only.
- **Network:** the phone app contacts `https://accounts.spotify.com` for OAuth/PKCE sign-in and token renewal and `https://api.spotify.com/v1` for playback/library/search/volume; it opens the local-only page `http://127.0.0.1:8888` in your browser only while linking. It uses your own Client ID. The radio updater contacts GitHub only if explicitly enabled; it is off by default in v0.6.0. No telemetry is present.
- **Credentials:** your Client ID and refresh token are stored locally in `%APPDATA%\gta6-spotify-phone\` (`client_id.txt`, `refresh_token.txt`) in plain files; the access token stays in memory and is sent only to Spotify's API. Do not share those files. No password is requested or stored.
- **Audio:** vi_radio captures only the Spotify app's audio through Windows per-process loopback for playback through the game and beat detection. Other apps and the microphone are not recorded. Nothing is saved to disk. The local browser page is bound only to `127.0.0.1`; the OAuth callback validates its random state and uses PKCE.
- **Files written:** `%APPDATA%\gta6-spotify-phone\`; `scripts\spotify_phone\` (font copy and up to 100 covers); `plugins\vi_radio.log`, `vi_radio_state.json` and small state files next to the DLL. No game archives or saves are changed.

## Credits

- **[LimPack](https://github.com/LimPack1/Spotify-app-mod-GTVI)** — Spotify APP MOD v1.3.0: the in-phone Spotify app, VISE integration, scripts, phone-aware radio engine and upstream audio changes. The merged source is built directly on LimPack's work; credit LimPack for the phone app and newer radio base.
- **[c4k3ss](https://github.com/c4k3ss/GTA-VI-Spotify-Radio)** — the original VI Radio: station clone, text hooks, audio capture, icon system, update system and foundational game research.
- **Ho-Lee-Shit / Crime City Game 6 Spotify Radio fork contributors** — donor-row station label and icon fix that leaves The Vault untouched, title/artist setup ordering, English localhost setup page, merged source and 0.6.0 packaging.
- [kunaiss/GTA-6-Custom-Radio-Station](https://github.com/kunaiss/GTA-6-Custom-Radio-Station) — reference for the custom station-label approach.
- [VI-Patch](https://github.com/ZiZc3/VI-Patch) — research reference.
- [larp](https://github.com/larpcity/larp) — PC runtime and mod loading.
- [VISE](https://github.com/letilav0/VISE) by letilav0 and [ViceASI](https://github.com/PEVsufferer/ViceASI) — script loader and ASI loading used by the community.
- Third-party libraries and their licenses are listed in `THIRD-PARTY-NOTICES.md` and `vi_radio/NOTICE.md`.

## License

MIT. Original radio work is copyright (c) 2026 c4k3ss; Spotify APP MOD is copyright (c) 2026 LimPack; Crime City Game 6 Spotify Radio fork changes are copyright (c) 2026 the fork contributors. See [LICENSE](LICENSE), `vi_radio/LICENSE` and the third-party notices. The project is not affiliated with Rockstar Games, Take-Two Interactive or Spotify.
