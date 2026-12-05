#!/bin/zsh
# Release pipeline: build, sign and notarize on this Mac, then publish to GitHub Releases.
# No signing secrets are stored on GitHub.
#
#   scripts/release.sh build <version>
#       Sets the version in Cargo.toml, runs the tests, and builds a Developer ID signed,
#       notarized and stapled target/Rimble-Launcher.dmg.
#
#   scripts/release.sh publish <version>
#       Commits the version bump, tags v<version>, pushes, and creates the GitHub release
#       with the dmg and .github/release-notes.md.
#
# Environment:
#   CODESIGN_IDENTITY        codesign identity (default "Developer ID Application")
#   NOTARY_KEYCHAIN_PROFILE  notarytool keychain profile (default "rimble-notary"), created once:
#                            xcrun notarytool store-credentials rimble-notary --apple-id <id> --team-id <team>
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="hidemikimura/rimble-launcher"
APP_NAME="Rimble Launcher"
DMG="target/Rimble-Launcher.dmg"

usage() { echo "usage: $0 build|publish <version>" >&2; exit 2; }
(( $# == 2 )) || usage
COMMAND="$1"
VERSION="$2"
[[ "$VERSION" =~ '^[0-9]+\.[0-9]+\.[0-9]+$' ]] || { echo "version must be x.y.z" >&2; exit 2; }

current_version() { sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1; }

build() {
    # Only the package's own version line (the first one).
    sed -i '' "1,/^version = /s/^version = \".*\"/version = \"$VERSION\"/" Cargo.toml
    cargo test --quiet
    CODESIGN_IDENTITY="${CODESIGN_IDENTITY:-Developer ID Application}" \
    NOTARY_KEYCHAIN_PROFILE="${NOTARY_KEYCHAIN_PROFILE:-rimble-notary}" \
    REQUIRE_NOTARIZATION=1 \
        scripts/make_dmg.sh
    ls -lh "$DMG"
}

publish() {
    [[ "$(current_version)" == "$VERSION" ]] || { echo "Cargo.toml is not $VERSION: run '$0 build $VERSION' first" >&2; exit 1; }
    [[ -f "$DMG" ]] || { echo "missing $DMG: run '$0 build $VERSION' first" >&2; exit 1; }
    xcrun stapler validate "$DMG" >/dev/null || { echo "$DMG is not notarized" >&2; exit 1; }
    if [[ -n "$(git status --porcelain -- Cargo.toml Cargo.lock)" ]]; then
        git add Cargo.toml Cargo.lock
        git commit -m "chore: release v$VERSION"
    fi
    git tag -a "v$VERSION" -m "$APP_NAME $VERSION"
    git push origin HEAD "v$VERSION"
    gh release create "v$VERSION" "$DMG" --repo "$REPO" --title "$APP_NAME $VERSION" \
        --notes-file .github/release-notes.md
}

case "$COMMAND" in
    build) build ;;
    publish) publish ;;
    *) usage ;;
esac
