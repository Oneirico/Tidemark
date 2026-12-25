# tree-sitter-bash, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-bash) at `a06c2e4`
(tag v0.25.1, 2025-12-02; the latest release, and master), with the
fixes below: three of ours, those of #188, and five of #174, two of which upstream has an open PR for (each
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
| `{ read a; } <<<"$x"` (#188) | ERROR: only `if` and `while` took a here-string |
| `cat <<EOF &`, `cat <<EOF; wait` (#188) | ERROR, or the `;` read as part of the delimiter |
| `exec 3<>f` (#188) | ERROR at the `>` |
| `$((0x${b}))` (#188) | ERROR: digits of a hexadecimal number may not be an expansion |
| `case "$o" in *"a"*"b"*)` (#188) | ERROR: one quoted part in a pattern |
| `"${1:?say \"<x>\"}"` (#188) | ERROR at the escaped quote |
| `${X/]/y}` (#188) | ERROR at a `]` that closes nothing |
| `for o in; do` (#188) | ERROR: a list needs a word |
| `${d:$i+1}` (#188) | MISSING `}`: an operand may not be `$i` |
| `[[ $s = - && … ]]`, `[ -w ~ ]`, `[ a \< b ]` (#188) | ERROR: the `-` read as a regex with what follows, the others not taken |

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
- `grammar.js`, for #188: the here-string after a compound command's body;
  `_heredoc_rest`, what ends a heredoc's command and one statement after it;
  `<>` among the file redirects; `_hex_number` in arithmetic (aliased to
  `number`, its value after the same zero-width token as a base's); a repeated
  pattern and quoted part in `_extglob_blob`; an empty `in` list; a
  `simple_expansion` as an operand in an offset or a length; `\<` and `\>`
  among the comparisons, and a lone `~` after a test operator, as a `word`.
  Upstream has `<>` and the empty list in PR #368, and what follows a heredoc in PRs #355 and #356.
- `src/scanner.c`, for #188: an unquoted heredoc delimiter ends at an operator;
  an escaped quote is part of an expansion's word, escapes read in pairs; the
  first backslash of `\\` is part of that word (the released grammar left it out
  of the node); a `]` that closes nothing is itself in `${X/…}` too; a lone `-`
  is not the start of a regex. Draft for upstream:
  [`../upstream/bash-valid-forms.md`](../upstream/bash-valid-forms.md).
- `src/scanner.c`: the brace scan tests a digit with `iswdigit()` (#189).
  `isdigit()` is undefined past 255, and with glibc a larger code point reads
  out of bounds. Upstream: issues #337 and #361, PR #348, the same fix.
- Trees that were wrong without an error (#192):
  - `grammar.js`: `pipeline`'s stages are left associative and its conflict is
    gone, so the line after three or more stages is a statement of its own.
    Upstream: PR #371, whose form this is, for issues #347 and #366.
  - `grammar.js`: `variable_assignments` is preferred, so `a=1 b=2` does not take
    the next line as its command. Upstream: issue #365.
  - `grammar.js`: a redirect in `[ … ]` is of one command (`_test_redirect`), not
    of a list, which ran from a `[` over the lines after its `]` to the next
    redirect before one. Upstream: issue #316.
  - `src/scanner.c`: a heredoc ends at a line that is its delimiter, not one that
    starts with it, a `)` or a backquote after it apart; the delimiter is kept
    as UTF-8. Upstream: issues #367 and #370, PRs #359 and #362.
- `test/corpus/`: the forms above, in `literals.txt`, `statements.txt` and
  `commands.txt`.

`src/parser.c`, `src/grammar.json` and `src/node-types.json` are generated;
nothing else differs from upstream.

Not patched: bats' `@test "name" {` (#93). bats is not Bash; bats itself
turns each such line into a function before Bash reads the file, and Tidemark
does the same, in place and byte for byte, before this grammar reads a
`.bats` file (`lang/bash/bats.rs`). The grammar needs nothing for it.

Checked: the corpus passes (120 of 120, the 100 upstream and the twenty added).
For #188, over the same 1,138 scripts of public repositories, ten with a syntax
error now parse clean and none gained one. Of the clean ones, 17 words in 8
scripts start one byte earlier, at the backslash the released grammar left out;
nothing else differs. The generated parser is 4 % larger. For #192, over the
same scripts, the trees of 56 clean ones change: 19 commands appear that were
arguments, 36 words that are keywords, or the head of a loop or a test, are
commands no longer, no assignment is lost, and no script gains an error.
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

Two assignments with a redirect (`a=1 b=2 >f`) still take the next line as their
command.

Valid Bash that is still a syntax error: a heredoc's line with more than one
thing after it (`cat <<A <<B`, `cat <<E; a; b`, `cat <<E | b &`) or with what
closes a statement around it (`$(cat <<E)`, `if cat <<E; then`), which would add
a tenth to the parser or needs the heredoc body read apart from its line; a base
with two expansions (`$((16#${a}${b}))`); a lone `-` left of the `=`
(`[ - = "$s" ]`).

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
