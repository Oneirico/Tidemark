# tree-sitter-typescript, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-typescript) at
`75b3874` (master, 2025-01-30; release 0.23.2), with three fixes that are open
upstream as pull requests and not yet merged, one of ours since opened upstream
as #384, and two of ours (Tidemark #110): one that upstream has an open PR
for, and one drafted for upstream and not yet opened there
([`../README.md`](../README.md) tracks them). The released grammar
reads this valid TypeScript as a syntax error, so Tidemark's `parse` check
reported compiling files as broken (ADR-0003 §5).

| Upstream PR | Fixes |
|---|---|
| #358 | `export type * from` and `export type * as Name from` |
| #382 | type arguments on a tagged template: `` sql<T>`…` `` |
| #383 | `import(…)` and `typeof import(…)` as the first type argument |
| #384 (ours) | `import('m').T` as a primary type: `import('m').T[]`, `keyof import('m').T` (upstream issue #352) |
| — (ours, Tidemark #110); issue #380, [draft](../upstream/typescript-using-name.md) | `using` as a plain name: `using(x)`, `g(using)`, `using + 1` |
| #371 (the same fix, not ours; Tidemark #110) | a `&` in JSX text that starts no character reference: `<a>Roles & access</a>` |

#382 and #383 both add to `conflicts` in `common/define-grammar.js`; both
additions are kept. #384 moves the two `import(…)` type forms from `type` into
`primary_type`.

For `using`, `common/define-grammar.js` adds `using` to `_reserved_identifier`
and splits `assignment_expression`: the `using` form takes an identifier on the
left, not a pattern or a parenthesized expression, so `using (x)` can no longer
start one and `using(x)` is a call. `using x = f()` keeps its tree.

For `&`, `common/scanner.h`: JSX text ran to the first `&` and left it to
`html_character_reference`, so a `&` that starts none was an error. The
scanner now reads ahead at a `&`: a reference (the same shape as the token)
ends the text before it; anything else is text, as TypeScript and Babel read
it. The same patch is in `vendor/tree-sitter-javascript`.

Nothing else differs from upstream: the changes are in
`common/define-grammar.js`, `common/scanner.h` and `test/corpus/`, and
`*/src/` is generated. Over 4,000 TypeScript and TSX files on the machine the
#110 patches were made on, 3 TSX files with a syntax error now parse clean and
no clean file has a different tree.

## Known gaps

A `using` declaration in a `for … of` head (`for (using r of rs)`) is valid
TypeScript and a syntax error here, before #110 and after; the JavaScript
grammar has the form, the TypeScript one does not. Not fixed here.

## Regenerating

With the tree-sitter CLI 0.24.7 (`cargo install tree-sitter-cli --version 0.24.7 --locked`)
and tree-sitter-javascript v0.23.1 checked out as
`node_modules/tree-sitter-javascript` next to `common/`:

    (cd typescript && tree-sitter generate) && (cd tsx && tree-sitter generate)
    tree-sitter test

The repository's root `package.json` declares ES modules, which `grammar.js`
is not, so generate in a copy of this directory outside the repository and
copy `*/src/` back. On the machine the #110 patches were made on, 0.24.7's
`tree-sitter test` failed on a missing file; 0.25.10's ran the corpus (125 of
125). The CLI caches each compiled grammar by name: comparing two copies needs
`TREE_SITTER_LIBDIR` set apart for each.

## Leaving

When upstream releases these fixes, depend on the release again and delete this
directory. `lang::tests::current_typescript_parses_clean`,
`using_is_a_name_outside_a_declaration` and
`a_bare_ampersand_in_jsx_text_is_text` hold the constructs, so the release
can be judged by running them.
