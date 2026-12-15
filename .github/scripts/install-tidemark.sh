#!/bin/sh
# The action's install step: put a `tidemark` on disk, refused unless it is the
# one this ref of the action names, and give its path in $GITHUB_OUTPUT.
#
#   default      download release v$TIDEMARK_VERSION's binary for this runner
#                and refuse it unless its SHA-256 is the one $TIDEMARK_SHA256
#                lists for it. Both are committed in action.yml at the ref the
#                caller pinned, not read from the release: a replaced asset is
#                refused. With $TOKEN (the `token` input, the job's token by
#                default) it is fetched through the API, which a private
#                repository's release needs (#122); without one, from the
#                public download URL.
#   SOURCE=true  build it from the action's own checkout ($GITHUB_ACTION_PATH),
#                --locked, with rustup pinned by checksum and the toolchain
#                rust/rust-toolchain.toml names. The same ref the caller pinned,
#                so nothing is trusted that the default does not trust.
set -eu

fail() { echo "::error::$1"; exit 2; }

case "$(uname -s)/$(uname -m)" in
  Linux/x86_64) target=x86_64-unknown-linux-gnu; rustup_sha=20a06e644b0d9bd2fbdbfd52d42540bdde820ea7df86e92e533c073da0cdd43c ;;
  Linux/aarch64 | Linux/arm64) target=aarch64-unknown-linux-gnu; rustup_sha=e3853c5a252fca15252d07cb23a1bdd9377a8c6f3efa01531109281ae47f841c ;;
  Darwin/arm64) target=aarch64-apple-darwin; rustup_sha=20ef5516c31b1ac2290084199ba77dbbcaa1406c45c1d978ca68558ef5964ef5 ;;
  Darwin/x86_64) target=x86_64-apple-darwin; rustup_sha=9c331076f62b4d0edeae63d9d1c9442d5fe39b37b05025ec8d41c5ed35486496 ;;
  # A Windows runner's `sh` is Git Bash's (#45); the binary is a .exe.
  MINGW*/x86_64 | MSYS*/x86_64) target=x86_64-pc-windows-msvc; rustup_sha=88d8258dcf6ae4f7a80c7d1088e1f36fa7025a1cfd1343731b4ee6f385121fc0 ;;
  *) fail "tidemark has no build for $(uname -s) $(uname -m)" ;;
esac

# curl with $TOKEN as a header read from stdin, never an argument: a process
# list shows arguments. Redirects (the asset's storage) do not get it.
authed() {
  printf 'header = "Authorization: Bearer %s"\n' "$TOKEN" | curl -K - "$@"
}

# The API id of the asset named $2 in the release JSON in file $1. An asset
# object lists its url (…/releases/assets/<id>) before its name; nothing
# else in a release has a url of that shape. Empty when there is none.
asset_id() {
  grep -oE '"url": *"[^"]*/releases/assets/[0-9]+"|"name": *"[^"]*"' "$1" | awk -v want="\"$2\"" '
    /\/releases\/assets\// { id = $0; sub(/"$/, "", id); sub(/.*\//, "", id); next }
    { name = $0; sub(/^"name": */, "", name); if (name == want && id != "") { print id; exit } }'
}

sha256_of() {
  if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

case "$target" in *-windows-*) exe=.exe ;; *) exe= ;; esac
bin="$RUNNER_TEMP/tidemark-bin"
mkdir -p "$bin"

