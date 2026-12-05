#!/bin/zsh
# Builds target/Rimble-Launcher.dmg (drag-to-Applications disk image).
# Usage: scripts/make_dmg.sh
#
# Environment (all optional; without them the image is ad-hoc signed only):
#   CODESIGN_IDENTITY        Developer ID identity used for the app and the dmg
#   NOTARY_KEYCHAIN_PROFILE  notarytool profile saved once with
#                            `xcrun notarytool store-credentials <name> ...`
#   REQUIRE_NOTARIZATION=1   fail instead of producing an un-notarized image
set -euo pipefail

cd "$(dirname "$0")/.."
APP_NAME="Rimble Launcher"
APP="target/bundle/${APP_NAME}.app"
DMG="target/Rimble-Launcher.dmg"
STAGING="target/dmg-staging"

# Submits $1 (.app or .dmg) to Apple, waits for the verdict and staples the ticket.
notarize() {
    local target="$1" submit="$1" work=""
    if [[ -d "$target" ]]; then
        work=$(mktemp -d)
        submit="$work/$(basename "$target" .app).zip"
        ditto -c -k --keepParent "$target" "$submit"
    fi
    echo "Notarizing $(basename "$target")…"
    local result verdict id
    result=$(xcrun notarytool submit "$submit" --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" \
        --wait --output-format json)
    [[ -n "$work" ]] && rm -rf "$work"
    verdict=$(print -r -- "$result" | plutil -extract status raw -o - -)
    if [[ "$verdict" != "Accepted" ]]; then
        echo "error: notarization of $target finished with status: $verdict" >&2
        id=$(print -r -- "$result" | plutil -extract id raw -o - -)
        xcrun notarytool log "$id" --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" >&2 || true
        exit 1
    fi
    xcrun stapler staple "$target"
    xcrun stapler validate "$target"
}

should_notarize() {
    [[ -n "${CODESIGN_IDENTITY:-}" && -n "${NOTARY_KEYCHAIN_PROFILE:-}" ]]
}

if [[ "${REQUIRE_NOTARIZATION:-}" == "1" ]] && ! should_notarize; then
    echo "error: notarization requires CODESIGN_IDENTITY and NOTARY_KEYCHAIN_PROFILE" >&2
    exit 1
fi

scripts/bundle.sh
# Staple the app itself too, so it opens offline even after being copied out of the dmg.
should_notarize && notarize "$APP"

rm -rf "$STAGING" "$DMG"
mkdir -p "$STAGING"
cp -R "$APP" "$STAGING/"
ln -s /Applications "$STAGING/Applications"
hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGING" -ov -format UDZO "$DMG"
rm -rf "$STAGING"

if [[ -n "${CODESIGN_IDENTITY:-}" ]]; then
    codesign --force --timestamp --sign "$CODESIGN_IDENTITY" "$DMG"
fi
if should_notarize; then
    notarize "$DMG"
    spctl --assess --type open --context context:primary-signature --verbose=1 "$DMG"
else
    echo "Not notarized (set CODESIGN_IDENTITY and NOTARY_KEYCHAIN_PROFILE to notarize)"
fi
echo "Built: $DMG"
