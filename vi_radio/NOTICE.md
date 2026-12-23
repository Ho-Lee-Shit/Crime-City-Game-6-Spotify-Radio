# vi_radio — modified

*(Français plus bas.)*

This folder is a modified copy of [c4k3ss/GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio)
(commit `59c79203`, MIT, Copyright (c) 2026 c4k3ss — see `LICENSE`). It plays the Spotify app through a radio
station of the game (station name **Spotify**), built as `vi_radio.asi`.

Changes (LimPack, 2026, MIT), marked `spotify_phone patch` in `asi/src/link.rs`:

1. Spotify is only started when the player tunes in (car radio, earbuds). Before, it was restarted every 0.5 s,
   which undid a pause asked from the phone.
2. New export `vi_spotify_routed`: 1 when Spotify's sound goes through the game. The phone app uses it to never
   start music on the PC's speakers.
3. Quiet station (v1.3.0), adapted from upstream v0.3.3 and v0.3.4-rc.1 (c4k3ss, issues #11, #19, #32), in `beat.rs` and
   `inject.rs`: the capture is 7.1 and only its front pair is used (Windows turns a stereo capture of a 7.1 device down);
   it runs in its own audio session, whose volume is given back (the game's volume in Windows' mixer counted twice);
   the peak gate is at +18 dB. Added here: the phone app's station volume goes through `vi_inject_gain`, with a soft limit.

`vi_radio.toml` ships with `auto_update = off`. **Keep it**: without it, vi_radio's own updater downloads the
original version from c4k3ss's GitHub releases, which replaces this one (and the phone's pause stops working).

Build: `cd asi`, `cargo build --release` (rustc 1.100.1, pinned by `rust-toolchain.toml`) →
`asi\target\release\vi_radio.dll`, renamed `vi_radio.asi`.

---

# vi_radio — modifié

Copie modifiée de [c4k3ss/GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) (commit `59c79203`,
licence MIT, Copyright (c) 2026 c4k3ss, voir `LICENSE`).

Changements (LimPack, 2026, MIT) : Spotify n'est lancé qu'au branchement (radio, écouteurs) ; export
`vi_spotify_routed` ; station trop faible corrigée (v1.3.0, adapté des v0.3.3 et v0.3.4-rc.1 d'origine : capture en 7.1,
volume du jeu dans le mélangeur Windows compté une seule fois) ; volume de la station réglable depuis l'app.
`vi_radio.toml` est livré avec
`auto_update = off` : **ne le supprime pas**, sinon vi_radio se remet tout seul à la version d'origine.
