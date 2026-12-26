# tree-sitter-typescript: valid forms that parse with an ERROR

**Title:** fix: members named `abstract` and `accessor`, variance, type words as tuple labels and more

**Body:**

TypeScript accepts each of these; the grammar gives an ERROR:

```ts
interface P { abstract?: string }                          // #377
class C { accessor() {}; static accessor x = 1 }           // #369
type A = [string: string, readonly: boolean];              // #378
export default abstract class { }                          // #391
export * from './d.json' with { type: 'json' };            // #389
interface Box<in out T> {}
export default function (a: number): string;
type K = { [K in keyof readonly any[]]?: boolean };
interface R {
  a: string
  in_point: number                                         // #373
}
```

All but the last are in `common/define-grammar.js`; #373 is one condition in
`common/scanner.h`. One new conflict, between a tuple label and a predefined type,
which the `:` after it settles.

Tests: one corpus case for each. The corpus passes. Over 35,289 real `.ts` files,
those with an error went from 790 to 84 and none gained one; no clean file's tree
changed.
