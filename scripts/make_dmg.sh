#!/bin/zsh
# Builds target/Rimble-Launcher.dmg (drag-to-Applications disk image).
# Usage: scripts/make_dmg.sh
set -euo pipefail

cd "$(dirname "$0")/.."
APP_NAME="Rimble Launcher"
DMG="target/Rimble-Launcher.dmg"
STAGING="target/dmg-staging"

scripts/bundle.sh

rm -rf "$STAGING" "$DMG"
mkdir -p "$STAGING"
cp -R "target/bundle/${APP_NAME}.app" "$STAGING/"
ln -s /Applications "$STAGING/Applications"

hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGING" -ov -format UDZO "$DMG"
rm -rf "$STAGING"
echo "Built: $DMG"
