# tree-sitter-bash, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-bash) at `a06c2e4`
(tag v0.25.1, 2025-12-02; the latest release, and master), with one fix of
ours, not yet offered upstream. The released grammar reads this valid shell as
a syntax error, so Tidemark's `parse` check reported working scripts as broken
(ADR-0003 §5): about one real script in twenty, almost all of it this one gap.

| Form | Released grammar |
|---|---|
| `"down${1:+ ($1)}"` | ERROR at the `)` after `$1` |
| `"${1:?local\|cloud}"`, `${1:?local\|cloud}` | ERROR / MISSING `}` at the `\|` |
| `"${issuer:-none (${out%%\|*})}"` | ERROR at the `)` after the inner expansion |
| `"${admin_host:-admin.<domain>}"` | the `<` read as a redirect |
| `$((10#$d))` | ERROR: a base may prefix `${d}` but not `$d` |

## The patch

- `src/scanner.c`: inside the word of a parameter expansion, `(`, `)`, `|`,
  `<`, `>`, `&` and `;` are literal up to the closing brace. Where the parser
  can take a concatenation or the closing `}` and no newline (which is only
  inside `${…}`), the scanner returns a concatenation before one of them, and
  the existing expansion-word scan takes the rest. In a command those
  characters end the word as before.
- `grammar.js`: `number`'s based form (`10#…`) takes a `simple_expansion`
  beside `expansion` and `command_substitution`.
- `test/corpus/literals.txt`: two cases holding the forms above.

`src/parser.c`, `src/grammar.json` and `src/node-types.json` are generated;
nothing else differs from upstream.

Checked: upstream's corpus passes (102 of 102, the 100 upstream and the two
added). Over 3,982 shell scripts on the machine it was made on (many of them
copies of one another), files with a syntax error fell from 304 to 76; none
gained an error, and no file the released grammar parsed clean has a
different tree.

## Regenerating

With the tree-sitter CLI 0.25.10, the version upstream generated v0.25.1 with
(`npx tree-sitter-cli@0.25.10`, or `cargo install tree-sitter-cli --version
0.25.10 --locked`), in this directory:

    tree-sitter generate
    tree-sitter test

Regenerating the unpatched v0.25.1 this way reproduces upstream's `src/` byte
for byte. The generated parser is ABI 15, which the tree-sitter 0.27 runtime
loads (`lang::bash::tests::the_grammar_loads_on_this_runtime`).

## Leaving

When upstream releases a fix for these forms, depend on the release again and
delete this directory. `lang::bash::tests` holds the forms, so the release can
be judged by running them against it.
