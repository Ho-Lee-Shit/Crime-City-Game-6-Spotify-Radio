<p align="center"><img src="docs/images/logo.png" width="140" alt="Spotify APP MOD logo"></p>

<h1 align="center">Spotify APP MOD</h1>
<p align="center"><b>A phone app for Spotify in GTA VI</b> — a free, open-source single-player mod<br>
<a href="README.fr.md">🇫🇷 Version française</a></p>

![Spotify APP MOD screens](docs/images/showcase.png)
<sub>Screens rendered from the app's real script with made-up covers (previews, not in-game captures).</sub>

> **Ho-Lee-Shit merged fork source (2026-12-23).** This repository now unites LimPack's
> [Spotify APP MOD](https://github.com/LimPack1/Spotify-app-mod-GTVI) with the
> [Crime City Game 6 Spotify Radio fork](https://github.com/Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio).
> It includes the in-phone Spotify app, LimPack's radio engine and audio changes, and our radio UI fixes:
> The Vault keeps its own name and icon, while the hidden donor row supplies Spotify's label and icon.
> The local setup page is also translated to English in this fork. The old fork's car EQ, bass/treble boost
> and streamed-song loudness boost are intentionally not included. Credit for the phone app and the merged
> radio base belongs to **LimPack**; the original radio is by **c4k3ss**. See [Credits](#credits).

> **Unofficial fan mod.** Not affiliated with or endorsed by Rockstar Games, Take-Two Interactive or Spotify.
> "GTA" and "Spotify" are trademarks of their owners, used only to say what this mod works with.
> **No game file is included.** Please read [Legal](#legal) before using it: it goes against Spotify's developer
> terms.

## What it does

- **A phone app** (tile *Spotify* on the phone): cover, title, progress, play/pause, previous/next,
  shuffle, volume — working with the Spotify app open on your PC.
- **Your library** (liked songs, playlists) and **search** (10 best songs; a song plays and the music continues with
  its album), once your account is linked.
- **Keyboard or gamepad**: the PC keyboard types straight into the search, a gamepad uses an on-screen keyboard.
  While you type, the game does not receive those keys.
- **Sound in the game only**: the music plays on a **Spotify** radio station — car radio, or the character's
  earbuds on foot. It starts when you tune in and pauses when you tune out, and never comes out of your PC
  speakers on its own.

The in-game app is in **English or French**: pick it with the gear (top right of the player) → **Settings** → **Language**.
**Settings** also has **Keep keys from the game** (on by default, see Troubleshooting). The choices are kept between games.

| Player | Library | Search | Results | Playlist |
|---|---|---|---|---|
| ![](docs/images/1-player.png) | ![](docs/images/2-library.png) | ![](docs/images/3-search.png) | ![](docs/images/4-results.png) | ![](docs/images/5-playlist.png) |

## Requirements

- **GTA VI, Xbox build 1.0.2.1**, already running on Windows with VODKA (by skuza)
  (the folder that contains `vodka.exe`). This mod does not explain or provide how to get the game running.
- **[VISE](https://github.com/letilav0/VISE/releases/latest) 0.8.0 or newer**, the official mod loader (free, MIT). It is **not in the main package**: you install
  and update it yourself (step 2), and updating it does not touch this mod. The `with-VISE-0.9.8` package already contains it. v1.3.0 was tested with VISE 0.8.0 to 0.9.8;
  the latest VISE is recommended, especially with a PlayStation pad.
- **Windows 10 or 11**, 64-bit, internet.
- **The Spotify desktop app** and a **Spotify Premium** account (Spotify only lets apps control playback for Premium).
- For the library, search and volume: a free **Spotify developer app** that you create yourself (2 minutes, below).
- Only **one** music-station mod at a time: do not install **YouTube APP MOD** (the YouTube Music version of this mod)
  together with this one. This package's `vi_radio.asi` replaces any other vi_radio.

## Install

1. **Close the game.** Recommended: work in a **copy** of your VODKA folder and keep your saves backed up.
2. **Install VISE**: download `VISE-Runner-Bundle-…-windows-x64.zip` from its [Releases](https://github.com/letilav0/VISE/releases/latest), extract the **whole** zip,
   double-click **`Install-VISE.cmd`** and pick the folder that contains `vodka.exe`. Already have VISE 0.8.0 or newer: skip.
   **Simpler for a first install**: skip this step and take **`SpotifyAppMod-v1.3.0-with-VISE-0.9.8.zip`** at
   step 3: it contains the official VISE 0.9.8 (its loader, script engine and ViceHook bridge, no Kerosene or menu).
   Already have VISE with a `vise.ini` you changed? Don't replace that file at step 5.
   **Antivirus alert?** Windows Defender flags some older VISE versions, 0.9.5 included (`vise-luau.asi`), and then no script mod loads. VISE's author calls it a false positive ([VISE issues](https://github.com/letilav0/VISE/issues)). Only take VISE from its official page.
   **You had v1.0.0 of this mod?** Do this step too: v1.0.0 came with its own modified VISE, which this version no
   longer uses.
3. Download **`SpotifyAppMod-v1.3.0-windows.zip`** (or the `with-VISE-0.9.8` one, see step 2) from [Releases](../../releases/latest).
   *Optional check*: `Get-FileHash .\SpotifyAppMod-v1.3.0-windows.zip` in PowerShell must match `SHA256SUMS.txt`.
4. Right-click the zip → **Extract All**.
5. Open the **`mod-files`** folder, select everything (**Ctrl+A**) and drag it **into the folder that contains
   `vodka.exe`** (same level, not a sub-folder). If Windows asks to replace files: **Replace**.
   **Which `vodka.exe`?** The one your launcher really starts (the Americas Launcher keeps its own copies of VODKA).
   To find it: start the game, open **Task Manager → Details**, right-click **`vodka.exe`** → **Open file location**.
   Then close the game and put VISE and the mod **there**, not in the launcher's `mods` folder: VISE only reads the
   `plugins\` and `scripts\` folders next to `vodka.exe`. If the launcher updates or rebuilds VODKA, check again.

   ```
   vodka.exe              (already there)
   xinput1_4.dll  vise_core.dll  vise.ini …     <- VISE, from step 2
   plugins\  spotify_phone.asi  vi_radio.asi  vi_radio.toml
   scripts\  spotify_phone.luau  spotify_phone\
   licenses\
   ```
   Keep `plugins\vi_radio.toml` (`auto_update = off`): without it, vi_radio updates itself back to the original
   version and the phone's pause stops working.

## Play

1. **Open Spotify on the PC first**, then start the game as usual.
2. **Without linking anything**, the app already does play/pause, next, previous, shuffle, title, cover and progress
   (through Windows' media controls, local).
3. **Link your account once** (library, search, volume): in game, app → **Library** button → **A / Enter**
   (*Se connecter*) → **Alt+Tab**: your browser shows a local page (`http://127.0.0.1:8888`) that guides you:
   1. on [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard), **Create app**: any name (not
      starting with "Spot"), Redirect URI **`http://127.0.0.1:8888/callback`**, API **Web API**, save;
   2. copy its **Client ID** into the page;
   3. accept Spotify's authorization, go back to the game. Done for good (kept in `%APPDATA%\gta6-spotify-phone\`).
4. **To hear the music**: earbuds on foot, or the car radio, on the **Spotify** station (radio wheel).

### Controls

| | Keyboard | Gamepad |
|---|---|---|
| Open / close the app | the *Spotify* tile of the phone; Backspace on the player closes it | the tile; B closes it |
| Player: choose a button (it goes round) | ← → | D-pad ← → |
| Player: volume | ↑ ↓ | D-pad ↑ ↓ |
| Heart: like / unlike the song; repeat: playlist, song, off | Enter | A |
| Move in the song: select the progress bar, then | Enter, ← → (10 s each), Enter to leave | A, D-pad ← →, A or B to leave |
| Queue (view only) | ↑ ↓, Backspace to leave | D-pad ↑ ↓, B |
| Select / back | Enter / Backspace or Esc | A / B |
| Settings (gear) | ← from shuffle goes round to the gear, then Enter | D-pad ←, then A |
| Search: type | letters, digits, Space · Backspace erases · Enter searches · Esc leaves | on-screen keyboard: A types, X erases, Y searches, B leaves |

Player buttons, left to right: shuffle, previous, play/pause, next, repeat, **Library**, **queue**, heart, progress bar, then the **gear** (top right). Library: **Search** (first row),
your **liked songs**, then **your playlists**.

## Troubleshooting

| What you see | What to do |
|---|---|
| Every mod is gone, no app in the phone, after an antivirus alert | See **Antivirus alert?** in step 2: your antivirus removed VISE's `plugins\vise-luau.asi`. |
| No app in the phone | VISE is not installed, is older than 0.8.0, or the files are not next to `vodka.exe` (steps 2 and 5). Read `vise.log` next to `vodka.exe`. |
| The app shows as a flat picture over the game instead of on the 3D phone | The mod did not find the phone's screen in time. Close and open the phone again; look for `phone screen` in `vise.log`. |
| The heart says "Link your account again" | Accounts linked before v1.3.0 did not allow changing your liked songs. Gear → **Settings** → **Spotify account**: Enter / A, then accept in the browser. Once only. |
| "Open Spotify on your PC" | Open the Spotify app on the PC. |
| **Enter / A on play does nothing**, "Put your earbuds or the car radio on the Spotify station" | On purpose: the music only plays through the game. Earbuds on foot, or the car radio, on the **Spotify** station of the radio wheel; then press play again. If it still does not play: Spotify open with a song loaded, Premium account. |
| "To play: earbuds or car radio on Spotify" forever | You are not on the Spotify station, or another station mod (YouTube APP MOD) is installed. |
| Another mod that reads keys (a menu, a quit key…) misbehaves with this one | Gear → **Settings** → **Keep keys from the game**: **Off**. The mod then never touches how the launcher reads the keyboard and pads (your character may move while you type a search). |
| No app with the Americas Launcher | The files are not next to the `vodka.exe` it starts: see step 5 (**Which `vodka.exe`?**). |
| The local page refuses the link | The Redirect URI must be exactly `http://127.0.0.1:8888/callback`, with *Web API* ticked. |
| **The station is quiet** | In this order: 1. Spotify's own volume at 100% (↑ in the app, or Spotify's slider on the PC): even at 70% the station is clearly quieter. 2. The game at 100% in Windows' volume mixer, and the radio volume up in the game's audio settings. 3. In Spotify's settings, *Normalize volume* on. 4. Still quiet: gear → **Settings** → **Station volume**: +3, +6 or +9 dB. |
| Music changes but no sound in game | Check `plugins\vi_radio.log`; `vi_radio.toml` must still be there. |

Known limits: keys are kept from the game on launchers that read them the way VODKA does (with another one, your
character may move while you type); **PlayStation pads (DualSense, DualShock 4)**: VODKA reads them its own way, so the
game also sees their buttons: B closes the app instead of going back a page; the app sees the pad only when VISE can
read it (VISE 0.9.5 added that under VODKA). **PlayStation pad support is not confirmed yet: tell us in the comments if it works for you.**; 50 playlists / 50 songs / 10 search results; playlists you follow but do not own no longer open
(Spotify rule since February 2026); the search types a-z, 0-9 and space (*beyonce* finds Beyoncé).

## Uninstall

Game closed, delete next to `vodka.exe`: `plugins\spotify_phone.asi`, `plugins\vi_radio.*`,
`scripts\spotify_phone.luau` and `scripts\spotify_phone\`. VISE stays for your other mods; to remove
it too: `Install-VISE.cmd /uninstall "<folder of vodka.exe>"`.
The link: delete `%APPDATA%\gta6-spotify-phone\`, remove the app's access on
[spotify.com/account/apps](https://www.spotify.com/account/apps/), and delete your developer app.

## Security and privacy

- **Open source.** Everything that runs is in this repository (plus VISE, linked below). You can read it and build it
  yourself. The `.asi`/`.dll` files are **not code-signed**: SmartScreen or an antivirus may warn. Compare with
  `SHA256SUMS.txt`, or build from source.
- **No password, no shared key.** Linking uses Spotify's official sign-in in your browser (OAuth with PKCE) and
  **your own** Client ID: this repository contains none.
- **Network**, and nothing else:
  - `https://accounts.spotify.com` (sign-in, token renewal) and `https://api.spotify.com/v1` (library, search,
    volume, play a song, like, queue);
  - `http://127.0.0.1:8888` — a local page on your PC, only while you link (10 minutes at most), opened in your
    default browser;
  - vi_radio's updater (GitHub releases of Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio) is off by default.
    It runs only if `auto_update` is explicitly enabled in `vi_radio.toml`.
- **No telemetry.**
- **Files it writes**: `%APPDATA%\gta6-spotify-phone\` (`client_id.txt`, `refresh_token.txt`); `scripts\spotify_phone\`
  (a copy of Windows' Segoe UI font, up to 100 covers); `plugins\vi_radio.log` and small state files next to it.
- **Inside the game process** (in memory only, game files are never changed): VISE loads the mod. `spotify_phone.asi`
  watches the graphics calls (Direct3D 12) that create the phone's screen and shows the app's picture there instead;
  while the app is open, it hides from the game the keys the app uses. Keys are neither recorded nor sent. The picture
  and the filter stop when the app closes (code: `src/phone/`). vi_radio captures **only the Spotify app's audio** (Windows process loopback), plays it through the
  game's radio, and turns Spotify's own volume almost to zero while the station plays. Nothing is recorded to disk.

## Legal

- **No game file, no game code** is distributed. Single-player only; do not use mods online.
- **Names and logos**: the Spotify name and logo (app icon, radio station icon) belong to Spotify AB. They are used only to identify the service the mod works with; they are not covered by the MIT license and imply no endorsement.
- **Spotify's Developer Terms** forbid apps that help *capture* streamed content, and Spotify's Developer Policy
  forbids *synchronizing* sound recordings with visual media. This mod plays your Spotify stream live inside a video
  game's radio (nothing is saved): **it goes against those terms**. Spotify could disable your developer app or act
  on your account. **Use it at your own risk**, for personal, non-commercial use only.
- This mod is **MIT-licensed** (© 2026 LimPack, c4k3ss and the Crime City Game 6 Spotify Radio fork
  contributors; see [LICENSE](LICENSE)): you may reuse and modify the code, **keeping the copyright notices**
  (credit LimPack, c4k3ss and the fork contributors). Third-party parts keep their licenses:
  [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Build from source

Rust (rustup) and Visual Studio 2022 Build Tools (C++).

```powershell
cargo build --release                 # target\release\spotify_phone.dll -> plugins\spotify_phone.asi
cd vi_radio\asi; cargo build --release  # rustc 1.100.1 (pinned) -> vi_radio.dll -> plugins\vi_radio.asi
cargo test                            # unit tests + the Luau app run against a fake VISE
```

`cargo test --release --test real_vise -- --ignored` runs the mod inside the real VISE script engine (set `VISE_SDK` to
an extracted VISE Developer SDK).

## Credits

- **[LimPack](https://github.com/LimPack1/Spotify-app-mod-GTVI)** — Spotify APP MOD v1.3.0: the in-phone
  Spotify app, its VISE integration, scripts and phone-aware radio engine. This repository is the Ho-Lee-Shit
  merged fork of LimPack's work; the phone app and its upstream audio changes remain credited to LimPack.
- [VISE](https://github.com/letilav0/VISE) by letilav0 (MIT) — the mod loader and Luau scripting.
- [GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) by c4k3ss (MIT) — the Spotify radio
  station (vi_radio), modified by LimPack and the Ho-Lee-Shit fork (see `vi_radio/NOTICE.md`).
- **Ho-Lee-Shit fork contributors** — donor-row station label and icon fix so The Vault keeps its own
  name and icon, English translation of the local `127.0.0.1:8888` Spotify setup page, and this source merge.
