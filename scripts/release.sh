#!/bin/zsh
# Release pipeline: build, sign and notarize on this Mac, then publish to GitHub Releases.
# No signing secrets are stored on GitHub.
#
#   scripts/release.sh build <version>
#       Sets the version in Cargo.toml, runs the tests, and builds into target/:
#         Rimble-Launcher.dmg               first-time install (signed, notarized, stapled)
#         Rimble-Launcher-macos-arm64.zip   the same app, for in-app updates
#         latest.json                       update manifest the app reads from the latest release
#
#   scripts/release.sh publish <version>
#       Commits the version bump, tags v<version>, pushes, and creates the GitHub release
#       with those three files and .github/release-notes.md.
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
APP="target/bundle/${APP_NAME}.app"
ZIP="target/Rimble-Launcher-macos-arm64.zip"
MANIFEST="target/latest.json"
MIN_MACOS="26.0"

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
    rm -f "$ZIP" "$MANIFEST"
    ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"
    write_manifest > "$MANIFEST"
    ls -lh "$DMG" "$ZIP" "$MANIFEST"
}

write_manifest() {
    local base="https://github.com/$REPO/releases/download/v$VERSION"
    python3 - "$VERSION" "$ZIP" "$base" "$MIN_MACOS" "$REPO" <<'PY'
import datetime, hashlib, json, os, sys
version, zip_path, base, min_macos, repo = sys.argv[1:6]
digest = hashlib.sha256(open(zip_path, "rb").read()).hexdigest()
print(json.dumps({
    "version": version,
    "published_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "notes_url": f"https://github.com/{repo}/releases/tag/v{version}",
    "minimum_system_version": min_macos,
    "macos_arm64": {
        "zip_url": f"{base}/{os.path.basename(zip_path)}",
        "zip_sha256": digest,
        "zip_size": os.path.getsize(zip_path),
        "dmg_url": f"{base}/Rimble-Launcher.dmg",
    },
}, ensure_ascii=False, indent=2))
PY
}

publish() {
    [[ "$(current_version)" == "$VERSION" ]] || { echo "Cargo.toml is not $VERSION: run '$0 build $VERSION' first" >&2; exit 1; }
    for f in "$DMG" "$ZIP" "$MANIFEST"; do
        [[ -f "$f" ]] || { echo "missing $f: run '$0 build $VERSION' first" >&2; exit 1; }
    done
    grep -q "\"version\": \"$VERSION\"" "$MANIFEST" || { echo "$MANIFEST is not for $VERSION" >&2; exit 1; }
    xcrun stapler validate "$DMG" >/dev/null || { echo "$DMG is not notarized" >&2; exit 1; }
    if [[ -n "$(git status --porcelain -- Cargo.toml Cargo.lock)" ]]; then
        git add Cargo.toml Cargo.lock
        git commit -m "chore: release v$VERSION"
    fi
    git tag -a "v$VERSION" -m "$APP_NAME $VERSION"
    git push origin HEAD "v$VERSION"
    gh release create "v$VERSION" "$DMG" "$ZIP" "$MANIFEST" --repo "$REPO" --title "$APP_NAME $VERSION" \
        --notes-file .github/release-notes.md
}

case "$COMMAND" in
    build) build ;;
    publish) publish ;;
    *) usage ;;
esac
