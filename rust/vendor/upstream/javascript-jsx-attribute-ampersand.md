# tree-sitter-javascript: a bare `&` in a JSX attribute's string

**Title:** fix: accept a bare `&` before a letter in a JSX attribute's string

**Body:**

A `&` that starts no character reference is text in a JSX attribute's string,
as Babel and TypeScript read it. The grammar takes one only before a character
that is neither a letter nor `#` (#305), so a query string is an ERROR:

```jsx
<a href="?a=1&b=2" />   // ERROR at `&b`
<a title="Q &" />       // the `&` takes the closing quote with it
```

Whether a `&` starts a reference takes lookahead a token's regex has not, so
the two `unescaped_…_jsx_string_fragment` tokens become external tokens
(`_jsx_double_string_fragment`, `_jsx_single_string_fragment`), still aliased to
`string_fragment`. The scanner reads to the closing quote or to a character
reference, in the shape of `html_character_reference`; that check is the one
#388 adds for JSX text.

Test: "A bare ampersand in a JSX attribute's string" in the corpus. The corpus
passes, and over about 6,600 real JavaScript files no file that parsed clean
has a different tree.

tree-sitter-typescript has a scanner of its own: until it has the two tokens
as well (in `common/scanner.h` and its `externals`), it cannot take this
version of the JavaScript grammar.
