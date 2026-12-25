#!/usr/bin/env bash
# Construit les binaires distribuables dans releases/ :
#   - NEON_CHOMP_RT-<version>-x86_64.AppImage        (Linux, appimagetool)
#   - NEON_CHOMP_RT-<version>-windows-x86_64.exe     (Windows MSVC, CRT statique, icône)
#
# Prérequis : Rust + cible x86_64-pc-windows-msvc, cargo-xwin, llvm-rc, clang/lld-link,
#              glslangValidator, python3 + Pillow, mksquashfs, curl, FUSE ou droit d'extraire.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="0.1.0"
cd "$ROOT"
mkdir -p releases target/appimage

echo "==> Icône"
python3 scripts/generate_icon.py

echo "==> Build Linux (release)"
cargo build --release
LINUX_BIN="$ROOT/target/release/neon-chomp-rt"

echo "==> Build Windows (x86_64-pc-windows-msvc, CRT statique, icône intégrée)"
RUSTFLAGS="-C target-feature=+crt-static" cargo xwin build --release --target x86_64-pc-windows-msvc
WIN_BIN="$ROOT/target/x86_64-pc-windows-msvc/release/neon-chomp-rt.exe"

echo "==> AppDir"
APPDIR="$ROOT/target/appimage/NeonChompRT.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/512x512/apps" "$APPDIR/usr/share/metainfo"
cp "$LINUX_BIN" "$APPDIR/usr/bin/neon-chomp-rt"
cp assets/icon.png "$APPDIR/neon-chomp-rt.png"
cp assets/icon.png "$APPDIR/usr/share/icons/hicolor/512x512/apps/neon-chomp-rt.png"
cat > "$APPDIR/neon-chomp-rt.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=NEON CHOMP RT
Comment=Pac-Man 3D en Rust avec ray tracing matériel Vulkan, cracktro et mode triche
Exec=neon-chomp-rt
Icon=neon-chomp-rt
Terminal=false
Categories=Game;ArcadeGame;
Keywords=pacman;arcade;raytracing;vulkan;rust;demoscene;
StartupNotify=true
StartupWMClass=neon-chomp-rt
EOF
cp "$APPDIR/neon-chomp-rt.desktop" "$APPDIR/usr/share/applications/neon-chomp-rt.desktop"
cat > "$APPDIR/usr/share/metainfo/neon-chomp-rt.appdata.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>neon-chomp-rt.desktop</id>
  <name>NEON CHOMP RT</name>
  <summary>Pac-Man 3D en Rust avec ray tracing matériel Vulkan</summary>
  <metadata_license>MIT</metadata_license>
  <project_license>MIT</project_license>
  <description><p>NEON CHOMP RT est un Pac-Man 3D en Rust rendu par ray tracing matériel Vulkan : labyrinthe 28x31, quatre fantômes à IA classique, fruits bonus, combos, niveaux, deux caméras, mini-carte, cracktro demoscene « ABOUT » et mode triche F8.</p></description>
  <launchable type="desktop-id">neon-chomp-rt.desktop</launchable>
  <provides><binary>neon-chomp-rt</binary></provides>
  <categories><category>Game</category><category>ArcadeGame</category></categories>
</component>
EOF
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/neon-chomp-rt" "$@"
EOF
chmod +x "$APPDIR/AppRun" "$APPDIR/usr/bin/neon-chomp-rt"

echo "==> appimagetool"
TOOL_DIR="$ROOT/target/appimage/appimagetool"
if [ ! -x "$TOOL_DIR/squashfs-root/AppRun" ]; then
  rm -rf "$TOOL_DIR"; mkdir -p "$TOOL_DIR"
  curl -sfL -o "$TOOL_DIR/appimagetool.AppImage" \
    https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
  chmod +x "$TOOL_DIR/appimagetool.AppImage"
  (cd "$TOOL_DIR" && ./appimagetool.AppImage --appimage-extract >/dev/null)
fi

echo "==> AppImage"
export ARCH=x86_64 VERSION="$VERSION"
"$TOOL_DIR/squashfs-root/AppRun" --no-appstream "$APPDIR" \
  "$ROOT/releases/NEON_CHOMP_RT-${VERSION}-x86_64.AppImage"

echo "==> Copie de l'exécutable Windows"
cp "$WIN_BIN" "$ROOT/releases/NEON_CHOMP_RT-${VERSION}-windows-x86_64.exe"

echo "==> Sommes SHA-256"
(cd "$ROOT/releases" && sha256sum \
  "NEON_CHOMP_RT-${VERSION}-x86_64.AppImage" \
  "NEON_CHOMP_RT-${VERSION}-windows-x86_64.exe" > SHA256SUMS)

echo "==> Terminé"
ls -lh "$ROOT/releases"
