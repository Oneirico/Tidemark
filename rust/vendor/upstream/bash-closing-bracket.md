# tree-sitter-bash: a `]` in the pattern of a removal

**Title:** fix: accept an unmatched `]` in `${name%pattern}`

**Body:**

A `]` with no `[` before it is an ordinary character in a pattern, so this
strips the closing bracket of an IPv6 address:

```sh
echo "${ip%]}" ${ip#*]}   # ERROR at each `]`
```

`bash -n` accepts both. `src/scanner.c` ends a `regex` at a `]` that closes
nothing. Inside an expansion (where the closing `}` is valid too) it is now part
of the pattern, and only the brace ends it; elsewhere nothing changes.

Test: "A closing bracket in a removed pattern" in `test/corpus/literals.txt`.
The corpus passes, and over about 1,100 real shell scripts no file that parsed
clean has a different tree.
