# tree-sitter-rust, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-rust) at `77a3747` (tag
v0.24.2, 2026-03-27; the latest release, as crates.io ships it), with the fixes
below ([`../README.md`](../README.md) tracks them). The released grammar reads
this valid Rust as a syntax error, so Tidemark's `parse` check reported
compiling files as broken (ADR-0003 §5; Tidemark #204).

| Form | Upstream |
|---|---|
| `S { a, #[cfg(unix)] b }`, an attribute on a field of a struct pattern | PR #319, the same fix |
| `extern "C" { pub type F; }`, as `wasm_bindgen` reads it | PR #281, the same fix |
| `struct S<T> where T: Copy;` | PR #271, the same fix |
| `\|a, b,\| a`, a trailing comma after a closure's parameters | PR #282; ours also refuses `\|,\|` |
| `a as u32 <= b` | PR #312, the same fix |
| `m!(a ~ b)`, a `~` in a macro's tokens | PR #317 |
| `str!["a"]`, a macro named as a primitive type | issue #322 |
| `dyn 'static + Fn()`, a lifetime first among the bounds | in issue #229's list; ours |
| `C<>`, `g::<>()`, `fn g<>()`, empty generic lists | in issue #229's list; ours |
| `R<-25, 25>`, a negative constant argument | ours |
| `x as *const Gray::<T>`, a type with a turbofish | ours |
| `where (): Same<T>` | ours |
| `raw @ (A \| B)`, a captured pattern named by a word that is reserved in places | ours |

## The patch

All of it is in `grammar.js`, one line or two a form, each with its comment.
`test/corpus/tidemark.txt` holds the forms (the crate has none of upstream's
corpus). `src/` is generated; nothing else differs from upstream.

Left as they are: `safe fn` in an `unsafe extern` block (PR #256 makes `safe` a
keyword), `parse::<raw>()`, `try!(…)`, and a `$` alone among a macro's tokens.

Checked: over the 25,530 Rust files of the crates in a cargo registry, 2,107 had
a syntax error and 95 have one now; none gained one. Of the clean ones, 18 have
a different tree, each at `where (): …`: the released grammar read a tuple type
with a missing name (no error node), the patched one a unit type.

## Regenerating

With the tree-sitter CLI 0.25.10 (`cargo install tree-sitter-cli --version
0.25.10 --locked`), in a copy of this directory outside the repository (the root
`package.json` declares ES modules, which `grammar.js` is not):

    tree-sitter generate
    tree-sitter test

and copy `src/` back. Regenerating the unpatched v0.24.2 this way gives
upstream's `parser.c` but for the header's and the metadata's version, and a
newer `tree_sitter/array.h`. The CLI caches each compiled grammar by name:
comparing two copies needs `TREE_SITTER_LIBDIR` set apart for each.

## Leaving

When upstream releases the fixes, depend on the release again and delete this
directory. `lang::rust::tests` holds the forms, and the broken code nearest to
them, so the release can be judged by running it.
