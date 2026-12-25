# NEON CHOMP RT — binaires 0.1.0

| Fichier | Plateforme | Taille |
|---|---|---|
| `NEON_CHOMP_RT-0.1.0-x86_64.AppImage` | Linux x86_64 (AppImage) | 7,2 Mo |
| `NEON_CHOMP_RT-0.1.0-windows-x86_64.exe` | Windows 10/11 x86_64 | 9,9 Mo |
| `SHA256SUMS` | Empreintes SHA-256 | — |

## Linux — AppImage

```bash
chmod +x NEON_CHOMP_RT-0.1.0-x86_64.AppImage
./NEON_CHOMP_RT-0.1.0-x86_64.AppImage
```

- Aucune installation : le binaire, les shaders SPIR-V, les modèles GLB, les polices et l'audio sont embarqués.
- L'icône et le fichier `.desktop` sont intégrés (intégration possible via AppImageLauncher ou en extrayant l'AppImage).
- **Prérequis** : GPU Vulkan 1.3 avec `VK_KHR_ray_tracing_pipeline` et `VK_KHR_ray_tracing_position_fetch` (NVIDIA RTX 20xx+), pilote Vulkan à jour ; X11 ou Wayland ; `libasound.so.2` pour le son (optionnel, le jeu reste muet sans périphérique audio). Construit sur Manjaro avec glibc 2.44 : pour une distribution plus ancienne, recompiler depuis les sources.
- Options utiles : `--fullscreen`, `--no-vsync`, `--quality ultra`, `--about`, `--start --cheat`, `--headless --help`.

## Windows — exécutable autonome

Double-cliquer sur `NEON_CHOMP_RT-0.1.0-windows-x86_64.exe` (une console s'ouvre, le jeu démarre dans sa fenêtre).

- **Prérequis** : Windows 10/11 64 bits, GPU NVIDIA RTX 20xx+ avec pilote Vulkan récent (le pilote fournit `vulkan-1.dll`). CRT statique : aucune DLL Visual C++ supplémentaire n'est requise.
- Compilé avec `cargo xwin` (cible `x86_64-pc-windows-msvc`, CRT statique, icône intégrée).
- Testé sous Wine 11.19 sur la machine de build (rendu Vulkan ray tracing validé, y compris la cracktro) ; pas testé sur un Windows physique.

## Vérifications effectuées

- **AppImage** : exécutée directement (FUSE) en mode headless 1280×720, 20 frames, rendu Vulkan RT OK (~980 ips GPU).
- **Windows exe** : exécuté sous Wine 11.19 en headless (640×360 et 960×540), rendu RT + cracktro OK, code de sortie 0.
- Sommes SHA-256 à vérifier avec `sha256sum -c SHA256SUMS` depuis ce dossier.

## Contenu du projet

Le code source, les shaders, les scripts Blender/NumPy, les benchmarks et la documentation complète sont dans le dossier parent : `../README.md`.
