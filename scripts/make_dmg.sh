#!/bin/zsh
# Builds target/Rimble-Launcher.dmg (drag-to-Applications disk image).
# Usage: scripts/make_dmg.sh
#
# Environment (all optional; without them the image is ad-hoc signed only):
#   CODESIGN_IDENTITY        Developer ID identity used for the app and the dmg
#   NOTARY_KEYCHAIN_PROFILE  notarytool profile (xcrun notarytool store-credentials), or
#   NOTARY_API_KEY_PATH + NOTARY_API_KEY_ID + NOTARY_API_ISSUER  App Store Connect API key
#   REQUIRE_NOTARIZATION=1   fail instead of shipping an un-notarized image
set -euo pipefail

cd "$(dirname "$0")/.."
APP_NAME="Rimble Launcher"
DMG="target/Rimble-Launcher.dmg"
STAGING="target/dmg-staging"

notarize() {
    local -a args=()
    if [[ -n "${NOTARY_KEYCHAIN_PROFILE:-}" ]]; then
        args=(--keychain-profile "$NOTARY_KEYCHAIN_PROFILE")
    elif [[ -n "${NOTARY_API_KEY_PATH:-}" && -n "${NOTARY_API_KEY_ID:-}" && -n "${NOTARY_API_ISSUER:-}" ]]; then
        args=(--key "$NOTARY_API_KEY_PATH" --key-id "$NOTARY_API_KEY_ID" --issuer "$NOTARY_API_ISSUER")
    fi
    if (( ${#args} == 0 )); then
        if [[ "${REQUIRE_NOTARIZATION:-}" == "1" ]]; then
            echo "error: notarization required but no notarytool credentials are set" >&2
            exit 1
        fi
        echo "Skipping notarization (no notarytool credentials)"
        return
    fi
    echo "Submitting $DMG for notarization…"
    local result status
    result=$(xcrun notarytool submit "$DMG" "${args[@]}" --wait --output-format json)
    status=$(print -r -- "$result" | plutil -extract status raw -o - -)
    if [[ "$status" != "Accepted" ]]; then
        echo "error: notarization finished with status: $status" >&2
        local id=$(print -r -- "$result" | plutil -extract id raw -o - -)
        xcrun notarytool log "$id" "${args[@]}" >&2 || true
        exit 1
    fi
    xcrun stapler staple "$DMG"
    xcrun stapler validate "$DMG"
}

if [[ "${REQUIRE_NOTARIZATION:-}" == "1" && -z "${CODESIGN_IDENTITY:-}" ]]; then
    echo "error: notarization required but CODESIGN_IDENTITY is not set" >&2
    exit 1
fi

scripts/bundle.sh

rm -rf "$STAGING" "$DMG"
mkdir -p "$STAGING"
cp -R "target/bundle/${APP_NAME}.app" "$STAGING/"
ln -s /Applications "$STAGING/Applications"

hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGING" -ov -format UDZO "$DMG"
rm -rf "$STAGING"

if [[ -n "${CODESIGN_IDENTITY:-}" ]]; then
    codesign --force --timestamp --sign "$CODESIGN_IDENTITY" "$DMG"
    notarize
fi
echo "Built: $DMG"
