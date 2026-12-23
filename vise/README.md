# VISE with local changes / VISE avec modifications locales

The release package ships [VISE](https://github.com/letilav0/VISE) (MIT, letilav0) built from commit
`81f76bf3e4a48b5b092cae2b6a53da9c9bdb5ca2` plus `VISE-81f76bf-modifications-locales.patch` (this folder).
The patch adds what the phone app needs:

- drawing on the in-game phone's own 3D screen ("phone glass": `vise.ui.glass_begin/glass_end/glass_debug`);
- a phone tile that opens a real app page (clone of a stock app page) and a focus counter for the home screen;
- `vise.input.block_game_keys(mode)`: keeps keys from the game while you type in the app.

The VISE files in the package are built for **GTA VI Xbox build 1.0.2.1** (`profiles/1.0.2.1.json`).

## Build / Compiler

Visual Studio 2022 Build Tools (C++), CMake and Ninja (both come with the Build Tools), in a "x64 Native Tools" prompt:

```bat
git clone https://github.com/letilav0/VISE
cd VISE
git checkout 81f76bf3e4a48b5b092cae2b6a53da9c9bdb5ca2
git apply ..\VISE-81f76bf-modifications-locales.patch
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release -DVISE_BUILD_ADAPTERS=ON -DVISE_BUILD_LUAU_PLUGIN=ON -DVISE_BUILD_PLUGINS=OFF -DVISE_BUILD_HOSTS=OFF -DVISE_BUILD_MENU_PLUGIN=OFF
cmake --build build --parallel 8
```

FR : le paquet contient VISE (MIT, letilav0) compilé depuis ce commit avec ce patch : dessin sur l'écran 3D du
téléphone, tuile qui ouvre une vraie page d'appli, blocage des touches du jeu pendant la saisie. Fichiers prévus
pour GTA VI build Xbox 1.0.2.1. Pour compiler : les commandes ci-dessus.
