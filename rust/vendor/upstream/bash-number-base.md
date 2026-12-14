# tree-sitter-bash: a base prefix before a simple expansion

**Title:** fix: accept `$name` after a base prefix, `$((10#$d))`

**Body:**

The bash manual (*Arithmetic Evaluation*) reads `base#n` with `n` expanded
first, so `d=08; echo $((10#$d))` prints 8; it is the usual way to read a
zero-padded number. `number` already takes `${d}` and `$(…)` after `10#`,
but not `$d`, so the form parses with an ERROR node (#351).

`grammar.js`: `number`'s based form takes `simple_expansion` beside
`expansion` and `command_substitution`, and the value must follow the `#`
directly: a zero-width external token, `_immediate_base_value`, which
`src/scanner.c` returns only when the next character is `$`. Test:
"Arithmetic base notation with a variable" in `test/corpus/literals.txt`.

Fixes #351.

**The defects #377 was closed for.** #377 made the first half of this change
and was closed because `echo 16#` at the end of a line, followed by `$cmd`
on the next, became one `number` spanning both lines, and `case 16# $h in`
was accepted. The released grammar already did this for the braced and
command-substitution forms, because whitespace between `16#` and its value
is skipped:

```
echo 16#\n${cmd}     → (command … argument: (number (expansion (variable_name))))
echo 16# $(x)        → (command … argument: (number (command_substitution …)))
```

The guard fixes all three forms: bash reads `16#` then a blank as a word of
its own, and so does the grammar now. `echo 16#` then `$cmd` on the next
line, `$((16# $h))` and `case 16# $h in` each give an error, as `bash -n`
does, while `$((10#$d))`, `$((16#${h}))` and `$((16#$(x)))` are numbers.
Over about 5,000 real shell scripts, no file gained or lost an error and no
clean file has a different tree; add the error cases to the corpus if you
want them held there.
