# tree-sitter-bash: a here-string after a file redirect

**Title:** fix: allow a here-string after a file or heredoc redirect

**Body:**

`redirected_statement` takes a `herestring_redirect` only as a command's
first redirect, so `cat >f <<<x` and `rev 2>/dev/null >out <<<"$y"` parse
with an ERROR. Bash allows any redirect in any order (the manual's
*Redirections*, *Here Strings*), and `bash -n` accepts both.

`grammar.js`: after a first file or heredoc redirect, the redirect list may
include `herestring_redirect`. A here-string first is still the command's
own, as before, so `cat <<<x` and `cat <<<x >f` keep their trees. Test:
"Here-string after a file redirect" in `test/corpus/literals.txt`. Over
about 3,000 real shell scripts, 31 with a syntax error parse clean and no
clean script has a different tree.

Fixes #232, fixes #282.

**Two defects it shares with the released grammar.** #373 made a similar
change and was closed for two of them. Both exist in the released grammar for
the neighbouring forms:

- *A missing operand takes the next line.* `cat >f <<<` then `true` reads
  `true` as the here-string. The released grammar does the same for a
  leading here-string and for a file redirect:

  ```
  cat <<<\ntrue   → (command … redirect: (herestring_redirect (word)))
  cat >\ntrue     → (redirected_statement … (file_redirect destination: (word)))
  ```

- *A heredoc ends at a line that starts with its delimiter.* In
  `cat <<EOF`, `EOF <<<x`, `EOF`, the heredoc ends at `EOF <<<x`. The
  released grammar does this already (`EOF >x` there gives the same tree
  without an error, `EOF <<<x` gives an ERROR only because the here-string
  could not follow); the heredoc scanner matches the delimiter as a prefix
  of the line.

Neither is made worse in kind; each would be its own fix, in the scanner.
