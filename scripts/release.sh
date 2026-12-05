#!/usr/bin/env bash
# Cuts a release: bumps the version, commits, tags, pushes, and starts
# .github/workflows/release.yml, which builds, signs and publishes. Needs `gh`.
#
#   ./scripts/release.sh 0.1.2                 # notes typed in $EDITOR
#   ./scripts/release.sh 0.1.2 notes.md        # notes from a file
#
# The notes become the release's description and what the in-app update
# dialog shows. Leave them empty to use GitHub's generated notes.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

version="${1:-}"
notes_file="${2:-}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "usage: $0 <version, e.g. 0.1.2> [notes.md]" >&2
  exit 1
fi
tag="v$version"

if [ -n "$(git status --porcelain)" ]; then
  echo "The working tree has uncommitted changes; commit or stash them first." >&2
  exit 1
fi
branch="$(git rev-parse --abbrev-ref HEAD)"
if [ "$branch" != "main" ]; then
  echo "Releases are cut from main (you are on $branch)." >&2
  exit 1
fi
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
  echo "$tag already exists." >&2
  exit 1
fi
git pull --ff-only

notes="$(mktemp)"
trap 'rm -f "$notes"' EXIT
if [ -n "$notes_file" ]; then
  cp "$notes_file" "$notes"
else
  {
    echo
    echo "# Release notes for NuFiles $version. Lines starting with # are dropped."
    echo "# Leave empty to use GitHub's generated notes."
    echo "#"
    echo "# Commits since the last release:"
    git log --format='#   %s' "$(git describe --tags --abbrev=0 2>/dev/null || git rev-list --max-parents=0 HEAD)..HEAD"
  } > "$notes"
  "${EDITOR:-vi}" "$notes"
  sed -i '' '/^#/d' "$notes"
fi

sed -i '' "s/^version = \".*\"/version = \"$version\"/" Cargo.toml
cargo update --workspace --quiet
git add Cargo.toml Cargo.lock
git commit --quiet -m "Bump version to $version"

if [ -n "$(tr -d '[:space:]' < "$notes")" ]; then
  git tag -a "$tag" -F "$notes"
else
  # A lightweight tag: the workflow asks GitHub to write the notes.
  git tag "$tag"
fi

git push --atomic origin "$branch" "$tag"
gh workflow run release.yml --ref main -f tag="$tag"
echo "Pushed $tag and started the release. Watch it: gh run watch \$(gh run list --workflow release.yml -L 1 --json databaseId --jq '.[0].databaseId')"
