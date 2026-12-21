#!/usr/bin/env bash
# Builds the Linux release on Linux (or WSL) into dist/:
#   GemCraft-<build>-linux-x86_64.tar.gz  portable folder, settings stay beside the program
#   gemcraft_<build>_amd64.deb            installs to /opt/gemcraft with a menu entry
# Needs Rust, pkg-config and the GTK 3, X11, Wayland and xkbcommon headers:
#   sudo apt install build-essential pkg-config libgtk-3-dev libx11-dev libxkbcommon-dev libwayland-dev
# Like package.ps1, it never overwrites an existing build: bump BUILD in src/app.rs.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)
build=$(sed -n 's/^pub const BUILD: &str = "\([^"]*\)";/\1/p' src/app.rs)
[ -n "$build" ] || { echo "Cannot read BUILD from src/app.rs" >&2; exit 1; }
deb_version=${build/-/\~}
tar_name="GemCraft-$build-linux-x86_64"
deb_name="gemcraft_${deb_version}_amd64.deb"
dist="${DIST_DIR:-$root/dist}"
for existing in "$dist/$tar_name.tar.gz" "$dist/$deb_name"; do
    [ ! -e "$existing" ] || { echo "$existing already exists; bump BUILD in src/app.rs" >&2; exit 1; }
done

if [ "${SKIP_BUILD:-}" != 1 ]; then
    cargo test --locked --offline
    cargo clippy --locked --offline --all-targets -- -D warnings
    cargo build --release --locked --offline
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

examples=(
    "assets/examples/Meetpoint Demo.gemcraft"
    "assets/examples/Manual Square.gemcraft"
    "assets/examples/Girdle Phase Mismatch.gemcraft"
    "assets/examples/Optimizer Demo.gemcraft"
    "assets/examples/Round Brilliant Highlite.gemcraft"
    "assets/examples/Studio light map.png"
    "assets/examples/Example lighting.json"
)
docs=(MATERIAL_PRESETS.md M3_OPTICAL_PREVIEW.md M4_EXPORTS.md M4_PDF_PRINTING.md M3_CUTTING_ASSISTANT.md
      M3_SIZE_YIELD.md M3_MANUAL_OPTIMIZER.md M3_TILT_PERFORMANCE.md M3_LIGHT_PATH_VIEWER.md M4_OUTPUTS.md
      M4_DATAVUE.md M4_ASSETS.md M4_HIDDEN_TOOLS.md OFFLINE_HELP.md
      AUTO_OPTIMIZER.md DISPERSION_RENDERING.md SHARED_MATERIAL.md UI_TERMS.md
      M5_PROPORTION_EDITING.md DESIGN_LIBRARY_AND_MCP.md RELEASE_SECURITY.md BENCH_COMPANION.md INSTALLING.md)

# Program folder shared by both packages.
fill() {
    local dir=$1
    mkdir -p "$dir/Examples/DataVue Synthetic" "$dir/docs"
    install -m 755 target/release/gemcraft "$dir/gemcraft"
    install -m 755 target/release/gemcraft-mcp "$dir/gemcraft-mcp"
    install -m 644 README.md "$dir/README.md"
    install -m 644 LICENSE.md "$dir/LICENSE.md"
    for f in "${examples[@]}"; do install -m 644 "$f" "$dir/Examples/"; done
    install -m 644 tests/fixtures/interchange/off_tooth.asc "$dir/Examples/Off-tooth Gear Review.asc"
    for f in DLIST.DBF GASC0101.STO README.md; do
        install -m 644 "tests/fixtures/datavue/$f" "$dir/Examples/DataVue Synthetic/"
    done
    for f in "${docs[@]}"; do install -m 644 "docs/$f" "$dir/docs/"; done
    cargo metadata --locked --offline --filter-platform x86_64-unknown-linux-gnu --format-version 1 |
        python3 "$root/scripts/notices.py" > "$dir/THIRD_PARTY_NOTICES.txt"
}

mkdir -p "$dist"

# Portable tarball.
portable="$work/$tar_name"
fill "$portable"
mkdir -p "$portable/portable-data"
printf '%s\n' "GemCraft keeps its settings in this folder while it exists, so the whole GemCraft folder can be moved." \
    "Delete this folder to keep settings in ~/.local/share/gemcraft instead (the same place the .deb uses)." \
    > "$portable/portable-data/README.txt"
install -m 644 assets/icon/gemcraft-256.png "$portable/gemcraft.png"
tar -C "$work" --owner=0 --group=0 -czf "$dist/$tar_name.tar.gz" "$tar_name"

# Debian package.
pkg="$work/deb"
fill "$pkg/opt/gemcraft"
mkdir -p "$pkg/usr/bin" "$pkg/usr/share/applications" "$pkg/usr/share/mime/packages" "$pkg/DEBIAN"
ln -s /opt/gemcraft/gemcraft "$pkg/usr/bin/gemcraft"
ln -s /opt/gemcraft/gemcraft-mcp "$pkg/usr/bin/gemcraft-mcp"
for size in 256 512; do
    install -Dm 644 "assets/icon/gemcraft-$size.png" "$pkg/usr/share/icons/hicolor/${size}x${size}/apps/gemcraft.png"
done
cat > "$pkg/usr/share/applications/gemcraft.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=GemCraft
GenericName=Gemstone faceting designer
Comment=Design, render and cut faceted gemstones
Exec=gemcraft %f
Icon=gemcraft
Terminal=false
Categories=Graphics;3DGraphics;Engineering;
MimeType=application/x-gemcraft;
EOF
cat > "$pkg/usr/share/mime/packages/gemcraft.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-gemcraft">
    <comment>GemCraft design</comment>
    <glob pattern="*.gemcraft"/>
  </mime-type>
</mime-info>
EOF
size_kb=$(du -sk "$pkg" | cut -f1)
cat > "$pkg/DEBIAN/control" <<EOF
Package: gemcraft
Version: $deb_version
Architecture: amd64
Maintainer: GemCraft <gemcraft@localhost>
Installed-Size: $size_kb
Depends: libc6 (>= 2.35), libgtk-3-0, libxkbcommon0
Recommends: libvulkan1, mesa-vulkan-drivers, libxkbcommon-x11-0
Section: graphics
Priority: optional
Description: Gemstone faceting workspace
 Design faceted gemstones, preview them with physically based rendering,
 optimize angles for brightness, and follow a step-by-step cutting
 assistant, optionally on a phone or tablet at the faceting machine.
EOF
cat > "$pkg/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
command -v update-mime-database >/dev/null && update-mime-database /usr/share/mime || true
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q /usr/share/icons/hicolor || true
EOF
cp "$pkg/DEBIAN/postinst" "$pkg/DEBIAN/postrm"
chmod 755 "$pkg/DEBIAN/postinst" "$pkg/DEBIAN/postrm"
dpkg-deb --root-owner-group --build "$pkg" "$dist/$deb_name" >/dev/null

sha256sum "$dist/$tar_name.tar.gz" "$dist/$deb_name"
ls -l "$dist/$tar_name.tar.gz" "$dist/$deb_name"
