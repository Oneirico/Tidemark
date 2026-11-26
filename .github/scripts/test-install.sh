#!/bin/sh
# CI only: install-tidemark.sh's download path, before any release exists.
# A stand-in `curl` first on PATH serves a binary built from this checkout as
# the release asset; the script under test is unchanged and has no switch for
# this. It must take the binary whose SHA-256 it was given and refuse the rest.
#
#   sh .github/scripts/test-install.sh <tidemark binary built from this checkout>
set -eu
built=$1
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$(uname -s)/$(uname -m)" in
  Linux/x86_64) target=x86_64-unknown-linux-gnu ;;
  Linux/aarch64 | Linux/arm64) target=aarch64-unknown-linux-gnu ;;
  Darwin/arm64) target=aarch64-apple-darwin ;;
  Darwin/x86_64) target=x86_64-apple-darwin ;;
esac
sha256_of() {
  if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

mkdir "$work/fake"
cat > "$work/fake/curl" << 'EOF'
#!/bin/sh
# Writes $SERVE to the -o argument, whatever URL is asked for.
out=
while [ $# -gt 0 ]; do [ "$1" = -o ] && { out=$2; shift; }; shift; done
cp "$SERVE" "$out"
EOF
chmod +x "$work/fake/curl"
cp "$built" "$work/good"
cp "$built" "$work/bad" && printf 'x' >> "$work/bad"
version=$("$built" --version)
sum=$(sha256_of "$work/good")

# name, binary served, version named, checksums named, expected exit
run() {
  rm -rf "$work/tmp" && mkdir "$work/tmp" && : > "$work/out"
  code=0
  env PATH="$work/fake:$PATH" SERVE="$2" RUNNER_TEMP="$work/tmp" GITHUB_OUTPUT="$work/out" \
    GITHUB_ACTION_PATH="$work" REPOSITORY=owner/repo SOURCE=false \
    TIDEMARK_VERSION="$3" TIDEMARK_SHA256="$4" sh "$here/install-tidemark.sh" > "$work/log" 2>&1 || code=$?
  if [ "$code" -ne "$5" ]; then
    cat "$work/log"
    echo "FAIL: $1: exit $code, expected $5"
    exit 1
  fi
  echo "ok: $1"
}

run "the named binary is taken" "$work/good" "$version" "$sum  tidemark-$target" 0
grep -q "^path=$work/tmp/tidemark-bin/tidemark$" "$work/out" || { echo "FAIL: no path output"; exit 1; }
run "a changed binary is refused" "$work/bad" "$version" "$sum  tidemark-$target" 2
[ ! -e "$work/tmp/tidemark-bin/tidemark" ] || { echo "FAIL: a refused binary was left installed"; exit 1; }
run "another platform's checksum does not stand in" "$work/good" "$version" "$sum  tidemark-other-target" 2
run "no recorded checksum is refused" "$work/good" "$version" "" 2
run "no recorded version is refused" "$work/good" "" "$sum  tidemark-$target" 2
run "a binary that is another version is refused" "$work/good" "0.0.0" "$sum  tidemark-$target" 2
