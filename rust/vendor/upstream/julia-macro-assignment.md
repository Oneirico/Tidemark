# tree-sitter-julia: assignments among a macro call's arguments

**Title:** fix: keep `k=v` inside a macro call that is an operand

**Body:**

A macro call without parentheses takes `k=v` as an argument (Julia's own
parser, `Meta.parse`, reads `p || @m a b=1` as `p || @m(a, b = 1)`). The
grammar lets the `=` escape the call when the call is an operand:

| Source | This grammar | `Meta.parse` |
|---|---|---|
| `p \|\| @m a b=1 c=2` | ERROR | `p \|\| @m(a, b = 1, c = 2)` |
| `p \|\| @m a b=1` | `(p \|\| @m a b) = 1`, no error | `p \|\| @m(a, b = 1)` |

The second is the common one: `x || @warn "…" k=v` reads as an assignment.

`grammar.js`: an assignment among macro arguments is `_macro_assignment`
(aliased to `assignment`), with a precedence above the operator the call is
an operand of, so `=` stays inside the call. Its right side is an
expression, another such assignment, or `_macro_tuple` (aliased to
`open_tuple`) with a precedence above the assignment's, so
`@inline f(x) = a, b` keeps its tuple; a tuple on both sides
(`@m a, b = 1, 2`) is a declared conflict. Because whitespace does not end a
juxtaposition (`1 c`), `p || @m a b=1 c=2` keeps a second reading,
`(p || @m a b=(1 c)) = 2`; `assignment` gets two forms, and the one whose
left side is an operation has a dynamic precedence of -1, which settles that
fork and no other. Outside a macro call `p || b = 1` is still
`(p || b) = 1`, and `x::Int = 1` is unchanged.

Test: "Macro call with keyword arguments after an operator" in the corpus.
Over about 3,000 real Julia files, with the quoted-keyword fix, no file
gained an error, and every clean file whose tree changed was a misread one
of the two fixes corrects.
