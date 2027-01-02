#!/bin/bash
# Builds target/macos/plingdraw.app and a zip of it, for Intel and Apple processors. Runs on macOS.
#
# Needs both Rust targets, and the file that packaging/licenses.sh writes for aarch64-apple-darwin:
#   packaging/macos/build-app.sh third-party-licenses.txt
#
# Without these variables the signature is only enough to run it on this Mac. On others the user has
# to allow it in System Settings. Both need a paid Apple developer account:
#   CODESIGN_IDENTITY  such as "Developer ID Application: Name (TEAM)"
#   NOTARY_PROFILE     made with: xcrun notarytool store-credentials
#
# plingdraw.icns has pictures of packaging/plingdraw.svg at 32 to 1024 pixels.
set -euo pipefail
licenses=$(cd "$(dirname "${1:?usage: build-app.sh LICENSES}")" && pwd)/$(basename "$1")
cd "$(dirname "$0")/../.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/macos/plingdraw.app
zip=target/macos/plingdraw-$version.zip
export MACOSX_DEPLOYMENT_TARGET=11.0

programs=()
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --locked --target "$target"
    programs+=("target/$target/release/plingdraw")
done

rm -rf "$app" "$zip"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "${programs[@]}" -output "$app/Contents/MacOS/plingdraw"
# Only numbers are allowed there, so 0.1.0-rc.1 is 0.1.0.
sed "s/VERSION/${version%%-*}/" packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp packaging/macos/plingdraw.icns LICENSE NOTICE "$app/Contents/Resources"
cp "$licenses" "$app/Contents/Resources/third-party-licenses.txt"

if [[ -n ${CODESIGN_IDENTITY:-} ]]; then
    codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$app"
else
    codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "$zip"

if [[ -n ${NOTARY_PROFILE:-} ]]; then
    xcrun notarytool submit "$zip" --keychain-profile "$NOTARY_PROFILE" --wait
    # So that it can be checked without a network.
    xcrun stapler staple "$app"
    rm "$zip"
    ditto -c -k --keepParent "$app" "$zip"
fi
