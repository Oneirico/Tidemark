# tree-sitter-go, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-go) at `1547678` (tag
v0.25.0, 2025-08-29; the latest release, as crates.io ships it), with one fix
that is open upstream as a pull request and not yet merged
([`../README.md`](../README.md) tracks it). The released grammar reads this
valid Go as a syntax error, so Tidemark's `parse` check reported compiling
files as broken (ADR-0003 §5, §8.4; Tidemark #174).

| Form | Released grammar |
|---|---|
| `new(2)`, `new("a")`, `new(x + 1)`, `new(f("a"))` (Go 1.26) | ERROR: the first argument of `new` must be a type |

## The patch

- `grammar.js`: the first argument of `new` and `make` (`special_argument_list`)
  is a type or an expression, the type preferred where it can be both, so
  `new(T)`, `new(pkg.T)` and `make([]int, 2)` keep their trees. Upstream: PR
  tree-sitter-go#202, whose fix this is, by jhoward321 (issue #201).
- `test/corpus/tidemark.txt`: the forms above, and types that must stay types.

`src/parser.c` and `src/grammar.json` are generated; nothing else differs from
upstream. Only what the crate packages is kept here, with the corpus above
(the crate has none of upstream's).

`make(2)` is no syntax error either, as to gofmt: the compiler rejects it.

Checked: over 1,175 Go files of public repositories, 68 with a syntax error, all
clean to gofmt, now parse clean. Of the 1,107 clean ones, 6 have a different
tree, each at `new(true)` or `new(false)`: the released grammar read a type of
that name.

## Regenerating

With the tree-sitter CLI 0.25.8, the version upstream generated v0.25.0 with
(`npx tree-sitter-cli@0.25.8`, or `cargo install tree-sitter-cli --version
0.25.8 --locked`), in a copy of this directory outside the repository (the root
`package.json` declares ES modules, which `grammar.js` is not):

    tree-sitter generate
    tree-sitter test

and copy `src/` back. Regenerating the unpatched v0.25.0 this way reproduces
upstream's `src/` byte for byte. The generated parser is ABI 15. The CLI caches
each compiled grammar by name: comparing two copies needs `TREE_SITTER_LIBDIR`
set apart for each.

## Leaving

When upstream releases the fix, depend on the release again and delete this
directory. `lang::go::tests::new_takes_a_value_or_a_type` and
`a_broken_new_is_still_an_error` hold the forms, so the release can be judged by
running them against it.
