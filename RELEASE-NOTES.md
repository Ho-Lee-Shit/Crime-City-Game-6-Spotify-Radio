# v0.5.1

Separate bass boost for car and headphones, a fixed radio wheel icon, and Spotify volume is now restored when the game exits.

## Added
- Separate bass boost settings for **Car audio** and **Headphones / earbuds** under Phone Settings > Station volume. Each is saved independently: Off, +2, +4, +6, +8, +10 or +12 dB.
- Stereo low-shelf DSP in `vi_radio`, with exact bypass at Off and soft limiting when active.
- Native exports `vi_inject_bass_car` and `vi_inject_bass_earbuds`.

## Fixed
- Car speakers and in-game headphones/earbuds no longer share a bass curve. The car setting applies in vehicles, and the headphones setting applies everywhere else.
- Bass settings persist in VISE storage (`bass_car`, `bass_earbuds`) and are resent when the phone opens or reconnects.
- Radio wheel now shows the Spotify icon instead of the Mud Club donor placeholder, including after delayed UI invalidation.
- Spotify's Windows mixer volume is restored on game exit, even when LMB's Job Object refuses process breakaway.
- The exit guard no longer opens a temporary PowerShell console. WMI now starts `rundll32` directly.

## Changed
- Bass boost is opt-in. The old v0.4.x static car EQ and fixed gain remain excluded.
- The Vault is unchanged. The donor is still the hidden Thrillbilly Mud Club row.
- Release bundles and checksums updated for v0.5.1.

## Testing
- Native injector suite: 76 passed.
- Phone crate and Luau runtime suites: passed.
- Runtime: bass values reach the injector, donor label is retargeted, Vault untouched.
- Runtime: out-of-job `rundll32` guard survived game exit, restored Spotify to 1.00 and deleted the recovery file.

---

## v0.5.0: first merged phone + radio release

