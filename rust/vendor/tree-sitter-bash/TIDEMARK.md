# tree-sitter-bash, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-bash) at `a06c2e4`
(tag v0.25.1, 2025-12-02; the latest release, and master), with eight fixes:
three of ours, and five of #174, two of which upstream has an open PR for (each
patch below names its upstream issue and draft; [`../README.md`](../README.md) tracks them). The released grammar reads this valid shell as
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
| `${1:$i:1}`, `${d:$off}` (Tidemark #174) | MISSING `}`: an offset may be `i`, not `$i` |
| `${X%]}` (#174) | ERROR at a `]` that closes nothing |
| `case "$a" in *"$b"/*)` (#174) | ERROR at a `/` after the quoted part |
| `for o do` (#174) | ERROR: `do` must follow a `;` or a newline |
| `[ "$s" = - ]` (#174) | MISSING `]`: the `-` read as an operator |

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
  beside `expansion` and `command_substitution`. The value follows the `#`
  with nothing between (`_immediate_base_value`, a zero-width token from
  `src/scanner.c`): `16#` then a blank or a newline is a word of its own, so
  `echo 16#` and `$cmd` on the next line are not one number, and
  `$((16# $h))` is an error, as in bash. The released grammar took a braced
  or `$(…)` value across a blank too (#96). Upstream: issue
  tree-sitter-bash#351 (PR #377, without the guard, closed unmerged); draft
  [`../upstream/bash-number-base.md`](../upstream/bash-number-base.md).
- `grammar.js`: `redirected_statement`'s redirects, after a first file or
  heredoc redirect, may include a `herestring_redirect` (#110). A here-string
  first is still the command's own, as before, so `cat <<<x` keeps its tree.
  `grammar.js` and `src/scanner.c`: a here-string's word is on the line of
  its `<<<` (`_herestring_word_start`, zero-width, after blanks), so
  `cat >f <<<` with `true` on the next line is an error, as in bash, not a
  here-string of `true`; the released grammar took the next line's word for
  a leading here-string too (#96). Upstream: issues tree-sitter-bash#232 and
  #282 (PR #373, without the guard, closed unmerged); draft
  [`../upstream/bash-herestring.md`](../upstream/bash-herestring.md).
- `grammar.js`: a substring's offset takes a leading `simple_expansion`, as its
  length already did (#174). Upstream: PR tree-sitter-bash#368, whose form this
  is, by TheAuditorTool.
- `grammar.js`: a `for` without `in` needs no terminator before `do` (#174).
  With `in`, `do` is a word of the list, so `for o in a b do` is an error still.
  Upstream: the same PR #368, which also takes an empty `in` list.
- `src/scanner.c`: in the pattern of `${X%…}`, `${X#…}` and the case
  modifications, a `]` that closes no `[` is itself (#174). A command's regex
  still ends at one. Upstream: no issue; draft
  [`../upstream/bash-closing-bracket.md`](../upstream/bash-closing-bracket.md).
- `grammar.js` and `src/scanner.c`: after the quoted or expanded part of a
  pattern, `_extglob_path` (aliased to `extglob_pattern`) takes what starts with
  a `/`, up to a blank, a quote, a `$`, a backquote or an operator (#174). It is
  not taken inside an open group (`@(a|"$b"/c`), whose `)` would then close the
  case item; `glob_group_open` in the scanner's state says so. Upstream: issue
  tree-sitter-bash#382 (2); draft
  [`../upstream/bash-pattern-path.md`](../upstream/bash-pattern-path.md).
- `grammar.js`: `binary_expression` takes a lone `-` right of `=`, as a `word`
  (#174). Upstream: issue tree-sitter-bash#349 (4); draft
  [`../upstream/bash-test-hyphen.md`](../upstream/bash-test-hyphen.md).
- `test/corpus/`: the forms above, in `literals.txt`, `statements.txt` and
  `commands.txt`.

`src/parser.c`, `src/grammar.json` and `src/node-types.json` are generated;
nothing else differs from upstream.

Not patched: bats' `@test "name" {` (#93). bats is not Bash; bats itself
turns each such line into a function before Bash reads the file, and Tidemark
does the same, in place and byte for byte, before this grammar reads a
`.bats` file (`lang/bash/bats.rs`). The grammar needs nothing for it.

Checked: the corpus passes (108 of 108, the 100 upstream and the eight added).
For #174, over 1,138 shell scripts of public repositories, 9 with a syntax
error now parse clean and none of the 1,109 clean ones has a different tree;
219,000 mutated scripts ran through the parser and scanner under the address
and undefined-behaviour sanitizers without a report. For the two guards (#96), over 4,953 shell scripts on the machine
they were made on, no file gained or lost a syntax error and no clean script
has a different tree. For the here-string (#110), over 3,000 shell scripts on the machine it
was made on, 31 with a syntax error now parse clean and no clean script has a
different tree. Over 3,982 shell scripts on the machine it was made on (many of them
copies of one another), files with a syntax error fell from 304 to 76; none
gained an error, and no file the released grammar parsed clean has a
different tree.

## Known gaps

A heredoc ends at a line that starts with its delimiter, so `EOF <<<x`
inside `<<EOF` ends it. The released grammar does the same (`EOF >x` there
gives no error either); the fix belongs in the heredoc scanner, apart from
these patches.

Valid Bash that is still a syntax error, before #174 and after: arithmetic on a
variable offset (`${d:$i+1}`; taking it would change the tree of
`${d:0:$n-1}`), two quoted parts in one pattern (`*"a"*"b"*`), a lone `-` before
`&&` or left of the `=` (`[[ $s = - && … ]]`, `[ - = "$s" ]`), and `exec 3<>f`.

`${X%…` never closed is read to the end of the file each time it occurs, so a
file of nothing else takes quadratic time (16,000 of them, 5 s; Tidemark's
parse deadline stops it). The released grammar does the same, except where a
`]` ended the scan.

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
