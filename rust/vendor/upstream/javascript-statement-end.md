# tree-sitter-javascript: statements that end without a semicolon, and keywords as names

Two pull requests.

## 1

**Title:** fix: end an import, an export and a bare declaration at a line break

**Body:**

`node --check` accepts each of these; the grammar gives an ERROR or a MISSING `;`:

```js
import { a } from 'x'
(async () => {})()      // read as going on from the import
let argv
[a, argv] = f()
class C {
  #a
  [b] = 1
}
let c = 1
in2(3)                  // read as the operator `in`
```

`scan_automatic_semicolon` never ends a statement before `(` or `[`. That is right
only where an operator can follow. The PR adds an external token, never read, that
is valid where none can (after an import, an export or a declaration without a
value), and ends the statement there. `with {` and `from '` on the next line still
continue an import or export. `in` is the operator only at the end of the word
(tree-sitter-typescript#373 has the same code).

## 2

**Title:** fix: import attributes on re-exports, keywords as exported and attribute names

**Body:**

```jsx
export { default as d } from './d.json' with { type: 'json' };  // #396
export { _null as null };                                       // zod's build has it
<label for="x" class="y" />                                     // #392
```

Tests for both: the corpus cases in `tidemark.txt`. The corpus passes. Over 49,461
real JavaScript files, those with an error went from 59 to 7 and none gained one.
