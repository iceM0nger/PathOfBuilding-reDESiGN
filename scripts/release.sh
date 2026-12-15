#!/usr/bin/env bash
# Makes a release: scripts/release.sh 0.2.0
#
#   1. app/Cargo.toml (and Cargo.lock) get the new version.
#   2. CHANGELOG.md: the "Unreleased" section becomes "<version> - <today>",
#      and a new empty "Unreleased" section goes on top.
#   3. FEATURES.md: every feature marked `next` gets the version number.
#   4. README.md: the version badge shows the new version.
#   5. One commit "Release <version>" and an annotated tag v<version>.
#
# Nothing is pushed. Check the result, then: git push --follow-tags
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${1:-}"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "usage: scripts/release.sh X.Y.Z" >&2
    exit 1
fi
if [[ -n "$(git status --porcelain)" ]]; then
    echo "Commit or stash your changes first; the working tree isn't clean." >&2
    exit 1
fi
if git rev-parse -q --verify "refs/tags/v$VERSION" >/dev/null; then
    echo "Tag v$VERSION already exists." >&2
    exit 1
fi

# The Unreleased section must say what's in the release.
UNRELEASED="$(awk '/^## Unreleased/{f=1; next} /^## /{f=0} f' CHANGELOG.md | grep -v '^[[:space:]]*$' || true)"
if [[ -z "$UNRELEASED" ]]; then
    echo "CHANGELOG.md has nothing under \"## Unreleased\"; add the changes first." >&2
    exit 1
fi

TODAY="$(date +%Y-%m-%d)"

# 1. Version in Cargo.toml (the [package] version line) and Cargo.lock.
sed -i "0,/^version = \".*\"/s//version = \"$VERSION\"/" app/Cargo.toml
cargo update --offline --manifest-path app/Cargo.toml -p pob-redesign >/dev/null 2>&1 || true

# 2. Changelog.
sed -i "s/^## Unreleased$/## Unreleased\n\n## $VERSION - $TODAY/" CHANGELOG.md

# 3. Features log.
sed -i "s/| next |$/| $VERSION |/" FEATURES.md

# 4. README badge.
sed -i "s|badge/version-[0-9.]*-|badge/version-$VERSION-|" README.md

git add app/Cargo.toml app/Cargo.lock CHANGELOG.md FEATURES.md README.md
git commit -q -m "Release $VERSION"
git tag -a "v$VERSION" -m "Path of Building reDESiGN $VERSION"

echo "Released $VERSION (commit $(git rev-parse --short HEAD), tag v$VERSION)."
echo "Nothing pushed yet. To publish: git push --follow-tags"
