#!/bin/sh
# Build the release binary for $TARGET with no build machine's path in it, and
# refuse it if a home folder is still named (#7): a path names the machine
# that built it, and makes the build depend on where it ran.
# release-build.yml runs it for every release binary; ci.yml runs it on
# Windows for every pull request (#45), so the build a release depends on is
# tried before one is cut.
#
#   build-release.sh    env: TARGET, GITHUB_WORKSPACE; run from the workspace
set -eu

case "$TARGET" in *-windows-*) exe=.exe ;; *) exe= ;; esac

if [ -n "$exe" ]; then
  # rustc, cl and link see Windows paths; Git Bash's own $HOME is /c/Users/….
  cargo_home=$(cygpath -w "${CARGO_HOME:-$USERPROFILE/.cargo}")
  workspace=$(cygpath -w "$GITHUB_WORKSPACE")
  # /PDBALTPATH: the debug directory names the .pdb by file name, not where it was linked.
  export RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$workspace=/tidemark -C link-arg=/PDBALTPATH:%_PDB%"
  # MSVC's cl has no -ffile-prefix-map; /d1trimfile: cuts the prefix off __FILE__.
  export CFLAGS="/d1trimfile:$cargo_home\\ /d1trimfile:$workspace\\"
else
  cargo_home=${CARGO_HOME:-$HOME/.cargo}
  export RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$GITHUB_WORKSPACE=/tidemark"
  # The grammars' C goes through the cc crate, which reads CFLAGS.
  export CFLAGS="-ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$GITHUB_WORKSPACE=/tidemark"
fi
(cd rust && cargo build --locked --release --target "$TARGET")

bin="rust/target/$TARGET/release/tidemark$exe"
# No home folder of any machine: /home/runner, /Users/runner, C:\Users\runneradmin, or a person's.
if [ -n "$exe" ]; then
  leaks=$(LC_ALL=C grep -aoE '[A-Za-z]:\\Users\\[^\\[:cntrl:]]+\\|/(home|Users)/[^/[:cntrl:]]+/' "$bin" | head -n 5 || true)
else
  leaks=$(strings -a "$bin" | grep -E '/(home|Users)/[^/]+/' | head -n 5 || true)
fi
[ -z "$leaks" ] || { printf '%s\n' "$leaks"; echo "::error::tidemark-$TARGET names a home folder"; exit 1; }
echo "$bin"
