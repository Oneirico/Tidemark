# tree-sitter-rust: valid forms that parse with an ERROR

**Title:** fix: parse empty generic lists, a leading lifetime bound and four more forms

**Body:**

`rustc` accepts each of these; the grammar gives an ERROR:

```rust
fn g<>(c: &C<>) { g::<>() }          // empty parameter and argument lists
type F = dyn 'static + Fn(u8);       // a lifetime first among the bounds
type Hours = RangedI8<-25, 25>;      // a negative constant argument
x as *const Gray::<T>;               // a turbofish in a type
fn f() where (): Same<T> {}          // a unit type in a where clause
match k { raw @ (A | B) => raw }     // `raw` is an ordinary name here
str!["a"]                            // a macro with a primitive type's name
```

The first two are in the list of #229; the last is #322.

Each is a small change to its rule in `grammar.js` and needs no new conflict.
The parser grows by under 2 %.

Test: one corpus case for each. With the fixes of #271, #281, #282, #312, #317
and #319, over the 25,530 Rust files of a cargo registry, files with an error
went from 2,107 to 95 and none gained one; the clean files' trees are the same
but for `where (): …`, which was a tuple type with a missing name.
