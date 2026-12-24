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
