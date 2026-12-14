# tree-sitter-bash: a base prefix before a simple expansion

**Title:** fix: accept `$name` after a base prefix, `$((10#$d))`

**Body:**

The bash manual (*Arithmetic Evaluation*) reads `base#n` with `n` expanded
first, so `d=08; echo $((10#$d))` prints 8; it is the usual way to read a
zero-padded number. `number` already takes `${d}` and `$(…)` after `10#`,
but not `$d`, so the form parses with an ERROR node (#351).

`grammar.js`: `number`'s based form takes `simple_expansion` beside
`expansion` and `command_substitution`. Test: "Arithmetic base notation with
a variable" in `test/corpus/literals.txt`.

Fixes #351.

**A defect it shares with the released grammar.** #377 made the same change
and was closed because `echo 16#` at the end of a line, followed by `$cmd`
on the next, becomes one `number` spanning both lines, and `case 16# $h in`
is accepted. The released grammar already does this for the braced and
command-substitution forms, because the value after `N#` is a separate token
and whitespace between them is skipped:

```
echo 16#\n${cmd}     → (command … argument: (number (expansion (variable_name))))
echo 16# $(x)        → (command … argument: (number (command_substitution …)))
```

So this change carries an existing behaviour to one more form rather than
introducing one. Making the value immediate for all three (a `$` and `${`
that may not follow whitespace in this position) fixes the defect for every
form; it is a separate change, and either order works.
