# NEON CHOMP RT

**Pac-Man 3D en Rust, ray tracing matériel Vulkan, assets Blender et bande-son synthwave originale.**

Un jeu d'arcade complet — labyrinthe 28×31, quatre fantômes à IA classique, super-gommes, fruits bonus, combos, niveaux, vies, meilleur score et mode attractif autopiloté — rendu **entièrement par lancer de rayons matériel** (`VK_KHR_ray_tracing_pipeline` + `VK_KHR_acceleration_structure` + `VK_KHR_ray_tracing_position_fetch`), sans rasterisation de la scène 3D.

![Écran titre de NEON CHOMP RT](docs/screenshots/01-title.jpg)

| Diorama — vue d'ensemble | Poursuite — gros plan | Mode effrayé |
|---|---|---|
| ![Gameplay diorama](docs/screenshots/02-gameplay-diorama.jpg) | ![Gameplay poursuite](docs/screenshots/03-gameplay-poursuite.jpg) | ![Mode effrayé](docs/screenshots/04-mode-effraye.jpg) |

> Captures 1920×1080 en qualité **Ultra** (rendu interne 2880×1620, suréchantillonnage 1,5×). Les PNG pleine résolution sont dans `docs/screenshots/`.

### Cracktro « ABOUT » — mega démo, tous les effets sur un seul écran

![Cracktro mega demo](docs/screenshots/05-cracktro-megademo.jpg)

> Une seule vue permanente : bannière copperbars + logo ondulant, panneaux Tunnel, Rotozoomer + Water/Ripple, Star Wars scroller, BOBs & Sprites, Vector Balls, Glenz Vectors, Flat/Gouraud/Phong, Morphing SDF, fond Plasma + Starfield, scrollers sinusoïdal et bouncing/swing, quatre boîtes ASCII/ANSI et fades périodiques (24 s).

---

## 1. Ce que fait le projet

### Jeu
- **Labyrinthe classique 28×31** (246 gommes dont 4 super-gommes), tunnel latéral avec enroulement, maison des fantômes et porte.
- **Pac-Man** : déplacement fluide sur la grille, virages bufferisés, demi-tour immédiat, bouche animée en vraie 3D (6 variantes de maillage), ralentissement dans le tunnel, accélération par niveau.
- **Quatre fantômes** avec leurs personnalités :
  - **Blinky** (rouge) poursuit directement Pac-Man et accélère en « Cruise Elroy » quand il reste peu de gommes ;
  - **Pinky** (rose) vise 4 tuiles devant Pac-Man ;
  - **Inky** (cyan) combine la position de Blinky et deux tuiles devant Pac-Man ;
  - **Clyde** (orange) poursuit de près puis fuit vers son coin dès qu'il est à plus de 8 tuiles.
