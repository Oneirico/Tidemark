# ADR-0009 — Tidemark reads stylesheets with a reader of its own

**Status:** Accepted
**Date:** 2026-12-24
**Deciders:** The owner (Oneirico)
**Work:** #141

## 1. Context

`style-literals` read style objects in JavaScript only, while most sites keep
their sizes and colours in stylesheets. What it asks of one is shallow: each
declaration in a rule, its value and its line. ADR-0003 §2.4 lets a dependency
in only by a decision; its §7 read Markdown by hand for the same reason.

## 2. Decision

**A hand-written reader, `lang/stylesheet`, and no new dependency.**

- It reads `.css` files and the `<style>` blocks of `.html`, `.astro`,
  `.svelte` and `.vue` files: comments, strings, `url(…)`, brackets and
  blocks, which is what tells a declaration from a selector. It is one pass
  over the text.
- It is not a pack. A stylesheet has no functions, imports or tests, so no
  code check sees one, and it is in no count of source files. There is no
  `parse` finding for it: a browser recovers from any CSS, and so does this.
- `.scss`, `.sass`, `.less` and `<style lang="scss">` are not read: variables,
  maps and arithmetic decide what is a token there, and this reader knows none.

## 3. Options considered

| Option | Outcome |
|---|---|
| A. `tree-sitter-css`, with `tree-sitter-html` for the blocks (MIT) | Rejected. Two more grammars on the runtime's ABI, and Astro, Svelte and Vue would each need a third party's. |
| B. `lightningcss` or `cssparser` | Rejected. MPL-2.0, which ADR-0003 §2.4 does not allow, and a parser of every property for a check that reads names and values. |
| **C. A hand-written reader** | **Accepted.** About 350 lines of code, and it agreed with PostCSS on the stylesheets it was tried on. |

## 4. When to stop

If a check needs selectors, the cascade or a preprocessor's values, or the
reader passes 600 lines, this record is reopened and option A is weighed again.

## 5. Amendment 1 — what a token is (#146)

**Date:** 2026-12-24

`style-literals` names the token a value equals, and finds one nothing defines.
Both need more than §2's names and values, and §4 says a check that needs
selectors reopens this record. Option A was weighed again and is still
rejected, for the reasons in §3: neither rule needs the cascade.

- The reader now says one thing of a rule's prelude: whether it is for the
  whole page (`:root`, `html`, `body`, `:host`, `@theme`, outside any
  condition). It matches those words and parses no selector.
- Which names a file defines is asked of any text, `.scss` and server code
  included, by a search for `--name` outside `var(…)`. It errs towards
  "defined". No preprocessor's value is read.

§4 stands. A rule that has to know *where* a token applies needs selectors,
and is not covered by this.

## 6. Amendment 2 — CSS in strings of code (#151)

**Status:** Proposed
**Date:** 2026-12-24

§2 names the files the reader reads. CSS is also written in the template
strings of JavaScript and TypeScript, and three things had to be decided.

- **The import says which tag is a style library's**, from a list in the
  JavaScript pack, never the name `css` or `styled` alone. In the
  local repositories every `` css` `` was the end of a file's name in backticks. A tag
  a repository exports from its own module is missed; following it would need
  every file's exports.
- **A `${…}` makes the whole declaration it is in not typed by hand.** The
  reader is given the string with each `${…}` blanked byte for byte, so rows
  hold and no value is worked out.
- **A `<style>` in a string of HTML is read, unless it is an e-mail's.** Of the
  real cases, pages and reports are rendered by a browser, printed or not, where
  `var()` works. Mail clients drop it. An e-mail is known by rules only one has
  (`mso-`, `.ExternalClass`, `#outlook`).

The pack finds the strings; the reader stays one pass, with no selector parsed.
A library's template differs in two ways: it may declare outside a rule, and
`//` begins a comment. §4 stands.
