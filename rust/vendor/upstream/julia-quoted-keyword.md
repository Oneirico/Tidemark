# tree-sitter-julia: quoted keywords

**Title:** fix: lex a quoted keyword, `:for`, `:begin`, `:end`, in the scanner

**Body:**

Fixes #104. `:for` is an internal token, which loses to the keyword `for`
wherever `for` may also follow a bare `:` (a comprehension in an argument
list; `quote` in a matrix row). So valid Julia reads wrong:

| Source | This grammar | `Meta.parse` |
|---|---|---|
| `f(x, :for)`, `[:quote]`, `[:begin, :x]` | ERROR | a quoted symbol |
| `return a, :end` (in a block) | a bare `:`, then the block's `end`, no error | a quoted symbol |

Lexical precedence does not reach a keyword, so `grammar.js` and
`src/scanner.c` move the token into the scanner (`_quoted_keyword`): a whole
word from the grammar's `KEYWORDS`, or `begin`, straight after the `:`.
`:format` is still `:format`, and in error recovery a keyword is a keyword.

Test: "Quoted keywords as arguments" in the corpus. Over about 3,000 real
Julia files, with the macro-assignment fix, no file gained an error, and
every clean file whose tree changed was a misread one of the two fixes
corrects.

Not in this change: `a[begin+1:end]`, still an error.