- Alternance **Scatter / Chase** (7–20 s), **mode effrayé** (2,5 s à 7 s selon le niveau, clignotement sur les 2 dernières secondes), **combos 200 → 400 → 800 → 1600**, fantômes mangés qui rentrent en « yeux » puis ressortent de la maison.
- **Fruits bonus** : cerise, fraise, orange, raisins (modèles Blender), apparaissent à 70 et 170 gommes, valeur 100 → 5000 points selon le niveau.
- **Score, meilleur score sauvegardé, vies, vie bonus tous les 10 000 points, niveaux infinis** (vitesse et durée de l'effet effrayé évoluent).
- **Mode attractif** : sur l'écran titre, l'IA de démonstration joue réellement une partie derrière le menu, caméra en orbite.
- **Caméras** : Diorama (labyrinthe entier, parallaxe douce), Poursuite (zoom cinématique qui suit Pac-Man, mini-carte HUD), Orbite cinématique (menu).
- **Interface** : menu titre, HUD (score, vies, niveau, meilleur score, barre de super-gomme, combo, IPS), mini-carte en Poursuite, popups de score projetés en 3D, pause, game over, game over avec « nouveau record ».
- **Audio** : musique synthwave bouclée de 16 s et 11 effets sonores (waka-waka alterné, super-gomme, fantôme mangé, fruit, mort, vie bonus, niveau terminé, début de partie, game over, UI) — tout est synthétisé par script, sans sample externe.
- **Autopilote** : IA de démonstration (recherche de chemin BFS vers les gommes/fruits, évitement des fantômes, chasse aux fantômes effrayés) utilisée pour le mode attractif, `--autoplay` et les benchmarks.
- **Cracktro « ABOUT » (bouton du menu titre ou F1)** : mega démo demoscene **sur un seul écran** (pas de découpage en scènes) qui décrit le jeu et sa fabrication. Tous les effets sont visibles simultanément : bannière **copperbars / rasterbars** avec **logo ondulant / distordu** et **starfield**, fond **plasma** + **starfield** + **fades** périodiques (24 s, tramage Bayer), panneau **tunnel** polaire, panneau **rotozoomer + water / ripple** (champ de hauteur, réfraction, spéculaires, caustiques), panneau **Star Wars scroller** en perspective, panneau **BOBs & sprites** (Pac-Man, fantômes et orbes rebondissants), panneau **vector balls** (nœud de tore (2,3) + globe, 82 billes 3D), panneau **Glenz vectors** (cube translucide + octaèdre filaire triés en profondeur), panneau **flat / Gouraud / Phong shading**, panneau **morphing SDF** cercle → carré → étoile, **scroller sinusoïdal**, **scroller bouncing / swing**, et quatre **boîtes de texte ASCII / ANSI** (JEU, MOTEUR, MAKING-OF, COMMANDES). Retour au menu par **ÉCHAP / ENTRÉE / ESPACE / F1** ou bouton **RETOUR**.
- **Mode triche (F8)** : Pac-Man invincible, 1,35× plus rapide, 5 vies et super-gomme entretenue en permanence (les fantômes restent bleus et peuvent être enchaînés pour 200 → 1600 points). Un badge **MODE TRICHE · F8** s'affiche dans le HUD ; le score de la partie n'est alors plus éligible au meilleur score. F8 fonctionne aussi depuis le menu titre (bouton **MODE TRICHE**) et la cracktro.

### Rendu (ray tracing matériel)
- **Pipeline de ray tracing Vulkan** (`ash`, Rust) :
  - BLAS : décor statique en **20 géométries** (16 masques de voisinage pour les dessus de murs → contour néon continu sur les seuls bords exposés, côtés, 2 tours, anneau), 6 variantes de Pac-Man, fantôme (corps + yeux + pupilles), 4 fruits, sphère de gomme ;
  - TLAS reconstruit chaque frame, double-buffer par frame en vol, instances des gommes/fantômes/joueur/fruit ;
  - Shaders `rgen` / 2 `rmiss` (ciel + ombre) / 1 `rchit`, SBT dédié (`shaderGroupHandleSize`, alignements et stride de géométrie à 0 pour partager le hit group) ;
  - **Aucun buffer de normales ni d'UV** : les normales sont analytiques (sphères, dôme/jupe de fantôme, plans) ou dérivées des positions des triangles via `VK_KHR_ray_tracing_position_fetch` ; les matériaux sont procéduraux.
- **Effets par lancer de rayons** :
  - ombres portées par lumière clé directionnelle ;
  - jusqu'à **4 ombres de lumières ponctuelles** (halo du joueur, super-gomme/effet effrayé, fantôme, lueur de la maison) ;
  - **réflexions miroir** (1 rebond) : sol d'arène en verre noir, reflets des tours, des néons et des personnages ; reflets spéculaires sur murs, fantômes et fruits ;
  - **occlusion ambiante** par rayons courts (0, 1 ou 2 rayons selon la qualité) ;
  - **sol analytique infini** : marqueterie, cadre néon animé autour du labyrinthe, anneau et balayage lumineux, seuil de la porte des fantômes ;
  - **ciel synthwave procédural** : dégradé, soleil rayé et étoiles, visible dans les reflets et en vue Poursuite.
- **Post-traitement HDR** :
  - cible interne `RGBA16F` écrite par le ray generator ;
  - **bloom multi-échelle** en compute (extraction des hautes lumières + downscale, flou gaussien séparable 9 points demi-résolution, downscale quart de résolution + flou) ;
  - tone mapping **ACES**, étalonnage, saturation, vignette, grain animé ;
  - **suréchantillonnage** en Ultra (jusqu'à 1,5×) et upscale **Catmull-Rom 9 points**, aberration chromatique légère ;
  - **FXAA** en passe graphique avant l'interface.
- **Interface 2D** : atlas de polices dynamique (`fontdue`), texte et formes SDF anti-aliasées (rectangles arrondis, halos, icônes Pac-Man, barre de progression), fusion alpha, pipeline dédié.
- **Cracktro** : passe graphique dédiée sans ray tracing — `shaders/cracktro.frag` compose sur un seul écran le fond plasma/starfield/copperbars et les panneaux (tunnel, rotozoomer + eau, décor Star Wars, BOBs & sprites, vector balls, sphères flat/Gouraud/Phong, morphing SDF, tramage Bayer, fades). L'overlay 2D CPU ajoute le logo ondulant, les scrollers sinusoïdal et bouncing/swing (quads texturés dont les coins sont transformés glyphe par glyphe), le crawl Star Wars en perspective, les polygones Glenz (triangles mélangés alpha triés en profondeur) et les quatre boîtes ANSI en DejaVu Sans Mono.
- **Qualité** : trois préréglages (Performance / Équilibré / Ultra) avec budget de pixels internes adaptatif en fonction de la résolution de sortie ; changement à chaud via F2.

### Performance (mesurée)
- Rendu **headless** : plusieurs centaines d'images/s en 1080p, **78 images/s en 8K natif Ultra** sur une RTX 3070 (voir §5).
- **Pas de VSync en headless** ; en fenêtre, le FIFO plafonne au taux de l'écran (utiliser `--no-vsync` ou F2/qualité pour désynchroniser).
- Le CPU n'est jamais le facteur limitant en usage normal : la boucle de rendu est pilotée par la GPU.

---

## 2. Pourquoi Vulkan natif (et pas Bevy/wgpu) ?

La demande citait « Bevy, Vulkan n'est pas strict, wgpu (backend Vulkan) en Rust ou C++ ». Le choix retenu est **Rust + Vulkan natif via `ash`** car :

- ni Bevy ni `wgpu` (stable) n'exposent le **pipeline de ray tracing matériel Vulkan** (`VK_KHR_ray_tracing_pipeline`, BLAS/TLAS, Shader Binding Table) ; `wgpu` ne permet pas d'écrire un `rgen`/`rchit`/`rmiss` sans descendre au niveau `wgpu-hal`/unsafe ;
- le sujet imposait un **vrai ray tracing matériel** et une qualité graphique élevée : `ash` donne un accès direct aux extensions RT, à la synchronisation fine, aux timestamps GPU et au contrôle de la SBT ;
- `winit` gère fenêtre et entrées, `glam` les mathématiques, `fontdue` l'atlas de polices, `rodio` l'audio, `gltf` la lecture des GLB exportés par Blender.
- Le rendu 3D ne comporte **aucune passe raster** : seuls le FXAA et l'interface 2D sont rastérisés, après le ray tracing.

---

## 3. Prérequis et lancement

### Prérequis
- **Rust** stable récent (testé avec `rustc 1.100.1`, édition 2021) et Cargo ;
- **GPU Vulkan 1.3** supportant `VK_KHR_acceleration_structure`, `VK_KHR_ray_tracing_pipeline`, `VK_KHR_deferred_host_operations` et `VK_KHR_ray_tracing_position_fetch` (NVIDIA RTX 20xx+ ; testé sur RTX 3070, pilote 615.71.09, API Vulkan 1.3) ;
- `glslangValidator` (paquet `glslang` sur Manjaro/Arch, `glslang-tools` sur Debian/Ubuntu, ou SDK Vulkan) pour compiler les shaders dans `build.rs` ;
- Linux X11 ou Wayland (testé sous X11 et Xvfb) ; une sortie audio est optionnelle (le jeu reste muet sans périphérique).

### Compiler et jouer
```bash
cd neon-chomp-rt
cargo run --release
```
Le premier build compile les shaders GLSL en SPIR-V et embarque les polices, modèles GLB et WAV dans le binaire (`~12 Mo`). Aucun téléchargement d'asset n'est nécessaire au lancement.

Options utiles :
```bash
cargo run --release -- --fullscreen                 # plein écran (F11 en jeu)
cargo run --release -- --no-vsync                   # désynchronisation (FIFO désactivé)
cargo run --release -- --quality ultra              # performance | balanced/equilibre | ultra
cargo run --release -- --start --autoplay --cam poursuite   # démo jouée par l'IA
cargo run --release -- --about                      # démarre directement sur la cracktro
cargo run --release -- --about --about-time 10      # cracktro avec un décalage temporel de 10 s (animations/fade)
cargo run --release -- --start --cheat              # partie avec le mode triche actif (équivalent F8)
cargo run --release -- --help
```

### Benchmark et captures hors écran
```bash
# Benchmark reproductible (12 cas, 1080p → 8K natif) :
scripts/benchmark.sh

# Exemple : 1080p Ultra avec capture PNG
./target/release/neon-chomp-rt --headless --start --autoplay \
    --width 1920 --height 1080 --quality ultra --warmup 240 --frames 2 \
    --shot docs/screenshots/02-gameplay-diorama.png

# 8K natif (7680×2160) :
./target/release/neon-chomp-rt --headless --start --autoplay \
    --width 7680 --height 2160 --quality ultra --scale 1.0 --frames 120
```
`--headless` n'ouvre aucune fenêtre, rend hors écran, imprime les timings CPU/GPU et peut sauvegarder la dernière image (`--shot`). `--frames`/`--seconds` et `--warmup` contrôlent la mesure. Les options complètes sont listées par `--help`.

### Binaires distribuables (`releases/`)

| Fichier | Plateforme | Remarques |
|---|---|---|
| `releases/NEON_CHOMP_RT-0.1.0-x86_64.AppImage` | Linux x86_64 | AppImage autonome (7,2 Mo), icône + `.desktop` intégrés, testé directement via FUSE |
| `releases/NEON_CHOMP_RT-0.1.0-windows-x86_64.exe` | Windows 10/11 x86_64 | MSVC, CRT statique, icône intégrée (9,9 Mo), testé sous Wine 11.19 (rendu RT + cracktro) |
| `releases/SHA256SUMS` | — | Empreintes SHA-256 (`sha256sum -c SHA256SUMS` depuis `releases/`) |

```bash
./releases/NEON_CHOMP_RT-0.1.0-x86_64.AppImage        # Linux
wine releases/NEON_CHOMP_RT-0.1.0-windows-x86_64.exe  # test Windows sous Wine
scripts/build_releases.sh                             # reconstruit les deux binaires + SHA256SUMS
```
Prérequis de build des releases : `cargo-xwin`, cible `x86_64-pc-windows-msvc`, `llvm-rc`, `clang`/`lld-link`, `glslangValidator`, `mksquashfs`, `python3` + Pillow, `curl`. L'AppImage est construite avec `appimagetool` (téléchargé dans `target/appimage/`). Détails et prérequis d'exécution : `releases/LISEZMOI.md`.

---

## 4. Commandes

| Action | Touches |
|---|---|
| Se déplacer | Flèches ou **ZQSD** (positions physiques W/A/S/D : compatibles AZERTY et QWERTY) |
| Valider / commencer / rejouer | Entrée ou Espace |
| Pause / reprendre | P ou Échap |
| Changer de caméra (Diorama ↔ Poursuite) | C |
| Changer de qualité (Performance → Équilibré → Ultra) | F2 |
| Ouvrir la cracktro « ABOUT » (menu titre) | Bouton **ABOUT · CRACKTRO** ou F1 |
| Activer / désactiver le mode triche | F8 (ou bouton **MODE TRICHE** du menu titre) |
| Cracktro : retour au menu | Échap, Entrée, Espace, Retour arrière, F1 ou bouton **RETOUR** |
| Couper / rétablir le son | M |
| Plein écran | F11 |
| Quitter depuis le menu titre | Échap ou bouton QUITTER |
| Menus | Souris (survol + clic) ou Entrée |

**Souris / focus** : un clic n'importe où sur l'écran titre lance la partie (le bouton JOUER reste la cible principale) ; en pause, un clic hors du panneau reprend la partie. La fenêtre demande le focus à l'ouverture et quand le pointeur y entre. Si un clic semble ignoré par le gestionnaire de fenêtres, cliquez une seconde fois ou appuyez sur Entrée. Pour diagnostiquer : `NC_DEBUG_INPUT=1 cargo run --release` affiche les événements souris/focus dans le terminal.

**Dépannage (gel au démarrage / clic inopérant)** : deux bugs de synchronisation ont été corrigés après les premiers tests réels : (1) la fence de frame n'est plus désarmée avant l'acquisition de l'image swapchain — si le gestionnaire de fenêtres déplace/active la fenêtre et que `vkAcquireNextImageKHR` répond `OUT_OF_DATE`, l'application recréait la swapchain puis attendait indéfiniment une fence jamais signalée ; (2) le renderer est détruit et retiré de l'application avant `event_loop.exit()`, ce qui évite tout usage d'un device Vulkan détruit par un `RedrawRequested` encore en file (crash à la fermeture). Le binaire release fourni contient ces correctifs, testés sur l'affichage X11 réel avec MangoHud actif (clic sur JOUER, changement de fenêtre, redimensionnement, changement de qualité) ainsi que sous Xvfb.

---

## 5. Performances mesurées

### Protocole
- Machine de test : **NVIDIA GeForce RTX 3070 8 Go**, pilote 615.71.09, Vulkan 1.4.363, processeur 12 cœurs, 62 Go de RAM, Manjaro Linux.
- Mode **headless** (`--start --autoplay`), rendu complet : ray tracing + bloom + post + FXAA + interface 2D, **sans VSync ni présentation swapchain**.
- `Temps GPU` = timestamps Vulkan (`VK_QUERY_TYPE_TIMESTAMP`) de début/fin de la commande complète ; `Débit` = débit réel de bout en bout de la boucle headless.
- Script : `scripts/benchmark.sh` ; logs bruts : `docs/benchmarks/logs/` ; données : `docs/benchmarks/resultats.tsv`.
- Mesures effectuées le 25/12/2026, chaque cas avec 80 à 360 frames mesurées après 150 frames de préchauffage.

### Résultats — RTX 3070 (mesurés)

| Cas | Sortie | Qualité | Rendu interne | Échelle | Temps GPU | Débit GPU | Débit bout-en-bout |
|---|---|---|---|---|---|---|---|
| 1080p Performance | 1920×1080 | Performance | 1286×724 | 67 % | 0,91 ms | 1093,5 ips | 1067,7 ips |
| 1080p Équilibré | 1920×1080 | Équilibré | 1920×1080 | 100 % | 1,68 ms | 597,0 ips | 588,2 ips |
| 1080p Ultra (SSAA) | 1920×1080 | Ultra | 2880×1620 | 150 % | 4,25 ms | 235,4 ips | 233,9 ips |
| 1440p Équilibré | 2560×1440 | Équilibré | 2348×1321 | 92 % | 2,74 ms | 364,8 ips | 362,2 ips |
| 1440p Ultra (SSAA) | 2560×1440 | Ultra | 3098×1743 | 121 % | 5,11 ms | 195,8 ips | 194,8 ips |
| 4K Équilibré | 3840×2160 | Équilibré | 2348×1321 | 61 % | 3,21 ms | 311,3 ips | 307,1 ips |
| 4K Ultra | 3840×2160 | Ultra | 3098×1743 | 81 % | 5,51 ms | 181,4 ips | 180,5 ips |
| 8K Performance | 7680×2160 | Performance | 2611×734 | 34 % | 3,00 ms | 333,3 ips | 327,1 ips |
| 8K Équilibré | 7680×2160 | Équilibré | 3840×1080 | 50 % | 4,46 ms | 224,0 ips | 221,9 ips |
| 8K Ultra | 7680×2160 | Ultra | 4382×1232 | 57 % | 5,77 ms | 173,4 ips | 171,4 ips |
| **8K Ultra natif** (Diorama) | 7680×2160 | Ultra | 7680×2160 | 100 % | 12,47 ms | **80,2 ips** | 80,0 ips |
| **8K Ultra natif** (Poursuite) | 7680×2160 | Ultra | 7680×2160 | 100 % | 16,75 ms | **59,7 ips** | 59,4 ips |

À 8K natif Ultra : 4 ombres ponctuelles, 2 rayons d'AO, réflexions, FXAA, soit le préréglage le plus coûteux. La vue Poursuite est plus lourde que le Diorama (davantage de rayons qui touchent les murs et personnages, donc de travail secondaire). La mesure en 8K natif a aussi été contrôlée par horloge murale (`date` + `time` shell) : 240 frames en 3,07 s de boucle mesurée, 5,35 s murale avec initialisation + préchauffage.

### Objectifs demandés

| Objectif | Référence mesurée sur RTX 3070 | Lecture / extrapolation | Verdict |
|---|---|---|---|
| **2080 Ti : ≥ 60 ips en 1080p** | 597 ips en 1080p Équilibré natif ; 235 ips en Ultra 1,5× | En ray tracing, une 2080 Ti est typiquement 0,6–0,75× une 3070 ; on attend ~350+ ips en Équilibré et ~140+ en Ultra | **Largement dépassé** (extrapolé) |
| **3090 et mieux : bonnes performances** | 4K Ultra 181 ips ; 8K Ultra (interne 57 %) 173 ips ; 8K natif 80 ips | Une 3090 est typiquement 1,5–1,8× une 3070 ; 4K Ultra > 250 ips et 8K natif > 110 ips attendus | **Très confortable** (extrapolé) |
| **4090 : ≥ 30 ips en 7680×2160** | 8K natif Ultra : 80 ips (Diorama), 59,7 ips (Poursuite) | Une 4090 est typiquement 3–4× une 3070 en RT ; > 180 ips attendus en 8K natif Ultra | **Largement dépassé** (extrapolé) |

**Honnêteté sur les chiffres** : seules les valeurs RTX 3070 ont été mesurées ici. Les colonnes « extrapolé » sont des ordres de grandeur basés sur les écarts relatifs connus entre ces GPU en ray tracing ; elles ne remplacent pas une mesure. Le script `scripts/benchmark.sh` est fourni pour rejouer exactement le protocole sur 2080 Ti, 3090 ou 4090. Les débits headless n'incluent pas la présentation à l'écran : avec le VSync actif, le jeu est plafonné au taux de rafraîchissement du moniteur (60 Hz = 60 ips, ce qui reste ≥ 30 ips en 8K). En fenêtre sans VSync, le CPU de la machine de test encode confortablement plus de 1000 ips en 1080p (le GPU y est aussi autour de 1090 ips en Performance).

### Pourquoi ces chiffres sont-ils possibles ?
- Scène **très compacte** : ~250 instances TLAS, quelques milliers de triangles, BLAS construits une fois, shaders de matériaux procéduraux sans textures ;
- **1 échantillon par pixel** en ray tracing (pas de path tracing multi-rebond), un seul rebond de réflexion, AO à 1–2 rayons, ombres dures à 1 rayon ;
- **Budget de résolution interne** maîtrisé (Équilibré et Ultra réduisent l'échelle en 4K/8K et utilisent Catmull-Rom + FXAA) ;
- **RTX 3070** : 46 SM, 40 cœurs RT de 2ᵉ génération, 588 Go/s de bande passante ; le ray tracing est ici limité par les rayons secondaires et le post-traitement, pas par la complexité géométrique.

---

## 6. Architecture du projet

```
neon-chomp-rt/
├── Cargo.toml, Cargo.lock, build.rs      # compilation des shaders GLSL → SPIR-V
├── src/
│   ├── main.rs            # CLI, boucle winit, App, headless benchmark + PNG
│   ├── game.rs            # simulation 120 Hz, IA des 4 fantômes, autopilote, score, popups, tests
│   ├── camera.rs          # Diorama (fit automatique), Poursuite, orbite, tremblement
│   ├── cracktro.rs        # cracktro mono-écran : overlay 2D (logo, scrollers, Star Wars, Glenz, ANSI)
│   ├── maze.rs            # labyrinthe 28×31 et helpers de collision
│   ├── asset.rs           # lecture GLB, triangle soup, décor statique (murs, tours, tore)
│   ├── quality.rs         # préréglages, budgets de résolution interne
│   ├── audio.rs           # musique en boucle + SFX via rodio
│   ├── ui.rs              # atlas fontdue dynamique, HUD/menus SDF, mini-carte, popups
│   └── renderer/
│       ├── mod.rs         # instance/device, swapchain, RT pipeline, SBT, BLAS/TLAS,
│       │                  # cibles par frame, bloom/post/FXAA/UI, resize, qualité, readback PNG
│       └── vk_util.rs     # buffers/images/mémoire/barrières Vulkan
├── shaders/
│   ├── rt_common.glsl     # UBO, helpers, ciel procédural, matériaux murs/tours
│   ├── rt.rgen            # ray generation, sol analytique, éclairage, réflexions, AO, ombres
│   ├── hit.rchit          # matériaux par (instance custom index, geometry index)
│   ├── miss_sky.rmiss     # miss « ciel » (payload principal)
│   ├── miss_shadow.rmiss  # miss « ombre » (location 1, rayon non bloqué)
│   ├── bloom.comp         # 6 passes bloom (extraction, flous, downscale)
│   ├── post.comp          # ACES, bloom, étalonnage, vignette, grain, Catmull-Rom, aberration
│   ├── fullscreen.vert    # triangle plein écran sans vertex buffer
│   ├── fxaa.frag          # FXAA 3.11 simplifié
│   ├── cracktro.frag      # mega démo mono-écran : fond + 8 panneaux d'effets procéduraux
│   └── ui.vert / ui.frag  # texte + formes SDF + triangles pleins (Glenz)
├── assets/
│   ├── blender/generate_models.py        # génération bpy des 11 GLB
│   ├── models/*.glb                      # pacman_0..5, ghost, fruit_cherry/strawberry/orange/grapes
│   ├── audio/generate_audio.py + *.wav   # musique 16 s + 11 SFX
│   └── fonts/                            # Audiowide, Rajdhani (OFL), DejaVu Sans Mono + licences
├── scripts/benchmark.sh                  # matrice de benchmarks reproductible
└── docs/
    ├── screenshots/                      # captures PNG/JPG 1920×1080
    └── benchmarks/                       # resultats.tsv + logs bruts
```

### Flux de rendu d'une frame
1. **Simulation** : pas fixe 120 Hz (déplacement, IA, collisions, score), puis caméra lissée.
2. **UI** : construction des vertex 2D (atlas de police mis à jour si de nouveaux glyphes apparaissent).
3. **Ray tracing** (`cmdTraceRaysKHR`) : écrit `hdr[slot]` (RGBA16F, résolution interne).
4. **Bloom** : 6 dispatches compute ping-pong (demi-résolution puis quart de résolution).
5. **Post** : compute plein écran vers `ldr[slot]` (RGBA8) — upscale/SSAA Catmull-Rom, ACES, etc.
6. **Passe graphique** : FXAA puis UI dans la même render pass, vers la swapchain ou la cible hors écran.
7. **Présentation** : sémaphores par image de swapchain, fence par slot, timestamps GPU lus au prochain usage du slot.

Chaque slot de frame (2 en vol) possède ses propres UBO, buffers d'instances TLAS, TLAS, cibles HDR/bloom/LDR et jeux de descripteurs : aucune ressource interne n'est partagée entre deux frames en vol. La swapchain et les cibles sont recréées proprement au redimensionnement ; le changement de qualité à chaud recrée les cibles si le budget de pixels change. La cracktro emprunte une passe graphique dédiée (`draw_cracktro`) : un seul triangle plein écran pour `cracktro.frag`, puis le pipeline UI par-dessus, sans toucher aux cibles HDR ni au TLAS.

### Points d'implémentation notables
- **Murs par masque de voisinage** : chaque dalle du dessus de mur est rangée dans la géométrie `mask` (0..15) de son BLAS ; le shader de plus proche impact lit `gl_GeometryIndexEXT` et ne trace le liseré néon que sur les bords exposés. Les murs forment ainsi de grandes masses de verre bleu nuit entourées d'un contour néon continu, plutôt qu'un quadrillage de tuiles.
- **SBT** : `rayContributionToHitGroupIndex = 0`, `multiplierForGeometryContributionToHitGroupIndex = 0` ; toutes les géométries d'un BLAS partagent le même hit group, la géométrie est identifiée dans le shader.
- **Ombres et AO** : rayons `gl_RayFlagsTerminateOnFirstHitEXT | gl_RayFlagsSkipClosestHitShaderEXT`, payload d'ombre en location 1 ; le miss shader d'ombre écrit `occluded = 1`, un impact laisse 0. Coût réduit et pas d'invocation du closest-hit pour les rayons secondaires.
- **Normales sans attributs** : `gl_HitTriangleVertexPositionsEXT` fournit les 3 sommets du triangle ; les normales sont géométriques (faces, plans) ou analytiques (Pac-Man, dôme/jupe et yeux du fantôme, gommes).
- **Validation** : développement et tests fenêtrés/hors écran passés sous `VK_LAYER_KHRONOS_validation` (aucune erreur VUID sur les scénarios testés : init, rendu, resize, changement de qualité, pause, reprise, souris).

---

## 7. Pipeline d'assets

Tous les assets sont générés par des scripts versionnés, puis embarqués dans le binaire.

### Modèles 3D — Blender 5.2.2 (script `bpy`)
```bash
blender -b --python assets/blender/generate_models.py
```
- `pacman_0..5.glb` : sphère tronquée par un coin horizontal + deux joues planes (intérieur de bouche sombre), 6 ouvertures de 52° à 3°, ~1 970 sommets chacun ;
- `ghost.glb` : dôme analytique, jupe ondulée à 4 pieds, deux yeux blancs et pupilles bleues (3 matériaux → 3 géométries BLAS) ;
- `fruit_cherry.glb`, `fruit_strawberry.glb` (avec graines et calice), `fruit_orange.glb` (feuilles), `fruit_grapes.glb` (grappe + feuille) ;
- les fruits sont recentrés et normalisés à un rayon de 0,5 par le script ; les coordonnées sont construites en espace jeu (X avant, Y haut, Z latéral) puis exportées en glTF Y-up.
- **Aucun serveur MCP Blender n'était configuré dans l'environnement** : Blender a été piloté directement en mode `--background` via `bpy`, ce qui remplit la condition « assets avec MCP ou Blender ».

### Audio — Python/NumPy (`assets/audio/generate_audio.py`)
```bash
python3 assets/audio/generate_audio.py
```
Synthèse additive band-limitée (saw, square, triangle, soft), enveloppes ADSR, delays circulaires pour un bouclage sans clic, kick/snare/hats synthétiques, sidechain, filtrage doux. 16,00 s de musique + 11 SFX, 44,1 kHz 16 bits.

### Polices
- **Audiowide** (titres) et **Rajdhani** Bold/SemiBold (chiffres, textes) — Google Fonts, licence **SIL Open Font License 1.1**, fichiers `OFL-*.txt` inclus dans `assets/fonts/`.

### Décor statique
Généré en Rust dans `asset.rs` : murs (environ 2 500 triangles), 13 tours de verre et de néon, tore émissif de rayon 22,6 autour de l'arène.

---

## 8. Tests et validation

```bash
cargo test --release
# 6 tests : labyrinthe connexe, démo autopilote, game over après collisions,
#           passage de niveau, fantôme effrayé mangé puis rentré à la maison,
#           mode triche (invincibilité, super-gomme entretenue, record protégé).

cargo test --release soak_autopilot -- --ignored --nocapture
# Soak test 5 minutes simulées : l'IA de démo enchaîne les niveaux
# (ex. mesuré : 30 990 points, niveau 5, 3 morts, 3 vies restantes).
```

- Atlas de polices, HUD, menus, mini-carte, cracktro mono-écran et mode triche vérifiés en 1920×1080 hors écran ;
- Cracktro déroulée sur plus de 50 s (fades, boucles Star Wars et scrollers) sous couche de validation Khronos : aucune erreur VUID ;
- Parcours fenêtré testé sous Xvfb : clic sur **ABOUT · CRACKTRO**, F8, bouton **RETOUR**, retour au menu, clic sur **QUITTER** → code de sortie 0 ;
- Pipeline de rendu et de la cracktro vérifié avec la couche de validation Khronos (aucune erreur VUID sur les scénarios testés) ;
- Aucun test automatisé de sortie audio (dépend du serveur audio de la machine) : le jeu continue silencieusement si aucun périphérique n'est disponible.

---

## 9. Limites et pistes d'évolution

- **Pas de path tracing global multi-rebond** : le ray tracing est hybride-direct (1 rebond de réflexion, AO court, ombres dures à 1 rayon). Pas de pénombres douces, de réfraction ni d'illumination globale diffuse par rayons.
- **Pas de fallback raster** : le jeu nécessite un GPU Vulkan 1.3 avec les extensions RT et `ray_tracing_position_fetch`. Les GPU RTX 20xx+ sont la cible ; AMD RDNA2+ et Intel Arc n'ont pas été testés.
- **Performances 2080 Ti / 3090 / 4090 extrapolées**, non mesurées ici. Le rendu 8K a été validé hors écran (PNG 7680×2160) mais pas sur un écran 8K physique.
- **Audio** : musique et SFX synthétisés, volontairement stylisés « arcade » ; pas de mixage spatial ni de variations dynamiques.
- **Gameplay** : pas de mode 2 joueurs, pas de manette, pas de table de scores en ligne, pas de sauvegarde de progression (seul le meilleur score est conservé dans `~/.local/share/neon-chomp-rt/highscore.txt` et dans `highscore.txt` du dossier projet en développement).
- **Interface** en français uniquement.
- **Cracktro** : c'est une démo 2D procédurale mono-écran (shader plein écran + overlay CPU), pas une scène ray-traced ; les « vector balls », le tunnel, le rotozoomer et les sprites sont des effets analytiques, pas des maillages 3D. Le Star Wars scroller est volontairement en français et boucle toutes les 15,5 s ; le fondu global boucle toutes les 24 s.
- **Mode triche** : pas de sélecteur de niveau ni de bonus de score ; F8 bascule invincibilité + vitesse + super-gomme, et le record est gelé dès que la triche a été utilisée dans la partie.
- **Réflexions** : miroir net (rugosité très faible) ; un léger flou de rugosité par échantillonnage serait un ajout naturel.
- **Facilité de portage** : le code Vulkan est dans `renderer/mod.rs` (volontairement regroupé) ; une séparation en modules `swapchain`, `rt`, `post`, `ui` serait utile pour une contribution plus large.

---

## 10. Crédits et licence

- **Code** : MIT — voir `LICENSE`.
- **Polices** : Audiowide © Astigmatic / Brian J. Bonislawsky, Rajdhani © Indian Type Foundry — SIL OFL 1.1 (textes inclus) ; DejaVu Sans Mono © Bitstream / DejaVu (licence Bitstream Vera, fichier `LICENSE-DejaVu.txt` inclus) pour les boîtes ANSI et les cadres Unicode.
- **Musique et effets sonores** : générés par `assets/audio/generate_audio.py`, placés sous MIT avec le reste du projet.
- **Modèles 3D** : générés par `assets/blender/generate_models.py` avec Blender 5.2.2, placés sous MIT avec le reste du projet.
- **Projet fan non officiel**, sans affiliation avec Bandai Namco Entertainment. « Pac-Man » est une marque de Bandai Namco ; aucun asset, son ou code original de Bandai Namco n'est utilisé dans ce dépôt.
- **Dépendances Rust principales** : `ash`, `ash-window`, `winit`, `glam`, `bytemuck`, `gltf`, `fontdue`, `png`, `rodio`.
- **Remerciements** : Khronos Group pour Vulkan et les spécifications ray tracing, la communauté `ash` pour les bindings Rust.
