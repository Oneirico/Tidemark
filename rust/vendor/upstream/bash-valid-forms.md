# tree-sitter-bash: more valid forms

Several fixes, best opened one by one. `<>` is in PR #368 already, and
`<<EOF;` in PRs #355 and #356. Each passes `bash -n` and is an error in
v0.25.1; the test for each is in `test/corpus/`.

```sh
{ read -r a; } <<<"$x"                  # also ( … ), for, case
python3 - <<'PY' &                      # and `cat <<EOF; wait`
exec 3<>"/dev/tcp/127.0.0.1/$port"
echo $((0x${b}))
case "$o" in *"a b"*"c d"*) ls ;; esac
A="${1:?usage: x \"<a/b>\"}"
x=${X/]/y}
[[ $s = - && -n $t ]]
[ -w ~ ]
[ "$a" \< "$b" ]
```

- `redirected_statement` takes a `herestring_redirect` after `if` and `while`
  only; the other compound commands take one too.
- A heredoc's line may end with `&` or `;`, with a statement after it. In the
  scanner an unquoted delimiter ends at an operator, so `<<EOF;` is `EOF`.
- `<>` joins the file redirects.
- `0x` straight before an expansion is a number in arithmetic.
- `_extglob_blob` repeats its pattern and quoted part.
- The scanner's expansion word takes `\"`, and reads escapes in pairs. It also
  skipped the first backslash of `\\`, so that `${s/a/\\n}`'s word was `\n`.
- `${X/…}` takes a `]` that closes nothing, as `${X%…}` should.
- A lone `-` before a blank is a word, not the start of a regex that then takes
  `&&`; a lone `~` after a test operator is a word; `\<` and `\>` compare.

Over about 1,100 real shell scripts, ten with an error now parse clean, none
gained one, and the only other trees that differ are words that now start at
their backslash.
