# tree-sitter-typescript, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-typescript) at
`75b3874` (master, 2025-01-30; release 0.23.2), with three fixes that are open
upstream as pull requests and not yet merged, one of ours since opened upstream
as #384, two of ours of Tidemark #110 (one that upstream has an open PR
for, one drafted for upstream and not yet opened there), two of #174 and
those of #205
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
| #365 (another tree, see below; Tidemark #174) | type arguments on an import type: `import("m").Doc<string>` |
| — (ours, Tidemark #174); [draft](../upstream/javascript-jsx-attribute-ampersand.md) | a bare `&` in a JSX attribute's string: `<a href="?a=1&b=2">` |

| — (ours, #205); issue #377 | a member named `abstract`: `abstract?: string` |
| — (ours, #205); issue #369 | a class member named `accessor`, and `static accessor x` |
| — (ours, #205); issue #373 | a name such as `in_point` on the line after one without a semicolon |
| — (ours, #205); issue #378 | a tuple label that is a type's word: `[string: string]` |
| — (ours, #205); issue #391 | `export default abstract class { }` |
| — (ours, #205); issue #389 | `export … from './d.json' with { type: 'json' }` |
| — (ours, #205) | `interface A<out O, in I>`, `export default function (): T;`, `keyof readonly any[]` |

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

For an import type's arguments (#174), `generic_type`'s name may be the import's
`member_expression`, so `import("m").Doc<string>` is a type like `m.Doc<string>`
wherever one stands. PR #365 (by elecnix; it fixes issue #322) puts the
arguments inside the `member_expression` instead; it also takes
`import("m").Doc<string>.X`, which TypeScript does not, and that is an error
here. After `as`, the released grammar gave no error but read
`x as import("m").Doc<T>` as `(x as import("m").Doc)<T>`; it is now a type.

For `&` in an attribute's string (#174), `common/define-grammar.js` overrides
the JavaScript grammar's `_jsx_string`, whose text `common/scanner.h` now
reads, as in `vendor/tree-sitter-javascript`.

Nothing else differs from upstream: the changes are in
`common/define-grammar.js`, `common/scanner.h` and `test/corpus/`, and
`*/src/` is generated. Over 4,000 TypeScript and TSX files on the machine the
#110 patches were made on, 3 TSX files with a syntax error now parse clean and
no clean file has a different tree. For #174, over 16,367 files of public
repositories, 123 with a syntax error now parse clean; of the 16,212 clean ones,
3 have a different tree, each `x as import("m").Doc<T>` as above.

For #205 (all in `common/define-grammar.js` but `in_point`, in
`common/scanner.h`): over 35,289 `.ts` files of public repositories and
installed packages, 790 had a syntax error and 84 have one now; over 9,901
`.tsx` files, 2 and 2. None gained one, and none of the 25,601 compared tree by
tree has a different one. The parser grows by 3 %.

## Known gaps

`global { … }` inside a declared module, without `declare`, is an error: most of
the 84 above.


A `using` declaration in a `for … of` head (`for (using r of rs)`) is valid
TypeScript and a syntax error here, before #110 and after; the JavaScript
grammar has the form, the TypeScript one does not. Not fixed here.

## Regenerating

With the tree-sitter CLI 0.25.10 (`cargo install tree-sitter-cli --version 0.25.10 --locked`)
and tree-sitter-javascript v0.23.1 checked out as
`node_modules/tree-sitter-javascript` next to `common/`:

    (cd typescript && tree-sitter generate --abi 14) && (cd tsx && tree-sitter generate --abi 14)
    tree-sitter test

The repository's root `package.json` declares ES modules, which `grammar.js`
is not, so generate in a copy of this directory outside the repository and
copy `*/src/` back. Up to #174, `src/` was generated with 0.24.7. For #205,
v0.23.1's `grammar.js` was rebuilt from v0.25.0's instead of fetched; with it
the unpatched copy gives every rule of the `grammar.json` it had. The CLI caches each compiled grammar by name: comparing two copies needs
`TREE_SITTER_LIBDIR` set apart for each.

## Leaving

When upstream releases these fixes, depend on the release again and delete this
directory. `lang::tests::current_typescript_parses_clean`,
`an_import_type_with_arguments_is_a_generic_type`,
`using_is_a_name_outside_a_declaration`,
`a_bare_ampersand_in_jsx_text_is_text`,
`a_bare_ampersand_in_a_jsx_attribute_is_text` and `lang::tests_js_forms` hold the constructs, so the release
can be judged by running them.
