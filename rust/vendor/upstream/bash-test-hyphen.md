# tree-sitter-bash: a lone `-` in a test

**Title:** fix: accept a lone `-` as the right side of `=` in a test

**Body:**

```sh
[ "$file" = - ] && file=/dev/stdin   # MISSING `]`
```

`-` alone is a word, the usual name for standard input (#349, item 4). The
grammar reads it as the unary operator and then lacks its operand.
`binary_expression` now takes the `-` token right of `=`, aliased to `word`. Where
an operand follows, it is the operator as before, so `[ "$a" = -1 ]` and
`[ "$a" = - -o "$b" = x ]` keep their trees.

Test: "Test command comparing with a lone hyphen" in `test/corpus/commands.txt`.
The corpus passes, and over about 1,100 real shell scripts no file that parsed
clean has a different tree.
