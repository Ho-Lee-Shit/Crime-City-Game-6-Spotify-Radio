# Crime City Game 6 Spotify Radio

A Spotify station on the radio wheel of Crime City Game 6, played through the game's own audio. This is a fork of [c4k3ss's original project](https://github.com/c4k3ss/GTA-VI-Spotify-Radio).

<img src="logo.png" alt="Spotify radio" width="160">

The original mod is by [c4k3ss](https://github.com/c4k3ss). Most of the game research, the station clone, the text hooks, the audio capture and the update system come from that project. This fork adds fixes for the audio mix, the station label, the icon and The Vault, and keeps the original license and credits.

## What this fork changes

- The station no longer renames or re-icons The Vault. The hidden Thrillbilly Mud Club row is still the donor row, and its real station label is retargeted to "Spotify".
- The station row now displays its name. The title and artist lines use the same text hooks as before.
- The audio was reworked after measuring the game's radio path. The car correction now splits the signal at 200 Hz, uses a smaller bass shelf (6 dB) and a 2 dB treble shelf, adds 4 dB of overall gain, and limits only the bass band. A broadband limiter remains as a safety net.
- Streamed tracks that arrive below the game's loudness target are raised to it. Local files are measured and turned down when needed.
- Auto-update is off by default in this fork. See [Known issues](#known-issues).

## Is this too large for a pull request?

The diff against upstream v0.3.2 is about nine Rust source files and roughly 700 added lines of code. That is not too large for GitHub. A pull request is technically possible.

It is a broad change, though. It touches the audio path, the text and icon code, the station label, the update defaults and the build files. Upstream also has several open pull requests in some of the same files. A fork made it easier to test the audio and label changes together. If upstream wants parts of it, the label and icon fixes and the car-audio work can be split into separate pull requests.

## Requirements

- Windows 11. Windows 10 is untested.
- Crime City Game 6, the Xbox Series build 1.0.2.1, running on PC under [larp](https://github.com/larpcity/larp) or VODKA with an .asi loader. This build was tested on Windows 11 with the maintainer's own fork of larp and VISE. The original project also supported larp; this fork was not retested on larp.
- The Spotify desktop app. The web player is not supported.
- Keep Spotify's Normalize volume setting on, and keep its own volume slider at 100%. The mod adjusts Spotify's volume in the mixer while it is in use, but the app's own slider still sets the source level.

## Install

1. Download `vi_radio.zip` from the release page. Check its SHA-256 against `SHA256SUMS.txt`.
2. Close the game.
3. Copy `vi_radio.asi` into the folder your loader reads:
   - larp: its `mods` folder, next to `Larp\bin`.
   - VODKA: its `mods` folder.
   - VISE or another .asi loader: that loader's plugin folder.
4. Start the game, get in a car, open the radio wheel and pick **Spotify**. Spotify can be opened before or after.
5. If you already had an older `vi_radio.dll` installed, remove it and keep one copy only.

Settings are optional. Put a `vi_radio.toml` next to `vi_radio.asi`. A commented example is in [vi_radio.toml.example](vi_radio.toml.example). The file uses one `key = value` per line. Blank lines and text after `#` are ignored. The last line with a key wins.

Your existing `vi_radio.toml` and optional `icon_rgba.bin` can stay as they are.

## Configuration

| Key | Default | What it does |
| --- | --- | --- |
| `album_art` | `false` | Show the song's album cover as the station icon. The cover comes from Windows media controls. |
| `normalize_local_files` | `true` | Measure Spotify local files and lower ones that are too loud for the station. |
| `local_files_lufs` | `-14` | Loudness target for local files. The accepted range is `-30` to `-5`. Streamed tracks still use the game's -14 LUFS target. |
| `car_compensation` | `true` | Apply the car-audio tone and band split. Set to `false` to bypass it. |
| `car_gain_db` | `4.0` | Overall gain before the game path. The accepted range is `-12` to `12`. |
| `car_bass_db` | `6.0` | Bass shelf at 100 Hz. The accepted range is `0` to `12`. |
| `car_treble_db` | `2.0` | Treble shelf at 8 kHz. The accepted range is `-12` to `12`. |
| `controller_skip` | `true` | Hold d-pad left and press B for next or X for previous. Circle and Square on a DualSense. |
| `pause_on_start` | `true` | Pause Spotify if it was already playing when the game world loaded. |
| `world_radios` | `false` | Let radios in the world that are tuned to the station also play Spotify. |
| `auto_update` | `off` | Stable release updates. Values: `on`, `ask`, `off`. Also accepts `true` and `false`. This fork defaults to `off`. |
| `auto_update_rc` | `off` | Release candidate updates. Values: `off`, `on`, `ask`. It never overrides `auto_update = off`. |

The car correction is tuned on the recorded reference material. If it sounds wrong in another car or on another audio setup, set `car_compensation = false` or adjust `car_gain_db`, `car_bass_db` and `car_treble_db`. These values change the station's feed before the game's own car processing.

The built-in Spotify icon can be replaced with `icon_rgba.bin` next to the DLL. Use `python tools/make_icon.py picture.png icon_rgba.bin`. The file must be a square RGBA image at the size the tool expects. A missing or invalid file falls back to the built-in icon.

### Auto-update is off

The update code in this fork uses a placeholder owner and the Crime City Game 6 repo name. It is off by default. If it were left on without changing those values, it would not find a release.

If you publish this fork and want updates from your own releases, change the repository paths in `asi/src/update.rs` and set `auto_update = on` in `vi_radio.toml`. Until then, download new builds from this fork's release page by hand.

## Known issues

- Only Windows 11 has been tested. Windows 10 and Linux or Wine are unsupported or untested.
- The build was tested on the maintainer's own fork of larp with VISE, on Xbox Series build 1.0.2.1. larp and other loaders were supported upstream but have not been retested with this fork's changes.
- The custom station reuses the hidden Thrillbilly Mud Club row. Its station label is changed to "Spotify". The Vault's name, icon and music are untouched.
- Auto-update is off by default and the update paths use a placeholder owner. See the section above before enabling it.
- The car-audio correction is tuned for the measured game path. Different cars, audio settings or output devices may need different values. The `car_compensation` switch can bypass it.
- Spotify must be the desktop app. The web player and Spotify Connect playback from another device are not handled.
- The mod captures Spotify's app audio through Windows per-app capture. Some antivirus programs may ask for microphone permission for the game runtime. Allow it, or the station cannot play.
- Album art depends on the cover that Spotify exposes through Windows media controls. A track without one shows the built-in icon.
- Only Spotify is supported. Other player apps and the open upstream pull requests for other clients are not included.
- The game build must be 1.0.2.1. A different build may change the addresses the mod relies on. The mod logs the mismatch and changes nothing if it cannot find the expected code.
- `world_radios` is off by default. Turn it on only if you want other tuned radios to play the station; it can keep Spotify running when a radio is out of earshot.
- The station label uses a real hidden donor label. If a future game update changes that label or its text object layout, the label could stop resolving. The title and artist text would still be independent.

## How it works

- The station is a copy of one of the game's stations, inserted into the radio wheel.
- The station's UI row comes from a hidden donor. Its icon is replaced with the built-in Spotify icon or a cover. Its real text label object is retargeted to "Spotify".
- The game keeps playing one of its own songs as a carrier. The mod hooks the game's wave player and replaces the carrier audio each mixer tick with Spotify's audio, captured from the Spotify process. The game still handles car audio, distance, volume and effects.
- Each song has a loudness target from the game's audio headers. The mod compensates for the carrier's headroom. Streamed songs that arrive below -14 LUFS are raised in 4 second windows. Local files are measured before they play.
- The song title and artist are answered through the wheel's text lookups. The text keys change when the song changes, so the wheel refreshes.
- The car correction is applied before the game's own car path. The low and high bands are split, the bass band is limited, and the bands are summed back before the game's mixer.
- The dance reads a beat clock from the captured audio.

No game files are changed. Everything lives in the running game's memory until it closes.

## What the mod touches

- The running game's memory: a cloned station, its UI row and icon, the song text, the dance, and the audio of that one station.
- Spotify's audio: it records Spotify's own process using Windows per-app loopback capture. It does not record the microphone or other applications.
- Spotify's playback: it pauses, resumes and skips through Windows media controls. It reads the song title, artist and cover from those controls. It reads Spotify's local file index to measure local files.
- The controller: read-only input for d-pad left plus the skip buttons.
- Files next to the DLL: `vi_radio.log`, `vi_radio_state.json`, `vi_radio_spotify_volume.txt`, `vi_radio_loudness.txt`. After an update, `vi_radio.asi.old` and `vi_radio_update.txt` may remain for a short time.
- The internet: only the auto-update check, which is off by default in this fork.

## Building from source

You need Rust with the MSVC toolchain installed through rustup. `asi/rust-toolchain.toml` pins rustc 1.100.1, the compiler used for the builds.

```powershell
cd asi
cargo build --release --locked
cargo test --lib
```

The DLL is `asi/target/release/vi_radio.dll`. Rename it to `vi_radio.asi` for an .asi loader.

The release workflow in `.github/workflows/release.yml` builds the same DLL, tests it, packages `vi_radio.zip` and creates the release assets when a tag like `v0.4.0` is pushed. The tag must match the version in `asi/Cargo.toml`. The workflow also attaches `vi_radio.dll`, `vi_radio.pdb` and `SHA256SUMS.txt`.

## Credits

- [c4k3ss](https://github.com/c4k3ss): the original Crime City Game 6 Spotify Radio project. The station clone, wave player hook, text hooks, icon work, capture and update system are from that codebase. This fork would not exist without it.
- [kunaiss/GTA-6-Custom-Radio-Station](https://github.com/kunaiss/GTA-6-Custom-Radio-Station): reference for the station-label dictionary lookup and custom radio patterns.
- [VI-Patch](https://github.com/ZiZc3/VI-Patch): the wave player method, found again on this build.
- [larp](https://github.com/larpcity/larp): runs the game on PC and loads mods; its source showed how the game's textures reach the screen.
- [VISE](https://github.com/letilav0/VISE) and [ViceASI](https://github.com/PEVsufferer/ViceASI): .asi loaders used by the community.

## License

MIT. The original work is copyright (c) 2026 c4k3ss. Fork changes are under the same license. See [LICENSE](LICENSE).

This project is not affiliated with the game's publisher, Rockstar Games, Take-Two Interactive, or Spotify. It contains no game files or game code.
