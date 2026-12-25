<p align="center"><img src="docs/images/logo.png" width="140" alt="Logo Spotify APP MOD"></p>

<h1 align="center">Spotify APP MOD</h1>
<p align="center"><b>Une appli de téléphone pour Spotify dans GTA VI</b> — un mod solo gratuit et open source<br>
<a href="README.md">🇬🇧 English version</a></p>

![Écrans de Spotify APP MOD](docs/images/showcase.png)
<sub>Écrans générés à partir du vrai script de l'app, avec des pochettes inventées (aperçus, pas des captures en jeu).</sub>

> **Version fusionnée du 23 décembre 2026.** Le dépôt réunit désormais le
> [Spotify APP MOD](https://github.com/LimPack1/Spotify-app-mod-GTVI) de LimPack et le
> [fork Crime City Game 6 Spotify Radio](https://github.com/Ho-Lee-Shit/Crime-City-Game-6-Spotify-Radio).
> La version contient l'appli de téléphone, le moteur radio et les corrections audio de LimPack, ainsi que les
> corrections d'interface de la version 0.6.0 : The Vault garde son nom et son icône, tandis que la ligne donneuse
> cachée fournit le libellé et l'icône de Spotify. La page locale de configuration est aussi traduite en anglais.
> Les réglages d'égalisation, de basses/aigus et de gain de loudness de l'ancienne version autonome ne sont
> volontairement pas repris. **LimPack** doit être crédité pour l'appli et la base radio fusionnée ; la radio
> d'origine est de **c4k3ss**. Voir [Credits](README.md#credits).

> **Mod de fan non officiel.** Sans lien avec Rockstar Games, Take-Two Interactive ou Spotify, et non approuvé par
> eux. « GTA » et « Spotify » sont des marques de leurs propriétaires, citées seulement pour dire avec quoi le mod
> fonctionne. **Aucun fichier du jeu n'est fourni.** Lis la partie [Légal](#légal) avant de l'utiliser : il va
> contre les conditions développeur de Spotify.

## Ce que fait le mod

- **Une appli dans le téléphone** (tuile *Spotify* du téléphone) : pochette, titre, progression,
  lecture/pause, précédent/suivant, aléatoire, volume — avec l'appli Spotify ouverte sur ton PC.
- **Ta bibliothèque** (titres likés, playlists) et **la recherche** (les 10 meilleurs titres ; un titre se lance et
  la musique continue avec son album), une fois ton compte relié.
- **Clavier ou manette** : le clavier du PC tape directement dans la recherche, la manette a un clavier à l'écran.
  Pendant que tu tapes, le jeu ne reçoit pas ces touches.
- **Son uniquement dans le jeu** : la musique passe sur une station de radio **Spotify** (autoradio, ou écouteurs du
  perso à pied). Elle démarre quand tu te branches, se met en pause quand tu débranches, et ne sort jamais toute
  seule des haut-parleurs du PC.

L'appli en jeu est en **anglais ou en français** : choisis avec l'écrou (en haut à droite du lecteur) → **Paramètres** → **Langue**.
**Paramètres** a aussi **Bloquer les touches du jeu** (oui par défaut, voir « Si ça ne marche pas »). Les choix sont gardés d'une partie à l'autre.

On y trouve aussi **Volume de la station**, **Basses · Autoradio**, **Basses · Écouteurs / oreillettes**, **Mode fête (fort hors voiture)** (Oui/Non) et **Compte Spotify**. Le **Mode fête** rend plus forts les haut-parleurs de la voiture entendus depuis l'extérieur : il ajoute **+50 dB de gain d'entrée à titre expérimental** au même étage que Volume de la station et suit les basses existantes. Les +50 dB sont une marge d'entrée, pas une promesse de +50 dB de volume de sortie. La lecture ordinaire comme le mode fête utilisent des dynamiques indépendantes pour les bandes basse et haute après une séparation linéaire en phase à 160 Hz (513 coefficients). Chaque bande possède son propre limiteur stéréo lié, suréchantillonné 8×, au relâchement lent : les crêtes de basses ne réduisent donc pas les médiums et aigus, et la forme d'onde des basses n'est pas continuellement écrasée. Les deux bandes ne sont recomposées qu'après limitation, puis passent par une garde finale douce de crêtes réelles. Le mode fête possède des filtres et limiteurs à part et utilise actuellement les mêmes plafonds équilibrés bas/haut et la même garde prudente à 0,94, sans atténuation de la bande basse ni accent sur les aigus ; le poids des basses passe avant l'ancien gain de sonorité du mode fête. La lecture ordinaire limite la bande basse à 0,95 et la bande haute à 0,50 ; l'égalisation des basses reste le moyen d'augmenter le niveau des basses. Le volume normal sans basses garde son trajet d'origine. Le mode est désactivé à l'intérieur de la voiture.

| Lecteur | Bibliothèque | Recherche | Résultats | Playlist |
|---|---|---|---|---|
| ![](docs/images/1-player.png) | ![](docs/images/2-library.png) | ![](docs/images/3-search.png) | ![](docs/images/4-results.png) | ![](docs/images/5-playlist.png) |

## Prérequis

- **GTA VI, build Xbox 1.0.2.1**, qui tourne déjà sous Windows avec VODKA (by skuza)
  (le dossier où se trouve `vodka.exe`). Ce mod n'explique pas et ne fournit pas de quoi faire tourner le jeu.
- **[VISE](https://github.com/letilav0/VISE/releases/latest) 0.8.0 ou plus récent**, le chargeur de mods officiel (gratuit, MIT). Il n'est **pas dans le paquet principal** :
  tu l'installes et le mets à jour toi-même (étape 2), et sa mise à jour ne touche pas à ce mod. Le paquet `with-VISE-0.9.8` le contient déjà. La v1.3.0 a été testée avec
  VISE 0.8.0 à 0.9.8 ; le VISE le plus récent est conseillé, surtout avec une manette PlayStation.
- **Windows 10 ou 11**, 64 bits, internet.
- **L'appli Spotify pour PC** et un compte **Spotify Premium** (Spotify ne laisse piloter la lecture qu'aux comptes
  Premium).
- Pour la bibliothèque, la recherche et le volume : une **appli développeur Spotify** gratuite, créée par toi
  (2 minutes, plus bas).
- **Un seul** mod de station musicale à la fois : n'installe pas **YouTube APP MOD** (la version YouTube Music de ce mod)
  en même temps. Le `vi_radio.asi` de ce paquet remplace tout autre vi_radio.

## Installer

1. **Ferme le jeu.** Conseillé : travaille dans une **copie** de ton dossier VODKA et garde tes sauvegardes de côté.
2. **Installe VISE** : télécharge `VISE-Runner-Bundle-…-windows-x64.zip` dans ses [Releases](https://github.com/letilav0/VISE/releases/latest), extrais **tout** le
   zip, double-clique sur **`Install-VISE.cmd`** et choisis le dossier où se trouve `vodka.exe`. Tu as déjà VISE 0.8.0
   ou plus récent : passe à la suite.
   **Plus simple pour une première installation** : saute cette étape et prends **`SpotifyAppMod-v1.3.0-with-VISE-0.9.8.zip`**
   à l'étape 3 : il contient le VISE 0.9.8 officiel (chargeur, moteur de scripts et pont ViceHook, sans Kerosene ni menu).
   Tu as déjà VISE avec un `vise.ini` que tu as modifié ? Ne remplace pas ce fichier à l'étape 5.
   **Alerte antivirus ?** Windows Defender signale d'anciennes versions de VISE, dont la 0.9.5 (`vise-luau.asi`), et plus aucun mod à script ne se charge. L'auteur de VISE parle d'un faux positif ([suivi de VISE](https://github.com/letilav0/VISE/issues)). Prends VISE uniquement sur sa page officielle.
   **Tu avais la v1.0.0 de ce mod ?** Fais aussi cette étape : la v1.0.0 venait avec son propre VISE modifié, que cette
   version n'utilise plus.
3. Télécharge **`SpotifyAppMod-v1.3.0-windows.zip`** (ou celui `with-VISE-0.9.8`, voir l'étape 2) dans les [Releases](../../releases/latest).
   *Vérification facultative* : `Get-FileHash .\SpotifyAppMod-v1.3.0-windows.zip` dans PowerShell doit donner la valeur
   de `SHA256SUMS.txt`.
4. Clic droit sur le zip → **Extraire tout**.
5. Ouvre le dossier **`mod-files`**, sélectionne tout (**Ctrl+A**) et glisse-le **dans le dossier où se trouve
   `vodka.exe`** (au même niveau, pas dans un sous-dossier). Si Windows demande de remplacer des fichiers :
   **Remplacer**.
   **Quel `vodka.exe` ?** Celui que ton lanceur démarre vraiment (l'Americas Launcher garde ses propres copies de VODKA).
   Pour le trouver : lance le jeu, ouvre le **Gestionnaire des tâches → Détails**, clic droit sur **`vodka.exe`** →
   **Ouvrir l'emplacement du fichier**. Ferme ensuite le jeu et mets VISE et le mod **là**, pas dans le dossier `mods`
   du lanceur : VISE ne lit que les dossiers `plugins\` et `scripts\` à côté de `vodka.exe`. Si le lanceur met à jour ou
   recompile VODKA, revérifie.

   ```
   vodka.exe              (déjà là)
   xinput1_4.dll  vise_core.dll  vise.ini …     <- VISE, de l'étape 2
   plugins\  spotify_phone.asi  vi_radio.asi  vi_radio.toml
   scripts\  spotify_phone.luau  spotify_phone\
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
| Ouvrir / fermer l'appli | la tuile *Spotify* du téléphone ; Retour arrière sur le lecteur la ferme | la tuile ; B la ferme |
| Lecteur : choisir un bouton (ça tourne en boucle) | ← → | croix ← → |
| Lecteur : volume | ↑ ↓ | croix ↑ ↓ |
| Cœur : liker / retirer ; répéter : playlist, titre, non | Entrée | A |
| Avancer dans le morceau : choisis la barre, puis | Entrée, ← → (10 s chacun), Entrée pour finir | A, croix ← →, A ou B pour finir |
| File d'attente (à regarder) | ↑ ↓, Retour arrière pour quitter | croix ↑ ↓, B |
| Valider / retour | Entrée / Retour arrière ou Échap | A / B |
| Paramètres (écrou) | ← depuis aléatoire mène à l'écrou, puis Entrée | croix ←, puis A |
| Recherche : taper | lettres, chiffres, Espace · Retour arrière efface · Entrée cherche · Échap sort | clavier à l'écran : A tape, X efface, Y cherche, B sort |

Boutons du lecteur, de gauche à droite : aléatoire, précédent, lecture/pause, suivant, répéter, **Bibliothèque**, **file d'attente**, cœur, barre de progression, puis l'**écrou** (en haut à droite).
Bibliothèque : **Rechercher** (1re ligne), tes **titres likés**, puis **tes playlists**.

## Si ça ne marche pas

| Ce que tu vois | À faire |
|---|---|
| Tous les mods ont disparu, pas d'appli, après une alerte antivirus | Voir **Alerte antivirus ?** à l'étape 2 : l'antivirus a retiré `plugins\vise-luau.asi` de VISE. |
| Pas d'appli dans le téléphone | VISE n'est pas installé, est plus ancien que la 0.8.0, ou les fichiers ne sont pas à côté de `vodka.exe` (étapes 2 et 5). Lis `vise.log` à côté de `vodka.exe`. |
| L'appli s'affiche à plat par-dessus le jeu, pas sur le téléphone 3D | Le mod n'a pas trouvé l'écran du téléphone à temps. Referme et rouvre le téléphone ; cherche `phone screen` dans `vise.log`. |
| Le cœur affiche « Relie ton compte à nouveau » | Les comptes reliés avant la v1.3.0 n'autorisaient pas à changer tes titres likés. Écrou → **Paramètres** → **Compte Spotify** : Entrée / A, puis accepte dans le navigateur. Une seule fois. |
| « Lance Spotify sur ton PC » | Ouvre l'appli Spotify sur le PC. |
| **Entrée / A sur lecture ne fait rien**, « Mets tes écouteurs ou la radio sur Spotify » | C'est voulu : la musique ne passe que par le jeu. Écouteurs à pied, ou autoradio, sur la station **Spotify** de la roue des radios, puis relance la lecture. Si ça ne joue toujours pas : Spotify ouvert avec un morceau chargé, compte Premium. |
| « Mets tes écouteurs : radio > Spotify » sans fin | Tu n'es pas sur la station Spotify, ou un autre mod de station (YouTube APP MOD) est installé. |
| Un autre mod qui lit les touches (un menu, une touche pour quitter…) marche mal avec celui-ci | Écrou → **Paramètres** → **Bloquer les touches du jeu** : **Non**. Le mod ne touche alors jamais à la façon dont le lanceur lit le clavier et les manettes (ton perso peut bouger pendant que tu tapes une recherche). |
| Pas d'appli avec l'Americas Launcher | Les fichiers ne sont pas à côté du `vodka.exe` qu'il démarre : voir l'étape 5 (**Quel `vodka.exe` ?**). |
| La page locale refuse la liaison | La Redirect URI doit être exactement `http://127.0.0.1:8888/callback`, avec *Web API* coché. |
| **La station est trop faible** | Dans l'ordre : 1. Volume de Spotify à 100 % (↑ dans l'appli, ou le curseur de Spotify sur le PC) : même à 70 % la station est nettement plus faible. 2. Le jeu à 100 % dans le mélangeur de volume de Windows, et le volume de la radio monté dans les réglages audio du jeu. 3. Dans les paramètres de Spotify, *Normaliser le volume* activé. 4. Toujours faible : écrou → **Paramètres** → **Volume de la station** : +3, +6 ou +9 dB. |
| La musique change mais pas de son en jeu | Regarde `plugins\vi_radio.log` ; `vi_radio.toml` doit toujours être là. |

Limites connues : les touches sont cachées au jeu avec les lanceurs qui les lisent comme VODKA (avec un autre, ton
perso peut bouger pendant que tu tapes) ; **manettes PlayStation (DualSense, DualShock 4)** : VODKA les lit à sa façon, le
jeu voit donc aussi leurs boutons : B ferme l'appli au lieu de revenir d'une page ; l'appli ne voit la manette que si
VISE sait la lire (VISE 0.9.5 l'a ajouté sous VODKA). **Les manettes PlayStation ne sont pas encore confirmées : dis-nous en commentaire si ça marche chez toi.** ; 50 playlists / 50 titres / 10 résultats de recherche ; les playlists que tu suis sans en être
propriétaire ne s'ouvrent plus (règle Spotify depuis février 2026) ; la recherche tape a-z, 0-9 et espace
(*beyonce* trouve Beyoncé).

## Désinstaller

Jeu fermé, supprime à côté de `vodka.exe` : `plugins\spotify_phone.asi`, `plugins\vi_radio.*`,
`scripts\spotify_phone.luau` et `scripts\spotify_phone\`. VISE reste pour tes autres mods ; pour
l'enlever aussi : `Install-VISE.cmd /uninstall "<dossier de vodka.exe>"`.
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
    (bibliothèque, recherche, volume, lancer un titre, liker, file d'attente) ;
  - `http://127.0.0.1:8888` — une page locale sur ton PC, seulement pendant la liaison (10 minutes au plus),
    ouverte dans ton navigateur par défaut ;
  - la mise à jour de vi_radio (releases GitHub de c4k3ss) seulement si tu supprimes `vi_radio.toml`.
- **Aucune télémétrie.**
- **Fichiers écrits** : `%APPDATA%\gta6-spotify-phone\` (`client_id.txt`, `refresh_token.txt`) ;
  `scripts\spotify_phone\` (une copie de la police Segoe UI de Windows, jusqu'à 100 pochettes) ;
  `plugins\vi_radio.log` et quelques petits fichiers d'état à côté.
- **Dans le processus du jeu** (en mémoire seulement, les fichiers du jeu ne sont jamais modifiés) : VISE charge le mod.
  `spotify_phone.asi` surveille les appels graphiques (Direct3D 12) qui créent l'écran du téléphone et y affiche l'image de
  l'appli ; quand l'appli est ouverte, il cache au jeu les touches qu'elle utilise. Les touches ne sont ni enregistrées
  ni envoyées. L'image et le filtre s'arrêtent quand l'appli se ferme (code : `src/phone/`). vi_radio capte **seulement le son de l'appli Spotify** (boucle locale Windows par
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
cargo test                            # tests unitaires + l'appli Luau exécutée contre un faux VISE
```

`cargo test --release --test real_vise -- --ignored` fait tourner le mod dans le vrai moteur de scripts de VISE
(`VISE_SDK` = un VISE Developer SDK extrait).

## Crédits

- **LimPack** — ce mod.
- [VISE](https://github.com/letilav0/VISE) de letilav0 (MIT) — le chargeur de mods et les scripts Luau.
- [GTA-VI-Spotify-Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio) de c4k3ss (MIT) — la station de radio
  Spotify (vi_radio), légèrement modifiée ici (voir `vi_radio/NOTICE.md`).