Version 0.5.0 is the first merged release combining the Ho-Lee-Shit Crime City Game 6 Spotify Radio fork and [LimPack's Spotify APP MOD v1.3.0](https://github.com/LimPack1/Spotify-app-mod-GTVI). The package combines the in-phone Spotify app with the radio's station-label and icon fix, and leaves LimPack's audio path in place.

## Highlights

- **Spotify inside the game's phone:** cover, title, artist, progress, play/pause, previous/next, shuffle, repeat, queue and volume.
- **Your Spotify library and search:** liked songs, playlists, track lists and search after a one-time PKCE link with your own developer Client ID. Likes can be changed from the heart button.
- **Game-only playback:** music comes out of the in-game Spotify radio station in a car or through the character's earbuds on foot. Tuning out pauses it.
- **The Vault is left alone:** the custom Spotify station now uses the hidden Thrillbilly Mud Club donor row's own label and icon. Only that donor label is retargeted to "Spotify". The Vault keeps its own name, icon, text object and music.
- **Radio UI fixes from Ho-Lee-Shit v0.4.x are ported:** donor label and donor icon slot, label retargeting on direct scan and dictionary lookup, UI refresh after the icon swap, and title/artist setup ordering.
- **English local setup page:** the `http://127.0.0.1:8888` linking page and related messages are English in v0.5.0. The in-game app still offers its own English/French language setting.

## What is kept from LimPack

LimPack's complete v1.3.0 phone app, VISE integration, scripts, phone-aware radio engine and audio behavior are retained, including the quieter-station fixes for surround devices and the app-controlled station volume. The phone app, its upstream audio changes and the merged base remain credited to **LimPack**; the original radio remains credited to **c4k3ss**.

## What was not carried over

The earlier standalone v0.4.x build included a separate car EQ/bass/treble correction, gain changes, `-100 dB` output change and streamed-song loudness boost are intentionally excluded. `car_audio.rs` is not in the merged source. `car_compensation`, `car_gain_db`, `car_bass_db`, `car_treble_db` and `verbose_log` are not settings of v0.5.0. LimPack's audio code is unchanged.

## Downloads

- `CrimeCityGame6SpotifyRadio-v0.5.0-with-VISE-0.9.8.zip` — complete ready-to-use bundle: the merged phone/radio mod plus the official VISE 0.9.8 files as shipped by LimPack. Use the bundle for a fresh setup. If you already have a modified `vise.ini`, do not overwrite it; use the mod-only package instead.
- `CrimeCityGame6SpotifyRadio-v0.5.0-mod-only.zip` — only the merged mod files for an existing VISE installation. No VISE core or `vise.ini`.
- `vi_radio.asi`, `vi_radio.dll` (same bytes under the alternate loader filename), and `vi_radio.pdb` — the rebuilt merged radio v0.5.0, for the standalone radio update.
- `vi_radio.zip` — a single-file archive containing `vi_radio.asi`.
- `RELEASE-NOTES.md` and `SHA256SUMS.txt`.

## Install or upgrade

- **Phone app + radio on an existing VISE:** take the mod-only zip; copy `mod-files/plugins/*` and `mod-files/scripts/*` into your VISE plugin/script folders, merging with what is there. For LARPMoreBetter the VISE root is `larpMoreBetter\bin`. Keep VISE's own `vise.ini`.
- **Fresh complete install:** use the with-VISE bundle and follow its README. It includes VISE's loader/runtime, profiles, libraries and license files; VODKA users copy `mod-files` beside the `vodka.exe` the launcher actually runs. LARPMoreBetter users copy `mod-files/plugins` to `bin\plugins` and `mod-files/scripts` to `bin\scripts`; only install the bundled core if VISE is absent.
- **Standalone radio only:** close the game, replace the old `vi_radio.asi` with the v0.5.0 `vi_radio.asi`, and remove any old `vi_radio.dll` so only one radio binary is present. Keep `vi_radio.toml`; v0.5.0 ships and defaults to `auto_update = off`.
- Open the Spotify desktop app first. A Spotify Premium account is needed for playback; library/search/volume need the one-time link to your own developer Client ID. The instructions in the English localhost page give the exact redirect URI `http://127.0.0.1:8888/callback`.

## Verification

- Radio: Rust 1.100.1, `cargo build --release` and `cargo test`; **74 passed, 0 failed, 10 ignored**.
- Phone plugin: rebuilt from the merged main-source tree with the English setup page; **11 library tests passed, 0 failed, 2 ignored**; release DLL contains the phone handset renderer and English page strings.
- Launched in the Windows test environment on Xbox build 1.0.2.1 with LARPMoreBetter and VISE 0.9.5. VISE loaded 11 plugins with 0 failures.
- The radio log showed the custom row using donor label `0xfd094486` and the donor icon key, the `Spotify` label written through the donor text object, one donor-slot texture swap, one UI refresh, and zero logged radio errors. The Vault icon key was not used.
- The release package was checked against the SHA-256 list after creation.

## Notes

- Supported target of the upstream phone app: GTA VI Xbox Series build 1.0.2.1 on Windows 11. Upstream targets VODKA; the merged v0.5.0 build was smoke-tested on LARPMoreBetter/VISE. Windows 10 and Linux are untested.
- The release binaries are not code-signed. Compare downloads with `SHA256SUMS.txt`, or build from the tagged source.
- The updater is off by default and, when explicitly enabled, checks releases of `Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio`. Keep `vi_radio.toml` with `auto_update = off`.
- No game files are shipped or modified. Read the README's Legal and privacy section: live playback through a game is against Spotify's developer terms; use at your own risk, for personal non-commercial use only.

## Credits and license

- **LimPack** — Spotify APP MOD v1.3.0: in-phone app, VISE integration, scripts, phone-aware radio engine and audio fixes. https://github.com/LimPack1/Spotify-app-mod-GTVI
- **c4k3ss** — original VI Radio: station cloning, text hooks, audio capture, icon system, updater and research. https://github.com/c4k3ss/GTA-VI-Spotify-Radio
- **Ho-Lee-Shit / Crime City Game 6 Spotify Radio fork contributors** — The Vault-preserving station label/icon fixes, English local setup page, merged source, documentation and packaging.

MIT license; see `LICENSE`, `vi_radio/LICENSE`, `THIRD-PARTY-NOTICES.md` and `vi_radio/NOTICE.md`. Not affiliated with or endorsed by Rockstar Games, Take-Two Interactive or Spotify.
