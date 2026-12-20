# Crime City Game 6 Spotify Radio

A Spotify station on the radio wheel of Crime City Game 6, played through the game's own audio. This is a fork of [c4k3ss's original project](https://github.com/c4k3ss/GTA-VI-Spotify-Radio).

<img src="logo.png" alt="Spotify radio" width="160">

The original mod is by [c4k3ss](https://github.com/c4k3ss). This fork adds fixes for the audio mix, the station label, the icon and The Vault, and keeps the original license and credits.

## What you get

- A Spotify station on the radio wheel, with the name and icon showing correctly.
- The Vault keeps its own name, icon and music.
- Spotify plays through the game's radio and its own volume and car audio.
- The song title and artists show on the wheel while the station plays.
- The station icon can show the album cover, with `album_art = true`.
- Streamed songs are levelled to the game's loudness target. Local files are measured and lowered when they are too loud.
- Tuning away or turning the radio off pauses Spotify. Tuning back resumes it.
- The character dances to the beat of the song.
- Song skipping works from the controller and from Spotify.
- No game files are changed.

## Why this is a fork

This build can still be buggy, so I did not want to open a pull request that might not be reliable. If the original author wants the fixed code, it is here in this repository.

## Requirements

- Windows 11. Windows 10, Linux and Wine are untested.
- Crime City Game 6, Xbox Series build 1.0.2.1, running on PC under [larp](https://github.com/larpcity/larp) or a larp fork with an .asi loader. This build was tested on Windows 11 with the maintainer's own fork of larp and VISE.
- The Spotify desktop app. The web player is not supported.
- Keep Spotify's Normalize volume setting on and its own volume slider at 100%. The mod lowers Spotify's mixer volume while the station plays, but the app's slider still controls the source level.

## Install

1. Download `vi_radio.zip` from the releases page. Check its SHA-256 against `SHA256SUMS.txt`.
2. Close the game.
3. Put `vi_radio.asi` in the folder your loader uses:
   - larp or a larp fork: its `mods` folder.
   - VISE or another .asi loader: its plugin folder.
4. Start the game, get in a car, open the radio wheel and pick **Spotify**. Spotify can be opened before or after.
5. If an older `vi_radio.dll` is installed, remove it and keep one copy only.

Settings are optional. Put a `vi_radio.toml` next to `vi_radio.asi`. A commented example is in [vi_radio.toml.example](vi_radio.toml.example). The file uses one `key = value` per line. Blank lines and text after `#` are ignored. The last line with a key wins.

Your existing `vi_radio.toml` and optional `icon_rgba.bin` can stay.

## Configuration

| Key | Default | What it does |
| --- | --- | --- |
| `album_art` | `false` | Show the song's album cover as the station icon. |
| `normalize_local_files` | `true` | Measure Spotify local files and lower ones that are too loud. |
| `local_files_lufs` | `-14` | Loudness target for local files. Range: `-30` to `-5`. Streamed songs use the game's target. |
| `car_compensation` | `true` | Enable the car-audio correction. Set to `false` to turn it off. |
| `car_gain_db` | `4.0` | Overall volume adjustment. Range: `-12` to `12`. |
| `car_bass_db` | `6.0` | Bass adjustment. Range: `0` to `12`. |
| `car_treble_db` | `2.0` | Treble adjustment. Range: `-12` to `12`. |
| `controller_skip` | `true` | Hold d-pad left and press B for next or X for previous. Circle and Square on a DualSense. |
| `pause_on_start` | `true` | Pause Spotify if it was already playing when the game world loaded. |
| `world_radios` | `false` | Let radios in the world tuned to the station play Spotify too. |
| `verbose_log` | `false` | Write routine startup details and periodic diagnostics to `vi_radio.log`. Errors are always logged. |

The car-audio values are tuned for the measured game audio. If the station sounds wrong in another car or on another audio setup, set `car_compensation = false` or adjust the three values.

The built-in Spotify icon can be replaced with `icon_rgba.bin` next to the DLL. Use `python tools/make_icon.py picture.png icon_rgba.bin`. A missing or invalid file falls back to the built-in icon.

Useful notes:

- `album_art` needs a cover that Spotify exposes through Windows media controls. A song without one shows the built-in icon.
- `world_radios = true` can keep Spotify running while a tuned radio is out of earshot.
- `pause_on_start = false` leaves a Spotify session that was already playing alone until the station takes it over.

## Logging

`vi_radio.log` sits next to `vi_radio.asi`. The default log is quiet: it keeps the start-up summary, errors, playback state changes and unload diagnostics. The full station-wheel dump, hook and texture details, raw memory dumps, update polls and periodic audio and beat statistics are only written when `verbose_log = true` is set in `vi_radio.toml`.

Turn verbose logging on when reporting a problem and attach the resulting `vi_radio.log`. The setting is read at start-up, so restart the game after changing it. The log is appended and is never overwritten automatically.

## Updates

This build does not check for or install updates. New versions are posted on the releases page.

## Known issues

- Only Windows 11 has been tested. Windows 10, Linux and Wine are untested.
- This build was tested on the maintainer's own fork of larp with VISE. Other larp builds and other .asi loaders were supported by the original project but have not been retested with this fork's changes.
- Only Xbox Series build 1.0.2.1 is supported.
- Spotify desktop is required. The web player and Spotify Connect playback from another device are not handled.
- Only Spotify is supported. Other player apps are not included.
- The car-audio correction is tuned for one measured game path. Different cars, audio settings or output devices may need different values. Set `car_compensation = false` to bypass it.
- The mod captures Spotify's app audio through Windows per-app capture. Some antivirus programs may ask for microphone permission for the game runtime. Allow it, or the station cannot play.
- Album art depends on the cover Spotify exposes through Windows media controls.

## Privacy

- Spotify's audio is captured from the Spotify process. The microphone and other apps are not recorded.
- Spotify's playback is controlled through Windows media controls. No Spotify account or API key is used.
- Local files are read to measure their loudness. They are not changed.
- The controller is read-only.
- No game files are changed. The mod works in memory until the game closes.
- This build makes no update requests.

## Credits

- [c4k3ss](https://github.com/c4k3ss): the original Crime City Game 6 Spotify Radio project. This fork would not exist without it.
- [kunaiss/GTA-6-Custom-Radio-Station](https://github.com/kunaiss/GTA-6-Custom-Radio-Station): reference for the custom station label approach.
- [VI-Patch](https://github.com/ZiZc3/VI-Patch): research reference.
- [larp](https://github.com/larpcity/larp): runs the game on PC and loads mods.
- [VISE](https://github.com/letilav0/VISE) and [ViceASI](https://github.com/PEVsufferer/ViceASI): .asi loaders used by the community.

## License

MIT. The original work is copyright (c) 2026 c4k3ss. Fork changes are under the same license. See [LICENSE](LICENSE).

This project is not affiliated with the game's publisher, Rockstar Games, Take-Two Interactive, or Spotify. It contains no game files or game code.
