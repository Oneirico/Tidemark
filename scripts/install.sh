#!/bin/sh
# Install a released tidemark binary, refused unless its SHA-256 is the one
# action.yml records at that release's tag (#45): the manual route of
# docs/adopting.md §0, as one command. Download this file from a tag, read it,
# then run it; never pipe it into a shell.
#
#   sh install.sh --version X.Y.Z [--dir DIR] [--target TARGET]
#
#   --version  the release to install; required: an adopter pins a version,
#              so there is no "latest"
#   --dir      where `tidemark` goes (default ~/.local/bin; created)
#   --target   the binary to fetch (default: this machine's)
#
# The checksum is read from action.yml at the tag, not from the release, so a
# replaced release asset is refused. Both come from GitHub over HTTPS; this
# guards against a swapped asset, not against the repository itself.
# Needs curl, and sha256sum or shasum. Nothing is run but the binary's
# `--version`, after its checksum matched.
set -eu

repository=Oneirico/Tidemark
fail() { echo "install.sh: $1" >&2; exit 2; }

version='' dir="${HOME:-}/.local/bin" target=''
while [ $# -gt 0 ]; do
  case "$1" in
    --version) [ $# -ge 2 ] || fail "--version needs a value"; version=${2#v}; shift 2 ;;
    --dir) [ $# -ge 2 ] || fail "--dir needs a value"; dir=$2; shift 2 ;;
    --target) [ $# -ge 2 ] || fail "--target needs a value"; target=$2; shift 2 ;;
    -h | --help) sed -n '2,19p' "$0"; exit 0 ;;
    *) fail "unknown argument $1 (see --help)" ;;
  esac
done
printf '%s\n' "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+(-rc\.[0-9]+)?' || fail "say which release: --version X.Y.Z"
[ -n "$dir" ] || fail "no --dir and no HOME"

if [ -z "$target" ]; then
  case "$(uname -s)/$(uname -m)" in
    Linux/x86_64) target=x86_64-unknown-linux-gnu ;;
    Linux/aarch64 | Linux/arm64) target=aarch64-unknown-linux-gnu ;;
    Darwin/arm64) target=aarch64-apple-darwin ;;
    MINGW*/x86_64 | MSYS*/x86_64 | CYGWIN*/x86_64) target=x86_64-pc-windows-msvc ;;
    *) fail "no released binary for $(uname -s) $(uname -m): build it from source (docs/adopting.md §0)" ;;
  esac
fi
printf '%s\n' "$target" | grep -Eqx '[a-z0-9_]+(-[a-z0-9_]+)+' || fail "not a target: $target"
case "$target" in *-windows-*) exe=.exe ;; *) exe= ;; esac
asset="tidemark-$target$exe"

sha256_of() {
  if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

fetch() {
  curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$2" "$1" || fail "could not download $1"
}
fetch "https://raw.githubusercontent.com/$repository/v$version/action.yml" "$tmp/action.yml"
want=$(grep -Eo "[0-9a-f]{64}  $asset\$" "$tmp/action.yml" | cut -d ' ' -f 1 | head -n 1 || true)
[ -n "$want" ] || fail "action.yml at v$version records no $asset: that release has no binary for $target"
fetch "https://github.com/$repository/releases/download/v$version/$asset" "$tmp/$asset"
got=$(sha256_of "$tmp/$asset")
[ "$got" = "$want" ] || fail "checksum mismatch for $asset v$version (got $got, action.yml at the tag says $want): refusing it"
chmod +x "$tmp/$asset"
ran=$("$tmp/$asset" --version) || fail "$asset --version failed"
# A candidate's binaries are the release's (ADR-0008): v1.2.3-rc.1's say 1.2.3.
[ "$ran" = "${version%-rc.*}" ] || fail "the binary says it is $ran, not $version"

mkdir -p "$dir"
mv "$tmp/$asset" "$dir/tidemark$exe"
echo "tidemark $version installed at $dir/tidemark$exe (SHA-256 $got)"
case ":${PATH:-}:" in *":$dir:"*) ;; *) echo "note: $dir is not on your PATH" ;; esac
