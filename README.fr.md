<p align="center"><img src="docs/images/logo.png" width="140" alt="Logo Spotify APP MOD"></p>

<h1 align="center">Spotify APP MOD</h1>
<p align="center"><b>Une appli de téléphone pour Spotify dans GTA VI</b> — un mod solo gratuit et open source<br>
<a href="README.md">🇬🇧 English version</a></p>

![Écrans de Spotify APP MOD](docs/images/showcase.png)
<sub>Écrans générés à partir du vrai script de l'app, avec des pochettes inventées (aperçus, pas des captures en jeu).</sub>

> **Mod de fan non officiel.** Sans lien avec Rockstar Games, Take-Two Interactive ou Spotify, et non approuvé par
> eux. « GTA » et « Spotify » sont des marques de leurs propriétaires, citées seulement pour dire avec quoi le mod
> fonctionne. **Aucun fichier du jeu n'est fourni.** Lis la partie [Légal](#légal) avant de l'utiliser : il va
> contre les conditions développeur de Spotify.

## Ce que fait le mod

- **Une appli dans le téléphone** (tuile *Spotify*, ou **F8** n'importe quand) : pochette, titre, progression,
  lecture/pause, précédent/suivant, aléatoire, volume — avec l'appli Spotify ouverte sur ton PC.
- **Ta bibliothèque** (titres likés, playlists) et **la recherche** (les 10 meilleurs titres ; un titre se lance et
  la musique continue avec son album), une fois ton compte relié.
- **Clavier ou manette** : le clavier du PC tape directement dans la recherche, la manette a un clavier à l'écran.
  Pendant que tu tapes, le jeu ne reçoit pas ces touches.
- **Son uniquement dans le jeu** : la musique passe sur une station de radio **Spotify** (autoradio, ou écouteurs du
  perso à pied). Elle démarre quand tu te branches, se met en pause quand tu débranches, et ne sort jamais toute
  seule des haut-parleurs du PC.

L'appli en jeu est en français.

| Lecteur | Bibliothèque | Recherche | Résultats | Playlist |
|---|---|---|---|---|
| ![](docs/images/1-player.png) | ![](docs/images/2-library.png) | ![](docs/images/3-search.png) | ![](docs/images/4-results.png) | ![](docs/images/5-playlist.png) |

## Prérequis

- **GTA VI, build Xbox 1.0.2.1**, qui tourne déjà sous Windows avec [VODKA](https://github.com/skuza-oss/vodka) 0.6.3
  (le dossier où se trouve `vodka.exe`). Les fichiers VISE du paquet sont faits pour **cette build uniquement**.
  Ce mod n'explique pas et ne fournit pas de quoi faire tourner le jeu.
- **Windows 10 ou 11**, 64 bits, internet.
- **L'appli Spotify pour PC** et un compte **Spotify Premium** (Spotify ne laisse piloter la lecture qu'aux comptes
  Premium).
- Pour la bibliothèque, la recherche et le volume : une **appli développeur Spotify** gratuite, créée par toi
  (2 minutes, plus bas).
- **Un seul** mod de station musicale à la fois : n'installe pas **YouTube APP MOD** (la version YouTube Music de ce mod)
  en même temps. Le `vi_radio.asi` de ce paquet remplace tout autre vi_radio.

## Installer

1. **Ferme le jeu.** Conseillé : travaille dans une **copie** de ton dossier VODKA et garde tes sauvegardes de côté.
2. Télécharge **`SpotifyAppMod-v1.0.0-windows.zip`** dans les [Releases](../../releases/latest).
   *Vérification facultative* : `Get-FileHash .\SpotifyAppMod-v1.0.0-windows.zip` dans PowerShell doit donner la valeur
   de `SHA256SUMS.txt`.
3. Clic droit sur le zip → **Extraire tout**.
4. Ouvre le dossier **`mod-files`**, sélectionne tout (**Ctrl+A**) et glisse-le **dans le dossier où se trouve
   `vodka.exe`** (au même niveau). Si Windows demande de remplacer des fichiers dans `plugins`, `scripts` ou
   `profiles` : **Remplacer**. Si tu avais déjà un autre `xinput1_4.dll` (autre mod) : copie-le ailleurs avant.

   ```
   vodka.exe              (déjà là)
   xinput1_4.dll  vise_core.dll  vise.ini  profiles\     <- VISE, le chargeur de mods
   plugins\  spotify_phone.asi  vi_radio.asi  vi_radio.toml  vise-luau.asi
   scripts\  spotify_phone.luau  spotify_phone\  lib\
   licenses\
   ```
   Garde `plugins\vi_radio.toml` (`auto_update = off`) : sans lui, vi_radio se remet tout seul à la version
   d'origine et la pause depuis le téléphone ne marche plus.

## Jouer

1. **Ouvre d'abord Spotify sur le PC**, puis lance le jeu comme d'habitude.
2. **Sans rien relier**, l'appli fait déjà lecture/pause, suivant, précédent, aléatoire, titre, pochette et
   progression (par le contrôle média de Windows, en local).
3. **Relier ton compte une seule fois** (bibliothèque, recherche, volume) : en jeu, appli → bouton **Bibliothèque** →
   **A / Entrée** (*Se connecter*) → **Alt+Tab** : ton navigateur affiche une page locale (`http://127.0.0.1:8888`)
   qui te guide :
   1. sur [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard), **Create app** : un nom au
      choix (qui ne commence pas par « Spot »), Redirect URI **`http://127.0.0.1:8888/callback`**, API **Web API**,
      enregistrer ;
   2. copie son **Client ID** dans la page ;
   3. accepte l'autorisation de Spotify, reviens en jeu. C'est fini pour toujours (gardé dans
      `%APPDATA%\gta6-spotify-phone\`).
4. **Pour entendre la musique** : écouteurs à pied, ou autoradio, sur la station **Spotify** (roue des radios).

### Commandes

| | Clavier | Manette |
|---|---|---|
| Ouvrir / fermer l'appli | **F8**, ou la tuile du téléphone | tuile du téléphone |
| Lecteur : choisir un bouton | ← → | croix ← → |
| Lecteur : volume | ↑ ↓ | croix ↑ ↓ |
| Valider / retour | Entrée / Retour arrière ou Échap | A / B |
| Recherche : taper | lettres, chiffres, Espace · Retour arrière efface · Entrée cherche · Échap sort | clavier à l'écran : A tape, X efface, Y cherche, B sort |

Boutons du lecteur, de gauche à droite : aléatoire, précédent, lecture/pause, suivant, **Bibliothèque**.
Bibliothèque : **Rechercher** (1re ligne), tes **titres likés**, puis **tes playlists**.

## Si ça ne marche pas

| Ce que tu vois | À faire |
|---|---|
| Pas d'appli dans le téléphone | Les fichiers ne sont pas à côté de `vodka.exe` (étape 4). Lis `vise.log` à côté de `vodka.exe`. |
| « Lance Spotify sur ton PC » | Ouvre l'appli Spotify sur le PC. |
| « Mets tes écouteurs… » sans fin | Tu n'es pas sur la station Spotify, ou un autre mod de station (YouTube APP MOD) est installé. |
| La page locale refuse la liaison | La Redirect URI doit être exactement `http://127.0.0.1:8888/callback`, avec *Web API* coché. |
| La musique change mais pas de son en jeu | Regarde `plugins\vi_radio.log` ; `vi_radio.toml` doit toujours être là. |

Limites connues : 50 playlists / 50 titres / 10 résultats de recherche ; les playlists que tu suis sans en être
propriétaire ne s'ouvrent plus (règle Spotify depuis février 2026) ; la recherche tape a-z, 0-9 et espace
(*beyonce* trouve Beyoncé).

## Désinstaller

Jeu fermé, supprime à côté de `vodka.exe` : `plugins\spotify_phone.asi`, `plugins\vi_radio.*`,
`scripts\spotify_phone.luau` et `scripts\spotify_phone\`. S'il ne reste aucun autre mod VISE, supprime aussi
`xinput1_4.dll`, `vise_core.dll`, `vise.ini`, `vise.log`, `profiles\`, `plugins\vise-luau.asi`, `scripts\lib\`.
La liaison : supprime `%APPDATA%\gta6-spotify-phone\`, retire l'accès de l'appli sur
[spotify.com/account/apps](https://www.spotify.com/account/apps/), et supprime ton appli développeur.

## Sécurité et vie privée

- **Open source.** Tout ce qui tourne est dans ce dépôt (plus VISE, lien plus bas). Tu peux le lire et le compiler
  toi-même. Les fichiers `.asi`/`.dll` **ne sont pas signés** : SmartScreen ou un antivirus peut avertir. Compare avec
  `SHA256SUMS.txt`, ou compile depuis les sources.
- **Aucun mot de passe, aucune clé partagée.** La liaison passe par la connexion officielle de Spotify dans ton
  navigateur (OAuth avec PKCE) et **ton propre** Client ID : ce dépôt n'en contient aucun.
- **Réseau**, et rien d'autre :
  - `https://accounts.spotify.com` (connexion, renouvellement du jeton) et `https://api.spotify.com/v1`
    (bibliothèque, recherche, volume, lancer un titre) ;
  - `http://127.0.0.1:8888` — une page locale sur ton PC, seulement pendant la liaison (10 minutes au plus),
    ouverte dans ton navigateur par défaut ;
  - la mise à jour de vi_radio (releases GitHub de c4k3ss) seulement si tu supprimes `vi_radio.toml`.
- **Aucune télémétrie.**
- **Fichiers écrits** : `%APPDATA%\gta6-spotify-phone\` (`client_id.txt`, `refresh_token.txt`) ;
  `scripts\spotify_phone\` (une copie de la police Segoe UI de Windows, jusqu'à 100 pochettes) ;
  `plugins\vi_radio.log` et quelques petits fichiers d'état à côté.
- **Dans le processus du jeu** : VISE charge le mod et dessine sur l'écran du téléphone (en mémoire, les fichiers du
  jeu ne sont jamais modifiés). vi_radio capte **seulement le son de l'appli Spotify** (boucle locale Windows par
  processus), le joue par la radio du jeu, et baisse presque à zéro le volume de Spotify pendant que la station
  joue. Rien n'est enregistré sur le disque.

## Légal

- **Aucun fichier ni code du jeu** n'est distribué. Solo uniquement ; n'utilise pas de mods en ligne.
- **Noms et logos** : le nom et le logo Spotify (icône de l'appli, icône de la station) appartiennent à Spotify AB. Ils servent seulement à indiquer avec quel service le mod fonctionne ; ils ne sont pas couverts par la licence MIT et n'impliquent aucun soutien de leur part.
- **Les conditions développeur de Spotify** interdisent les applis qui aident à *capter* le contenu diffusé, et sa
  politique développeur interdit de *synchroniser* des enregistrements musicaux avec un contenu visuel. Ce mod fait
  passer ton flux Spotify en direct dans la radio d'un jeu vidéo (rien n'est enregistré) : **il va contre ces
  conditions**. Spotify pourrait désactiver ton appli développeur ou agir sur ton compte. **À utiliser à tes
  risques**, pour un usage personnel et non commercial.
- Ce mod est sous **licence MIT** (© 2026 LimPack) : tu peux reprendre et modifier le code **en gardant la mention
  de copyright** (crédit LimPack). Les parties tierces gardent leurs licences : [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Compiler depuis les sources

Rust (rustup) et Visual Studio 2022 Build Tools (C++).

```powershell
cargo build --release                 # target\release\spotify_phone.dll -> plugins\spotify_phone.asi
cd vi_radio\asi; cargo build --release  # rustc 1.100.1 (imposé) -> vi_radio.dll -> plugins\vi_radio.asi
cargo test                            # tests unitaires + le script Luau compile
```

VISE : voir [vise/README.md](vise/README.md).

## Crédits

- **LimPack** — ce mod.
- [VISE](https://github.com/letilav0/VISE) de letilav0 (MIT) — le chargeur de mods et les scripts Luau.
- [GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) de c4k3ss (MIT) — la station de radio
  Spotify (vi_radio), légèrement modifiée ici (voir `vi_radio/NOTICE.md`).
