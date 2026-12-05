#!/bin/zsh
# Builds "Rimble Launcher.app" (release, Apple Silicon) into target/bundle/.
# Usage: scripts/bundle.sh [--install]   (--install copies it to ~/Applications)
#
# Signing: ad-hoc by default. Set CODESIGN_IDENTITY (e.g. "Developer ID Application")
# to sign for distribution with the hardened runtime and a secure timestamp.
set -euo pipefail

cd "$(dirname "$0")/.."
APP_NAME="Rimble Launcher"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BUNDLE="target/bundle/${APP_NAME}.app"

cargo build --release --target aarch64-apple-darwin

rm -rf "$BUNDLE"
mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Resources"
cp target/aarch64-apple-darwin/release/rimble-launcher "$BUNDLE/Contents/MacOS/"
sed "s/__VERSION__/${VERSION}/g" resources/Info.plist > "$BUNDLE/Contents/Info.plist"
cp resources/AppIcon.icns "$BUNDLE/Contents/Resources/"
SIGN_IDENTITY="${CODESIGN_IDENTITY:--}"
if [[ "$SIGN_IDENTITY" == "-" ]]; then
    codesign --force --sign - --identifier app.rimble.launcher "$BUNDLE"
else
    codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" \
        --identifier app.rimble.launcher "$BUNDLE"
    codesign --verify --strict --verbose=2 "$BUNDLE"
fi

echo "Built: $BUNDLE"

if [[ "${1:-}" == "--install" ]]; then
    mkdir -p "$HOME/Applications"
    rm -rf "$HOME/Applications/${APP_NAME}.app"
    cp -R "$BUNDLE" "$HOME/Applications/"
    echo "Installed: $HOME/Applications/${APP_NAME}.app"
fi