if [ "${SOURCE:-false}" = true ]; then
  if ! command -v cargo > /dev/null; then
    export RUSTUP_HOME="$RUNNER_TEMP/rustup" CARGO_HOME="$RUNNER_TEMP/cargo"
    init="$RUNNER_TEMP/rustup-init$exe"
    # tidemark: allow config-in-code the URL is the pin: rustup by version, refused below unless its checksum matches
    curl -fsSL --proto '=https' -o "$init" "https://static.rust-lang.org/rustup/archive/1.28.2/$target/rustup-init$exe"
    [ "$(sha256_of "$init")" = "$rustup_sha" ] || fail "rustup-init checksum mismatch — refusing to run it"
    chmod +x "$init"
    "$init" -y --no-modify-path --profile minimal --default-toolchain none
    rm "$init"
    PATH="$CARGO_HOME/bin:$PATH"
  fi
  cd "$GITHUB_ACTION_PATH/rust"
  rustup show active-toolchain > /dev/null 2>&1 || rustup toolchain install
  cargo build --locked --release --quiet --target-dir "$RUNNER_TEMP/tidemark-target"
  cp "$RUNNER_TEMP/tidemark-target/release/tidemark$exe" "$bin/tidemark$exe"
else
  version=${TIDEMARK_VERSION:-}
  asset="tidemark-$target$exe"
  want=$(printf '%s\n' "${TIDEMARK_SHA256:-}" | awk -v a="$asset" '$2 == a { print $1 }')
  if [ -z "$version" ] || ! printf '%s\n' "$want" | grep -Eqx '[0-9a-f]{64}'; then
    fail "this ref of the action names no released binary for $target: pin a release tag (vX.Y.Z), or set source: true"
  fi
  # A composite action is not always told its own repository; its folder says it: …/_actions/<owner>/<repo>/<ref>.
  repository=${REPOSITORY:-}
  if [ -z "$repository" ]; then
    case "$GITHUB_ACTION_PATH" in
      */_actions/*/*/*) repository=$(printf '%s\n' "$GITHUB_ACTION_PATH" | sed 's|.*/_actions/\([^/]*\)/\([^/]*\)/.*|\1/\2|') ;;
    esac
  fi
  [ -n "$repository" ] || fail "the action's repository is not known; use it as owner/repo@vX.Y.Z"
  # The URL only says where to look; the checksum above decides what runs.
  if [ -n "${TOKEN:-}" ]; then
    # The runner sets it, to github.com's API or an Enterprise Server's.
    api=${GITHUB_API_URL:-}
    [ -n "$api" ] || fail "GITHUB_API_URL is not set: the token's download runs in GitHub Actions"
    authed -fsSL --proto '=https' --retry 3 -H 'Accept: application/vnd.github+json' -o "$bin/release.json" \
      "$api/repos/$repository/releases/tags/v$version" ||
      fail "could not read release v$version of $repository with the token given: it needs Contents read on that repository (docs/adopting.md)"
    id=$(asset_id "$bin/release.json" "$asset")
    rm -f "$bin/release.json"
    [ -n "$id" ] || fail "release v$version of $repository has no $asset"
    authed -fsSL --proto '=https' --retry 3 -H 'Accept: application/octet-stream' -o "$bin/$asset" \
      "$api/repos/$repository/releases/assets/$id"
  else
    curl -fsSL --proto '=https' --retry 3 -o "$bin/$asset" "https://github.com/$repository/releases/download/v$version/$asset" ||
      fail "could not download $asset v$version without a token: a private $repository needs the token input (docs/adopting.md)"
  fi
  got=$(sha256_of "$bin/$asset")
  if [ "$got" != "$want" ]; then
    rm -f "$bin/$asset"
    fail "tidemark checksum mismatch for $asset v$version (got $got, the action names $want) — refusing to run it"
  fi
  mv "$bin/$asset" "$bin/tidemark$exe"
  chmod +x "$bin/tidemark$exe"
  ran=$("$bin/tidemark$exe" --version) || fail "tidemark --version failed"
  # A candidate's binaries are the release's (ADR-0008): v1.2.3-rc.1's say 1.2.3.
  [ "$ran" = "${version%-rc.*}" ] || fail "the binary says it is $ran, the action names $version"
fi

echo "tidemark $("$bin/tidemark$exe" --version) at $bin/tidemark$exe"
echo "path=$bin/tidemark$exe" >> "$GITHUB_OUTPUT"
