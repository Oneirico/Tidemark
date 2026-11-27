#!/bin/sh
# release-build's last step (#72): attach the binaries to the DRAFT release of
# v$VERSION, replacing a draft an earlier build left. A draft is seen only by
# people with write access and makes no tag; scripts/release-cut.mjs, run by a
# person, tags the release commit and publishes it. Release assets, unlike
# Actions artifacts, are outside the storage quota every private repository
# shares.
#
#   release-draft.sh <file> <asset name> [<file> <asset name> ...]
#   env: VERSION, GH_TOKEN, GITHUB_REPOSITORY, GITHUB_SHA, GITHUB_RUN_ID
set -eu

[ $# -gt 0 ] && [ $(($# % 2)) = 0 ] || { echo "usage: release-draft.sh <file> <asset name> ..." >&2; exit 2; }
tag="v$VERSION"
api="https://api.github.com/repos/$GITHUB_REPOSITORY"

call() {
  curl -fsS --proto '=https' -H "Authorization: Bearer $GH_TOKEN" -H "Accept: application/vnd.github+json" "$@"
}

# The list includes drafts, which `releases/tags/<tag>` does not.
mine=$(call "$api/releases?per_page=100" | jq -c --arg t "$tag" '[.[] | select(.tag_name == $t)]')
if [ "$(printf '%s' "$mine" | jq '[.[] | select(.draft | not)] | length')" != 0 ]; then
  echo "::error::$tag is already released; a release is never rebuilt"
  exit 1
fi
for id in $(printf '%s' "$mine" | jq -r '.[].id'); do
  call -X DELETE "$api/releases/$id" > /dev/null
done

# The body is how the cut knows which run, commit and SHA-256s this draft
# holds; the cut replaces it with the changelog section when it publishes.
body=$(printf 'release-build run %s from %s\n' "$GITHUB_RUN_ID" "$GITHUB_SHA"; n=0
  for a in "$@"; do
    n=$((n + 1))
    if [ $((n % 2)) = 1 ]; then f=$a; else printf '\n%s  %s' "$(sha256sum "$f" | cut -d ' ' -f 1)" "$a"; fi
  done)
id=$(jq -n --arg t "$tag" --arg c "$GITHUB_SHA" --arg b "$body" \
    '{tag_name: $t, target_commitish: $c, name: ("Tidemark " + $t), body: $b, draft: true}' \
  | call -X POST "$api/releases" --data @- | jq -r .id)
while [ $# -gt 0 ]; do
  call -X POST -H "Content-Type: application/octet-stream" --data-binary "@$1" \
    "https://uploads.github.com/repos/$GITHUB_REPOSITORY/releases/$id/assets?name=$2" > /dev/null
  echo "draft release $id for $tag: $2 $(sha256sum "$1" | cut -d ' ' -f 1)"
  shift 2
done
