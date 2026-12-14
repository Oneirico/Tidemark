# tree-sitter-typescript: `using` as a plain name

**Title:** fix: parse `using` as an identifier outside a `using` declaration

**Body:**

Fixes #380: `using` read where a name fits starts a declaration, so
`f(a, using, b)`, `x = using;`, `const [a, using] = f()`, `using(x)` and
`using + 1` parse with an ERROR. `tsc` accepts each.

`common/define-grammar.js`:

- `using` joins `_reserved_identifier`.
- `assignment_expression` is split: the `using` form takes an identifier on
  the left, not a pattern or a parenthesized expression, so `using (x)` can
  no longer start one and `using(x)` is a call. `using x = f()` and
  `await using y = g()` keep their trees.

Test: `using(x)`, `g(using)`, `using.a = 1` and `using x = f()` in the
corpus. Before opening, add #380's `f(a, using, b)`, `x = using;` and
`const [a, using] = f()`, which this change also parses clean. The corpus
passes, and over about 4,000 real TypeScript and TSX files no file that
parsed clean has a different tree.

Not in this change: `for (using r of rs)`, which the JavaScript grammar
has and this one does not.
