#!/usr/bin/env bash
# Builds the macOS release on a Mac into dist/GemCraft-<build>-macos.dmg:
# one universal GemCraft.app (Apple silicon and Intel) to drag to Applications.
#
# One-time setup on the Mac:
#   xcode-select --install                       # compilers, codesign, hdiutil, iconutil
#   curl https://sh.rustup.rs -sSf | sh          # Rust
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
# Then, from the project folder:
#   bash scripts/package-macos.sh
#
# The app is ad-hoc signed, not notarized: on first launch, right-click
# GemCraft in Applications and choose Open. With an Apple Developer ID set
# SIGN_IDENTITY="Developer ID Application: ..." (and notarize the .dmg with
# xcrun notarytool) to remove that step.
# Like package.ps1, it never overwrites an existing build: bump BUILD in src/app.rs.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)
build=$(sed -n 's/^pub const BUILD: &str = "\([^"]*\)";/\1/p' src/app.rs)
[ -n "$build" ] || { echo "Cannot read BUILD from src/app.rs" >&2; exit 1; }
short_version=$(echo "$build" | sed -E 's/^([0-9]+\.[0-9]+\.[0-9]+).*/\1/')
dmg_name="GemCraft-$build-macos.dmg"
dist="${DIST_DIR:-$root/dist}"
[ ! -e "$dist/$dmg_name" ] || { echo "$dist/$dmg_name already exists; bump BUILD in src/app.rs" >&2; exit 1; }

targets=(aarch64-apple-darwin x86_64-apple-darwin)
if [ "${SKIP_BUILD:-}" != 1 ]; then
    cargo test --locked
    cargo clippy --locked --all-targets -- -D warnings
    for target in "${targets[@]}"; do
        MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release --locked --target "$target"
    done
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/GemCraft.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/Examples/DataVue Synthetic" "$app/Contents/Resources/docs"
for bin in gemcraft gemcraft-mcp; do
    lipo -create -output "$app/Contents/MacOS/$bin" \
        "target/aarch64-apple-darwin/release/$bin" "target/x86_64-apple-darwin/release/$bin"
done
mv "$app/Contents/MacOS/gemcraft" "$app/Contents/MacOS/GemCraft"

resources="$app/Contents/Resources"
for f in "Meetpoint Demo.gemcraft" "Manual Square.gemcraft" "Girdle Phase Mismatch.gemcraft" \
         "Optimizer Demo.gemcraft" "Round Brilliant Highlite.gemcraft" "Studio light map.png" "Example lighting.json"; do
    cp "assets/examples/$f" "$resources/Examples/"
done
cp tests/fixtures/interchange/off_tooth.asc "$resources/Examples/Off-tooth Gear Review.asc"
for f in DLIST.DBF GASC0101.STO README.md; do cp "tests/fixtures/datavue/$f" "$resources/Examples/DataVue Synthetic/"; done
for f in MATERIAL_PRESETS.md M3_OPTICAL_PREVIEW.md M4_EXPORTS.md M4_PDF_PRINTING.md M3_CUTTING_ASSISTANT.md \
         M3_SIZE_YIELD.md M3_MANUAL_OPTIMIZER.md M3_TILT_PERFORMANCE.md M3_LIGHT_PATH_VIEWER.md M4_OUTPUTS.md \
         M4_DATAVUE.md M4_ASSETS.md M4_HIDDEN_TOOLS.md OFFLINE_HELP.md \
         AUTO_OPTIMIZER.md DISPERSION_RENDERING.md SHARED_MATERIAL.md UI_TERMS.md \
         M5_PROPORTION_EDITING.md DESIGN_LIBRARY_AND_MCP.md RELEASE_SECURITY.md BENCH_COMPANION.md INSTALLING.md; do
    cp "docs/$f" "$resources/docs/"
done
cp README.md LICENSE.md "$resources/"
cargo metadata --locked --filter-platform aarch64-apple-darwin --format-version 1 |
    python3 scripts/notices.py > "$resources/THIRD_PARTY_NOTICES.txt"

# Icon from the 1024 px master.
iconset="$work/GemCraft.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    sips -z $size $size assets/icon/gemcraft-1024.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) assets/icon/gemcraft-1024.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$resources/GemCraft.icns"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>GemCraft</string>
    <key>CFBundleDisplayName</key><string>GemCraft</string>
    <key>CFBundleIdentifier</key><string>app.gemcraft.GemCraft</string>
    <key>CFBundleExecutable</key><string>GemCraft</string>
    <key>CFBundleIconFile</key><string>GemCraft</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$short_version</string>
    <key>CFBundleVersion</key><string>$build</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSLocalNetworkUsageDescription</key>
    <string>GemCraft shares the Cutting Assistant with your phone or tablet on this network when you turn on Phone / tablet.</string>
</dict>
</plist>
EOF

codesign --force --deep --options runtime --sign "${SIGN_IDENTITY:--}" "$app"
codesign --verify --deep --strict "$app"

stage="$work/dmg"
mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
mkdir -p "$dist"
hdiutil create -volname "GemCraft $build" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dist/$dmg_name" >/dev/null
shasum -a 256 "$dist/$dmg_name"
ls -l "$dist/$dmg_name"
