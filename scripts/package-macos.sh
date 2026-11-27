#!/usr/bin/env bash
# Build rlab.app and a .dmg on macOS:  scripts/package-macos.sh [version]
# The app holds rlab-studio and the rlab CLI side by side, as the studio expects.
# It is not signed or notarized; see README for opening it the first time.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/rlab-studio/Cargo.toml" | head -1)}"
arch="$(uname -m)"
out="$repo/dist"
app="$out/rlab.app"

cd "$repo"
cargo build --release --locked -p rlab-cli -p rlab-studio

rm -rf "$app" "$out/dmg"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/rlab-studio target/release/rlab "$app/Contents/MacOS/"
sed "s/__VERSION__/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"

# The app icon: an .iconset of every size macOS asks for, turned into .icns.
iconset="$out/rlab.iconset"
rm -rf "$iconset" && mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    cp "assets/brand/rlab-$size.png" "$iconset/icon_${size}x${size}.png"
    cp "assets/brand/rlab-$((size * 2)).png" "$iconset/icon_${size}x${size}@2x.png"
done
iconutil --convert icns "$iconset" --output "$app/Contents/Resources/rlab.icns"
rm -rf "$iconset"

# The disk image: the app and a shortcut to /Applications to drag it onto.
mkdir -p "$out/dmg"
cp -R "$app" "$out/dmg/"
ln -s /Applications "$out/dmg/Applications"
dmg="$out/rlab-$version-macos-$arch.dmg"
rm -f "$dmg"
hdiutil create -volname "rlab $version" -srcfolder "$out/dmg" -ov -format UDZO "$dmg"
rm -rf "$out/dmg"
echo "$dmg"
