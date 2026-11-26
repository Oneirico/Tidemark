# tree-sitter-typescript, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-typescript) at
`75b3874` (master, 2025-01-30; release 0.23.2), with three fixes that are open
upstream as pull requests and not yet merged, and one of ours, since opened upstream as #384. The released grammar reads this
valid TypeScript as a syntax error, so Tidemark's `parse` check reported
compiling files as broken (ADR-0003 §5).

| Upstream PR | Fixes |
|---|---|
| #358 | `export type * from` and `export type * as Name from` |
| #382 | type arguments on a tagged template: `` sql<T>`…` `` |
| #383 | `import(…)` and `typeof import(…)` as the first type argument |
| #384 (ours) | `import('m').T` as a primary type: `import('m').T[]`, `keyof import('m').T` (upstream issue #352) |

#382 and #383 both add to `conflicts` in `common/define-grammar.js`; both
additions are kept. Ours moves the two `import(…)` type forms from `type` into
`primary_type`. Nothing else differs from upstream: the change is in
`common/define-grammar.js` and `test/corpus/`, and `*/src/` is generated.

## Known gaps

`using` as a variable name (`const using = …`) is valid TypeScript but parses as
the start of a `using` declaration. Found once in a scan of a large TypeScript repository;
not fixed here.

## Regenerating

With the tree-sitter CLI 0.24.7 (`cargo install tree-sitter-cli --version 0.24.7 --locked`)
and tree-sitter-javascript v0.23.1 checked out as
`node_modules/tree-sitter-javascript` next to `common/`:

    (cd typescript && tree-sitter generate) && (cd tsx && tree-sitter generate)
    tree-sitter test

## Leaving

When upstream releases these fixes, depend on the release again and delete this
directory. `lang::tests::current_typescript_parses_clean` holds the three
constructs, so the release can be judged by running it.
