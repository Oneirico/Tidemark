# tree-sitter-javascript: `using` as a plain name

**Title:** fix: parse `using` as an identifier outside a `using` declaration

**Body:**

Since `using` declarations were added (v0.25.0), `using` read where a name
fits starts a declaration, so valid JavaScript parses with an ERROR:

```js
using(x);        // ERROR: a call to a function named `using`
using[a] = b;    // ERROR
```

`using` is not reserved (the Explicit Resource Management proposal makes it a
keyword only before a binding identifier on the same line), and Node, Babel
and TypeScript accept both.

`grammar.js`:

- `using` joins `_reserved_identifier`, so it is a name where a name fits.
- A `using` declaration's declarator is `_using_declarator`, aliased to
  `variable_declarator`, so its tree is unchanged. It takes a name and never
  a pattern, as the proposal does: there is no destructuring `using`, so
  `using [a] = b` is an assignment to `using[a]`, and no new conflict is
  needed.

Test: "Using as a plain name" in the corpus. The corpus passes, and over
about 2,500 real JavaScript files no file that parsed clean has a different
tree.
