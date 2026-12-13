#!/bin/sh
# ADR-0003 §2.4: what is compiled in is on the list, and permissive; anything
# more needs an ADR change. Build-only crates (`cc` and its own) are not in the
# binary, so only normal dependencies are judged.
set -eu
cd "$(dirname "$0")"
want='regex serde serde_json tree-sitter tree-sitter-bash tree-sitter-go tree-sitter-javascript tree-sitter-julia tree-sitter-python tree-sitter-rust tree-sitter-typescript'
have=$(cargo tree --locked -e normal --depth 1 --prefix none --format '{p}' | sed 1d | awk '{print $1}' | sort -u | tr '\n' ' ' | sed 's/ $//')
[ "$have" = "$want" ] || { echo "direct dependencies are: $have"; echo "ADR-0003 allows:        $want"; exit 1; }
bad=$(cargo tree --locked -e normal --prefix none --format '{p} {l}' | sort -u | grep -v '^tidemark ' | grep -Ev ' .*(MIT|Apache-2\.0|BSD|BSL-1\.0)' || true)
[ -z "$bad" ] || { echo "not under a permitted licence:"; echo "$bad"; exit 1; }
