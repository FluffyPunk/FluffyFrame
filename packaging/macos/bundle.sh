#!/usr/bin/env bash
# Builds target/macos/FluffyFrame.app from release binaries, for the release
# (.github/workflows/release.yml) and by hand alike:
#
#   cargo build --release && packaging/macos/bundle.sh target/release/fluffyframe
#
# Several binaries (one per architecture) are joined into one universal app.
# The version is FLUFFYFRAME_BUILD_VERSION (the release sets it from the tag),
# else the workspace version in Cargo.toml. The app gets an ad-hoc signature.
set -euo pipefail

if [ $# -eq 0 ]; then
  echo "usage: $0 <fluffyframe binary>..." >&2
  exit 1
fi

root=$(cd "$(dirname "$0")/../.." && pwd)
version=${FLUFFYFRAME_BUILD_VERSION:-$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml")}
app=$root/target/macos/FluffyFrame.app

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/fluffyframe" "$@"

plist=$app/Contents/Info.plist
cp "$root/packaging/macos/Info.plist" "$plist"
# The short version can't carry a pre-release suffix ("1.2.0-rc1" → "1.2.0").
plutil -replace CFBundleShortVersionString -string "${version%%-*}" "$plist"
plutil -replace CFBundleVersion -string "$version" "$plist"

iconset=$(mktemp -d)/FluffyFrame.iconset
mkdir "$iconset"
# The iconset's names and their pixel sizes (the source is 256 px).
for entry in 16x16:16 16x16@2x:32 32x32:32 32x32@2x:64 128x128:128 128x128@2x:256 256x256:256; do
  size=${entry#*:}
  sips -z "$size" "$size" "$root/assets/brand/icon-256.png" --out "$iconset/icon_${entry%%:*}.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/FluffyFrame.icns"
rm -rf "$(dirname "$iconset")"
cp "$root/README.md" "$root/LICENSE" "$app/Contents/Resources/"

# Apple silicon runs only signed code; an ad-hoc signature also keeps
# macOS' Screen Recording grant tied to the app.
codesign --force --deep --sign - "$app"
echo "$app"
