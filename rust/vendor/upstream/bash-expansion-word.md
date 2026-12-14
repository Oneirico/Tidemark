# tree-sitter-bash: `( ) | < > & ;` are literal inside a parameter expansion's word

**Title:** fix: read `( ) | < > & ;` as literal text in a parameter expansion's word

**Body:**

Inside `${…}`, the word after an operator such as `:-`, `:+`, `:?` or `%%`
runs to the closing brace; bash does not treat `(`, `)`, `|`, `<`, `>`, `&`
or `;` there as operators (the manual's *Parameter Expansion*: the word is
subject to expansion, not to command parsing). The grammar ends the word at
each of them, so this valid bash parses with an ERROR:

```sh
echo "down${1:+ ($1)}"            # ERROR at the `)` after `$1`
x=${1:?local|cloud}                # ERROR / MISSING `}` at the `|`
echo "${issuer:-none (${out%%|*})}" # ERROR at the `)` after the inner expansion
echo "${host:-admin.<domain>}"     # `<` read as a redirect
```

`bash -n` accepts each.

The change is in `src/scanner.c`. Where the parser can take a concatenation
or the closing `}` and no newline, which is only inside `${…}`, the scanner
returns a concatenation before one of those characters, and the existing
expansion-word scan takes the rest. In a command they end the word as before,
so `echo a|b`, `f() (x)` and `cmd >f` keep their trees; so does
`echo ${a:-x}|cat`, where the `|` follows the closing brace.

Fixes #267, for `;` among the rest. #369 fixes the `;` case alone; this one
covers the other operator characters by the same route and can replace it,
or rebase on it.

Tests: the cases above in `test/corpus/literals.txt`. The corpus passes.
Over about 4,000 real shell scripts, this change and the base-prefix one
together took files with a syntax error from 304 to 76; none gained one, and
no script that parsed clean has a different tree.
