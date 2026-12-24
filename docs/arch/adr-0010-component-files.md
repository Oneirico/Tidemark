# ADR-0010 — Tidemark reads the scripts of component files

**Status:** Accepted
**Date:** 2026-12-24
**Work:** #150

## 1. Context

An `.astro`, `.svelte` or `.vue` file holds scripts, markup and styles. ADR-0003 §2.2
picks a grammar by a file's extension and gives a check the whole file, and no
grammar on §2.4's list reads these. Only their styles were read (ADR-0009), so
a module that only a page imports was reported by `test-only-code` as dead.

## 2. Decision

- **The JavaScript pack claims the three extensions**, and `lang/component.rs`
  gives it the scripts: the file with every other byte a space and every line
  break kept. Positions need no mapping, and no check can take markup for code.
  Such a file is a source file, counted and scored as one, which ADR-0009 §2
  said none with a stylesheet in it was.
- **The blocks are found by hand**, by the scanner that finds `<style>` blocks
  (`lang/markup.rs`). It knows comments, quoted values, and the strings,
  templates and comments of code in `{…}`. No dependency is added.
- **The scripts of one file are one text**, with a `;` between them that only
  the grammar sees. The dialect is the one the blocks name, so a query is
  compiled for the grammar a tree was parsed with, not for the path.
- **A bundled `<script src="./x.ts">` is written in place as an import**, as it
  is one to the bundler.
- **A component keeps its extension in the import graph**, and
  `test-only-code` never reports one: routers and markup use it by name.
- **Markup is not read.** A check that would report a name for having no other
  use searches the markup for the word first.

## 3. Options considered

| Option | Outcome |
|---|---|
| A. A grammar per format (`tree-sitter-astro`, `-svelte`, `-vue`) | Rejected. Three third-party grammars to pin and patch, each of which leaves the script as text to be parsed again. |
| B. One source file per script block | Rejected. Two entries of one path break every map keyed by path, and Svelte's and Vue's blocks share a scope. |
| **C. The scripts in place, the rest blank** | **Accepted.** |

## 4. When to stop

If a check needs what the markup says (which component it renders, what an
expression reads), or two scripts of one file must be told apart (Astro's
server and browser code in `layers`), this record is reopened.

## 5. Amendment 1 — one check reads the markup (#154)

**Status:** Proposed
**Date:** 2026-12-24

§2 says markup is not read. `hidden-unicode` now reads the whole file: it asks
which characters are there, not what the markup says, so it needs no reader of
markup, and a character hidden in a template is as hidden as one in a script.
Which part of the file a character is in decides its severity, and whether the
writing around it can excuse it: in markup it can, in a script's code it cannot.

The same check now reads every text file, not a list of names. Tried on 20
public repositories, a list of the names in #154 would have missed what was
found in Kotlin, Ruby and PHP, which no pack reads; the cost of reading the
rest is in the pull request.

An HTML comment alone on its line waives the line below it. §4 stands: a check
that needs what the markup *means* reopens this record.
