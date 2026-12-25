# tree-sitter-javascript, as Tidemark builds it

The official grammar (github.com/tree-sitter/tree-sitter-javascript) at
`44c892e` (tag v0.25.0, the latest release), with three fixes of ours (Tidemark #110,
#174): two drafted for upstream and not yet opened there, one that upstream has
an open PR for ([`../README.md`](../README.md) tracks them). The released grammar reads this valid
JavaScript as a syntax error, so Tidemark's `parse` check reported working
files as broken (ADR-0003 §5).

| Form | Released grammar |
|---|---|
| `using(x)`, a call to a function named `using` | ERROR: `using` read as the start of a declaration |
| `<a>Roles & access</a>` | ERROR at a `&` that starts no character reference |
| `<a href="?a=1&b=2">` (Tidemark #174) | ERROR at a `&` before a letter or a `#` in an attribute's string |

## The patch

- `grammar.js`: `using` joins `_reserved_identifier`, so it is a name where a
  name fits. A `using` declaration's declarator is `_using_declarator`
  (aliased to `variable_declarator`, so its tree is unchanged), which takes a
  name and never a pattern: the spec has no destructuring `using`, so
  `using [a] = b` is an assignment to `using[a]`, and the grammar needs no new
  conflict. Upstream: no issue; draft
  [`../upstream/javascript-using-name.md`](../upstream/javascript-using-name.md).
- `src/scanner.c`: JSX text ran to the first `&` and left it to
  `html_character_reference`. It now reads ahead at a `&`: a reference (the
  same shape as that token) ends the text before it; anything else is text,
  as Babel and TypeScript read it. The same patch is in
  `vendor/tree-sitter-typescript/common/scanner.h`. Upstream: PR
  tree-sitter-javascript#388 makes the same fix (issue #366), open.
- `grammar.js` and `src/scanner.c`: the text of a JSX attribute's string was a
  regex, which cannot look past a `&`; it is now the scanner's
  (`_jsx_double_string_fragment`, `_jsx_single_string_fragment`, aliased to
  `string_fragment` as before), up to the closing quote or a character
  reference (#174). A `&` before the closing quote no longer takes the quote.
  The same patch is in `vendor/tree-sitter-typescript`. Upstream: no issue;
  draft [`../upstream/javascript-jsx-attribute-ampersand.md`](../upstream/javascript-jsx-attribute-ampersand.md).
- `test/corpus/tidemark.txt`: the forms above.

`src/parser.c` and `src/grammar.json` are generated; nothing else differs
from upstream. Only what the crate packages is kept here (with the corpus).

Checked: upstream's corpus passes (119 of 119, the 116 upstream and the three
added). Over 2,500 JavaScript files on the machine it was made on, no clean
file has a different tree; nor, for #174, has any of 6,611 clean ones in public
repositories.

## Regenerating

With the tree-sitter CLI 0.25.8, the version upstream generated v0.25.0 with
(`npx tree-sitter-cli@0.25.8`), in a copy of this directory outside the
repository (the root `package.json` declares ES modules, which `grammar.js` is
not):

    tree-sitter generate
    tree-sitter test

and copy `src/` back. Regenerating the unpatched v0.25.0 this way reproduces
upstream's `src/` byte for byte. The CLI caches each compiled grammar by
name: comparing two copies needs `TREE_SITTER_LIBDIR` set apart for each.

## Leaving

When upstream releases a fix for these forms, depend on the release again and
delete this directory. `lang::tests::using_is_a_name_outside_a_declaration`
`a_bare_ampersand_in_jsx_text_is_text` and
`a_bare_ampersand_in_a_jsx_attribute_is_text` hold the forms, so the release can
be judged by running them against it.
