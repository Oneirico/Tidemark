# tree-sitter-bash, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-bash) at `a06c2e4`
(tag v0.25.1, 2025-12-02; the latest release, and master), with three fixes of
ours, drafted for upstream and not yet opened there (each patch below names
its upstream issue and draft; [`../README.md`](../README.md) tracks them). The released grammar reads this valid shell as
a syntax error, so Tidemark's `parse` check reported working scripts as broken
(ADR-0003 §5): about one real script in twenty, almost all of it this one gap.

| Form | Released grammar |
|---|---|
| `"down${1:+ ($1)}"` | ERROR at the `)` after `$1` |
| `"${1:?local\|cloud}"`, `${1:?local\|cloud}` | ERROR / MISSING `}` at the `\|` |
| `"${issuer:-none (${out%%\|*})}"` | ERROR at the `)` after the inner expansion |
| `"${admin_host:-admin.<domain>}"` | the `<` read as a redirect |
| `$((10#$d))` | ERROR: a base may prefix `${d}` but not `$d` |
| `cat >f <<<x` (Tidemark #110) | ERROR: a here-string may lead a command's redirects, not follow a file redirect |

## The patch

- `src/scanner.c`: inside the word of a parameter expansion, `(`, `)`, `|`,
  `<`, `>`, `&` and `;` are literal up to the closing brace. Where the parser
  can take a concatenation or the closing `}` and no newline (which is only
  inside `${…}`), the scanner returns a concatenation before one of them, and
  the existing expansion-word scan takes the rest. In a command those
  characters end the word as before. Upstream: issue tree-sitter-bash#267
  (`;` only, and PR #369 for it); draft
  [`../upstream/bash-expansion-word.md`](../upstream/bash-expansion-word.md).
- `grammar.js`: `number`'s based form (`10#…`) takes a `simple_expansion`
  beside `expansion` and `command_substitution`. Upstream: issue
  tree-sitter-bash#351 (PR #377, the same change, closed unmerged); draft
  [`../upstream/bash-number-base.md`](../upstream/bash-number-base.md).
- `grammar.js`: `redirected_statement`'s redirects, after a first file or
  heredoc redirect, may include a `herestring_redirect` (#110). A here-string
  first is still the command's own, as before, so `cat <<<x` keeps its tree.
  Upstream: issues tree-sitter-bash#232 and #282 (PR #373, a similar change,
  closed unmerged); draft
  [`../upstream/bash-herestring.md`](../upstream/bash-herestring.md).
- `test/corpus/literals.txt`: three cases holding the forms above.

`src/parser.c`, `src/grammar.json` and `src/node-types.json` are generated;
nothing else differs from upstream.

Checked: upstream's corpus passes (103 of 103, the 100 upstream and the three
added). For the here-string (#110), over 3,000 shell scripts on the machine it
was made on, 31 with a syntax error now parse clean and no clean script has a
different tree. Over 3,982 shell scripts on the machine it was made on (many of them
copies of one another), files with a syntax error fell from 304 to 76; none
gained an error, and no file the released grammar parsed clean has a
different tree.

## Known gaps

Shared with the released grammar, which has each in a neighbouring form; the
patches carry them to one more (the drafts show the released trees):

- `echo 16#` at the end of a line, then `$cmd`: one `number` across both
  lines, as `16#` then `${cmd}` or `$(cmd)` already is.
- `cat >f <<<` at the end of a line takes the next line as the here-string,
  as `cat <<<` and `cat >` already do.
- A heredoc ends at a line that starts with its delimiter, so `EOF <<<x`
  inside `<<EOF` ends it, without the error the released grammar gave only
  because the here-string could not follow.

## Regenerating

With the tree-sitter CLI 0.25.10, the version upstream generated v0.25.1 with
(`npx tree-sitter-cli@0.25.10`, or `cargo install tree-sitter-cli --version
0.25.10 --locked`), in this directory:

    tree-sitter generate
    tree-sitter test

Regenerating the unpatched v0.25.1 this way reproduces upstream's `src/` byte
for byte. The repository's root `package.json` declares ES modules, which
`grammar.js` is not, so generate in a copy of this directory outside the
repository and copy `src/` back. The generated parser is ABI 15, which the tree-sitter 0.27 runtime
loads (`lang::bash::tests::the_grammar_loads_on_this_runtime`).

## Leaving

When upstream releases a fix for these forms, depend on the release again and
delete this directory. `lang::bash::tests` holds the forms, so the release can
be judged by running them against it.
