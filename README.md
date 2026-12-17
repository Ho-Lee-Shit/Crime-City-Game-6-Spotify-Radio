<p align="center"><img src="docs/images/logo.png" width="140" alt="Spotify APP MOD logo"></p>

<h1 align="center">Spotify APP MOD</h1>
<p align="center"><b>A phone app for Spotify in GTA VI</b> — a free, open-source single-player mod<br>
<a href="README.fr.md">🇫🇷 Version française</a></p>

![Spotify APP MOD screens](docs/images/showcase.png)
<sub>Screens rendered from the app's real script with made-up covers (previews, not in-game captures).</sub>

> **Unofficial fan mod.** Not affiliated with or endorsed by Rockstar Games, Take-Two Interactive or Spotify.
> "GTA" and "Spotify" are trademarks of their owners, used only to say what this mod works with.
> **No game file is included.** Please read [Legal](#legal) before using it: it goes against Spotify's developer
> terms.

## What it does

- **A phone app** (tile *Spotify*, or **F8** anywhere): cover, title, progress, play/pause, previous/next,
  shuffle, volume — working with the Spotify app open on your PC.
- **Your library** (liked songs, playlists) and **search** (10 best songs; a song plays and the music continues with
  its album), once your account is linked.
- **Keyboard or gamepad**: the PC keyboard types straight into the search, a gamepad uses an on-screen keyboard.
  While you type, the game does not receive those keys.
- **Sound in the game only**: the music plays on a **Spotify** radio station — car radio, or the character's
  earbuds on foot. It starts when you tune in and pauses when you tune out, and never comes out of your PC
  speakers on its own.

The in-game app is in French (buttons and messages).

| Player | Library | Search | Results | Playlist |
|---|---|---|---|---|
| ![](docs/images/1-player.png) | ![](docs/images/2-library.png) | ![](docs/images/3-search.png) | ![](docs/images/4-results.png) | ![](docs/images/5-playlist.png) |

## Requirements

- **GTA VI, Xbox build 1.0.2.1**, already running on Windows with [VODKA](https://github.com/skuza-oss/vodka) 0.6.3
  (the folder that contains `vodka.exe`). The VISE files in the package are made for **this build only**.
  This mod does not explain or provide how to get the game running.
- **Windows 10 or 11**, 64-bit, internet.
- **The Spotify desktop app** and a **Spotify Premium** account (Spotify only lets apps control playback for Premium).
- For the library, search and volume: a free **Spotify developer app** that you create yourself (2 minutes, below).
- Only **one** music-station mod at a time: do not install **YouTube APP MOD** (the YouTube Music version of this mod)
  together with this one. This package's `vi_radio.asi` replaces any other vi_radio.

## Install

1. **Close the game.** Recommended: work in a **copy** of your VODKA folder and keep your saves backed up.
2. Download **`SpotifyAppMod-v1.0.0-windows.zip`** from [Releases](../../releases/latest).
   *Optional check*: `Get-FileHash .\SpotifyAppMod-v1.0.0-windows.zip` in PowerShell must match `SHA256SUMS.txt`.
3. Right-click the zip → **Extract All**.
4. Open the **`mod-files`** folder, select everything (**Ctrl+A**) and drag it **into the folder that contains
   `vodka.exe`** (same level). If Windows asks to replace files in `plugins`, `scripts` or `profiles`: **Replace**.
   If you already had a different `xinput1_4.dll` (another mod): copy it somewhere first.

   ```
   vodka.exe              (already there)
   xinput1_4.dll  vise_core.dll  vise.ini  profiles\     <- VISE, the mod loader
   plugins\  spotify_phone.asi  vi_radio.asi  vi_radio.toml  vise-luau.asi
   scripts\  spotify_phone.luau  spotify_phone\  lib\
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
| Open / close the app | **F8**, or the phone tile | phone tile |
| Player: choose a button | ← → | D-pad ← → |
| Player: volume | ↑ ↓ | D-pad ↑ ↓ |
| Select / back | Enter / Backspace or Esc | A / B |
| Search: type | letters, digits, Space · Backspace erases · Enter searches · Esc leaves | on-screen keyboard: A types, X erases, Y searches, B leaves |

Player buttons, left to right: shuffle, previous, play/pause, next, **Library**. Library: **Search** (first row),
your **liked songs**, then **your playlists**.

## Troubleshooting

| What you see | What to do |
|---|---|
| No app in the phone | The files are not next to `vodka.exe` (step 4). Read `vise.log` next to `vodka.exe`. |
| "Lance Spotify sur ton PC" | Open the Spotify app on the PC. |
| "Mets tes écouteurs…" forever | You are not on the Spotify station, or another station mod (YouTube APP MOD) is installed. |
| The local page refuses the link | The Redirect URI must be exactly `http://127.0.0.1:8888/callback`, with *Web API* ticked. |
| Music changes but no sound in game | Check `plugins\vi_radio.log`; `vi_radio.toml` must still be there. |

Known limits: 50 playlists / 50 songs / 10 search results; playlists you follow but do not own no longer open
(Spotify rule since February 2026); the search types a-z, 0-9 and space (*beyonce* finds Beyoncé).

## Uninstall

Game closed, delete next to `vodka.exe`: `plugins\spotify_phone.asi`, `plugins\vi_radio.*`,
`scripts\spotify_phone.luau` and `scripts\spotify_phone\`. If no other VISE mod is left, also delete
`xinput1_4.dll`, `vise_core.dll`, `vise.ini`, `vise.log`, `profiles\`, `plugins\vise-luau.asi`, `scripts\lib\`.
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
    volume, play a song);
  - `http://127.0.0.1:8888` — a local page on your PC, only while you link (10 minutes at most), opened in your
    default browser;
  - vi_radio's updater (GitHub releases of c4k3ss) only if you delete `vi_radio.toml`.
- **No telemetry.**
- **Files it writes**: `%APPDATA%\gta6-spotify-phone\` (`client_id.txt`, `refresh_token.txt`); `scripts\spotify_phone\`
  (a copy of Windows' Segoe UI font, up to 100 covers); `plugins\vi_radio.log` and small state files next to it.
- **Inside the game process**: VISE loads the mod and draws on the phone's screen (in memory, game files are never
  changed). vi_radio captures **only the Spotify app's audio** (Windows process loopback), plays it through the
  game's radio, and turns Spotify's own volume almost to zero while the station plays. Nothing is recorded to disk.

## Legal

- **No game file, no game code** is distributed. Single-player only; do not use mods online.
- **Names and logos**: the Spotify name and logo (app icon, radio station icon) belong to Spotify AB. They are used only to identify the service the mod works with; they are not covered by the MIT license and imply no endorsement.
- **Spotify's Developer Terms** forbid apps that help *capture* streamed content, and Spotify's Developer Policy
  forbids *synchronizing* sound recordings with visual media. This mod plays your Spotify stream live inside a video
  game's radio (nothing is saved): **it goes against those terms**. Spotify could disable your developer app or act
  on your account. **Use it at your own risk**, for personal, non-commercial use only.
- This mod is **MIT-licensed** (© 2026 LimPack): you may reuse and modify the code, **keeping the copyright notice**
  (credit LimPack). Third-party parts keep their licenses: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Build from source

Rust (rustup) and Visual Studio 2022 Build Tools (C++).

```powershell
cargo build --release                 # target\release\spotify_phone.dll -> plugins\spotify_phone.asi
cd vi_radio\asi; cargo build --release  # rustc 1.100.1 (pinned) -> vi_radio.dll -> plugins\vi_radio.asi
cargo test                            # unit tests + the Luau script compiles
```

VISE: see [vise/README.md](vise/README.md).

## Credits

- **LimPack** — this mod.
- [VISE](https://github.com/letilav0/VISE) by letilav0 (MIT) — the mod loader and Luau scripting.
- [GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) by c4k3ss (MIT) — the Spotify radio
  station (vi_radio), lightly modified here (see `vi_radio/NOTICE.md`).
