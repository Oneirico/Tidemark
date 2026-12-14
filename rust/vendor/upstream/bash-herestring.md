# tree-sitter-bash: a here-string after a file redirect

**Title:** fix: allow a here-string after a file or heredoc redirect

**Body:**

`redirected_statement` takes a `herestring_redirect` only as a command's
first redirect, so `cat >f <<<x` and `rev 2>/dev/null >out <<<"$y"` parse
with an ERROR. Bash allows any redirect in any order (the manual's
*Redirections*, *Here Strings*), and `bash -n` accepts both.

`grammar.js`: after a first file or heredoc redirect, the redirect list may
include `herestring_redirect`. A here-string first is still the command's
own, as before, so `cat <<<x` and `cat <<<x >f` keep their trees.

`grammar.js` and `src/scanner.c`: the word is on the line of its `<<<`. A
zero-width external token, `_herestring_word_start`, comes between `<<<` and
the word; the scanner skips blanks and returns it unless the line ends there
(a newline, end of file, `;`, `&`, `|`, or a `#` after a blank, which starts
a comment). A `\` line continuation still reaches the next line, as in bash.
Test:
"Here-string after a file redirect" in `test/corpus/literals.txt`. Over
about 3,000 real shell scripts, 31 with a syntax error parse clean and no
clean script has a different tree.

Fixes #232, fixes #282.

**The defects #373 was closed for.**

- *A missing operand took the next line.* With #373, `cat >f <<<` then
  `true` read `true` as the here-string. The released grammar does the same
  for a leading here-string, `cat <<<` then `true`. The guard fixes both: each
  is an error, as `bash -n` says. (`cat >` then `true`, a file redirect with
  no target, still takes the next line; that is the same fix for
  `file_redirect`, not made here.) Over about 5,000 real shell scripts, the
  guard made no file gain or lose an error and changed no clean tree.
- *A heredoc ends at a line that starts with its delimiter.* In
  `cat <<EOF`, `EOF <<<x`, `EOF`, the heredoc ends at `EOF <<<x`. The
  released grammar does this already (`EOF >x` there gives the same tree
  without an error, and `EOF <<<x` gives an ERROR only because the
  here-string could not follow); the heredoc scanner matches the delimiter as
  a prefix of the line. That is a fix of its own, in the heredoc scanner.
