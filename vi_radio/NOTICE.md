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

---

## Ho-Lee-Shit fork integration (2026-12-23, English)

This source tree merges LimPack's [Spotify APP MOD](https://github.com/LimPack1/Spotify-app-mod-GTVI)
(MIT) with the Ho-Lee-Shit Crime City Game 6 Spotify Radio fork and the original
[c4k3ss radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) (MIT). LimPack's phone app, VISE
integration, phone-aware radio engine and audio changes remain in place and credited to LimPack.
The original radio remains credited to c4k3ss.

Ported from the Ho-Lee-Shit fork (v0.4.0/v0.4.1, MIT):

- the Spotify wheel row uses the hidden donor row's existing text label and icon key;
- the donor label's real text object is retargeted to "Spotify" (and caught on later lookups), so
  The Vault's own text object is only a vtable model and is never renamed;
- the icon is installed into the donor's slot and refreshes the radio UI, so The Vault's icon and
  music are left alone;
- song title/artist objects are set up before `patch_ui`, and the localhost sign-in page is in English.

**Not ported:** the fork's `car_audio.rs`, car gain/bass/treble EQ, `-100 dB` volume change, and
streamed-song loudness boost/local-file auto-level changes. LimPack's audio path is unchanged.
The fork also makes its updater default to `off` and targets releases of
Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio; no update is requested unless `auto_update` is enabled.

The fork's MIT terms and the original c4k3ss notice remain; see `LICENSE` in this folder and at
the repository root.

## Intégration du fork Ho-Lee-Shit (23 décembre 2026)

Cet arbre réunit le [Spotify APP MOD](https://github.com/LimPack1/Spotify-app-mod-GTVI) de LimPack
(MIT), le fork Ho-Lee-Shit Crime City Game 6 Spotify Radio et la
[radio d'origine c4k3ss](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) (MIT). L'appli, l'intégration
VISE, le moteur radio et les changements audio de LimPack sont conservés et crédités à LimPack.
La radio d'origine reste créditée à c4k3ss.

Repris du fork Ho-Lee-Shit (v0.4.0/v0.4.1, MIT) : la ligne Spotify utilise le libellé et l'icône
réels de la ligne donneuse cachée ; l'objet texte du libellé donneur est redirigé vers « Spotify »
(y compris lors d'une résolution ultérieure), l'objet texte de The Vault n'étant qu'un modèle de
vtable et n'étant jamais renommé ; l'icône est installée dans l'emplacement de la donneuse avec
rafraîchissement de l'interface, sans toucher l'icône ni la musique de The Vault ; les objets de
titre/artiste sont préparés avant `patch_ui` ; la page de connexion locale est en anglais.

**Non repris :** `car_audio.rs`, l'égalisation gain/basses/aigus, le volume à -100 dB, le boost de
loudness des morceaux en streaming et la normalisation automatique des fichiers locaux. Le chemin
audio de LimPack est inchangé. Le fork met aussi son updater à `off` par défaut et le pointe vers
les versions de Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio ; aucune mise à jour n'est demandée
sans activation explicite de `auto_update`.
