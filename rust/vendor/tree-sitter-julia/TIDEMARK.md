# tree-sitter-julia, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-julia) at `v0.23.1`,
the latest release on crates.io, with two fixes of ours (Tidemark #110),
drafted for upstream and not yet opened there ([`../README.md`](../README.md)
tracks them). Upstream's v0.25.0 tag has neither fix and changes
trees Tidemark's checks read, so it is no way out. The released grammar reads
this valid Julia as a syntax error, or as the wrong tree, so Tidemark's
`parse` check reported working files as broken (ADR-0003 §5).

| Form | Released grammar | Julia (`Meta.parse`) |
|---|---|---|
| `p \|\| @m a b=1 c=2` | ERROR | `p \|\| @m(a, b = 1, c = 2)` |
| `p \|\| @m a b=1` | `(p \|\| @m a b) = 1`, no error | `p \|\| @m(a, b = 1)` |
| `f(x, :for)`, `[:quote]`, `[:begin, :x]` | ERROR | a quoted symbol |
| `return a, :end` (in a block) | a bare `:`, then the block's `end`, no error | a quoted symbol |

## The patch

- `grammar.js`, macro arguments: an assignment among them is
  `_macro_assignment` (aliased to `assignment`), with a precedence above the
  operator the macro call is an operand of, so `=` stays inside the call. Its
  right side is an expression, another such assignment, or `_macro_tuple`
  (aliased to `open_tuple`), whose precedence is above the assignment's, so
  `@inline f(x) = a, b` keeps its tuple as `assignment` does; a tuple on both
  sides (`@m a, b = 1, 2`) is a declared conflict. Whitespace does not end a
  juxtaposition in this grammar (`1 c`), so `p || @m a b=1 c=2` keeps a
  second reading, `(p || @m a b=(1 c)) = 2`; `assignment` now has two forms,
  and the one whose left side is an operation carries a dynamic precedence of
  -1, which settles that fork and no other (a fork is the only place dynamic
  precedence counts). Outside a macro call, `p || b = 1` is still
  `(p || b) = 1`, and `x::Int = 1` is what it was. Upstream: no issue;
  draft [`../upstream/julia-macro-assignment.md`](../upstream/julia-macro-assignment.md).
- `grammar.js` and `src/scanner.c`, quoted keywords: `:for` was an internal
  token, which lost to the keyword `for` wherever `for` could also follow a
  bare `:` (a comprehension in an argument list; `quote` in a matrix row).
  Lexical precedence does not reach a keyword, so the scanner now lexes it
  (`_quoted_keyword`): a whole word from the grammar's `KEYWORDS`, or `begin`,
  straight after the `:`. `:format` is still `:format`, and in error recovery
  a keyword is a keyword. Upstream: issue tree-sitter-julia#104; draft
  [`../upstream/julia-quoted-keyword.md`](../upstream/julia-quoted-keyword.md).
- `test/corpus/tidemark.txt`: the forms above.

`src/parser.c` and `src/grammar.json` are generated; nothing else differs from
upstream. Only what the crate packages is kept here, with upstream's licence
(the crate omits it) and the corpus.

Checked: upstream's corpus passes (62 of 62, the 60 upstream and the two
added). Over 3,000 Julia files on the machine it was made on, 4 files with a
syntax error now parse clean, and 17 clean files have a different tree, every
one a misread the released grammar made without an error: `return a, :end`
read as a bare `:` and the block's `end`, or `x || @warn "…" k=v` read as an
assignment to `x || @warn "…" k`. No clean file gained an error.

## Known gaps

`a[begin+1:end]` is valid Julia and a syntax error here, before #110 and after.

## Regenerating

With the tree-sitter CLI 0.24.4 (`npx tree-sitter-cli@0.24.4`), in a copy of
this directory outside the repository (the root `package.json` declares ES
modules, which `grammar.js` is not):

    tree-sitter generate
    tree-sitter test

and copy `src/` back. Regenerating the unpatched v0.23.1 this way reproduces
upstream's `src/` byte for byte. The CLI caches each compiled grammar by
name: comparing two copies needs `TREE_SITTER_LIBDIR` set apart for each.

## Leaving

When upstream releases a fix for these forms, depend on the release again and
delete this directory. `lang::julia::tests` holds the forms, so the release can
be judged by running them against it.
