# Vendored grammars

Six grammars are built from patched copies here, because the released ones
read valid code as a syntax error and Tidemark's `parse` check then reported
working files as broken (ADR-0003 §5). Each directory's `TIDEMARK.md` says
what was patched, how to regenerate it and when to drop it. This file tracks
where each patch stands upstream, so the next grammar bump knows what it can
drop (#96).

Checked 2026-12-14; Go, Rust, and the patches of #174 and #205, 2026-12-25. No grammar has released since the commit vendored here:

| Grammar | Vendored | Upstream's latest release | Upstream's default branch |
|---|---|---|---|
| typescript | `75b3874` (master after v0.23.2) | v0.23.2 (2024-11-11) | `75b3874`, unchanged |
| javascript | `44c892e` (v0.25.0) | v0.25.0 (2025-09-01) | `58404d8`, CI changes only |
| bash | `a06c2e4` (v0.25.1) | v0.25.1 (2025-12-02) | `a06c2e4`, unchanged |
| go | `1547678` (v0.25.0) | v0.25.0 (2025-08-29) | `2346a3a`, no fix |
| rust | `77a3747` (v0.24.2) | v0.24.2 (2026-03-27) | `77a3747`, unchanged |
| julia | v0.23.1 | v0.25.0 (2025-11-08), neither fix, changed trees | `e0f9dcd`, v0.25.0 |

So no vendored copy can be dropped yet.

## Patches

"Ours" means the fix was written here; "draft" links the text written for
it in [`upstream/`](upstream/), for a person to open upstream (an agent does
not open issues or pull requests on another project's repository).

| Grammar | Patch | Upstream | Next step |
|---|---|---|---|
| typescript | `export type *` | PR tree-sitter-typescript#358, open | none: wait for it |
| typescript | type arguments on a tagged template | PR tree-sitter-typescript#382, open | none: wait for it |
| typescript | `import(…)` as the first type argument | PR tree-sitter-typescript#383, open | none: wait for it |
| typescript | `import('m').T` as a primary type (ours) | PR tree-sitter-typescript#384, open; fixes issue #352 | none: wait for it |
| typescript | `using` as a plain name (ours) | issue tree-sitter-typescript#380, open; no PR | open the PR: [draft](upstream/typescript-using-name.md) |
| typescript | a bare `&` in JSX text (ours) | PR tree-sitter-typescript#371, open; the same fix, not ours | none: wait for it |
| typescript | type arguments on an import type, `import("m").Doc<string>` (ours, #174) | PR tree-sitter-typescript#365, open, fixes issue #322; another tree: the arguments inside the `member_expression` | none: wait for it; no check reads the difference |
| typescript | a bare `&` in a JSX attribute's string (ours, #174) | none; issue #279 closed for `& ` alone | with the JavaScript one: [draft](upstream/javascript-jsx-attribute-ampersand.md) |
| typescript | members named `abstract` or `accessor`, `static accessor`, tuple labels, a nameless abstract class, attributes on a re-export, `in_point` (ours, #205) | issues tree-sitter-typescript#377, #369, #378, #391, #389, #373, open; no PR | open the PRs: [draft](upstream/typescript-valid-forms.md) |
| typescript | `<out T>`, `<in T>`, a nameless default function signature, `keyof readonly any[]` (ours, #205) | none found | with the ones above |
| javascript | the end of an import, an export, a bare `let a` or a class field without a semicolon, and `in2` (ours, #205) | issue tree-sitter-typescript#373 for `in2`; none found for the others | open the PR: [draft](upstream/javascript-statement-end.md) |
| javascript | attributes on a re-export; keywords as exported names and JSX attribute names (ours, #205) | issues tree-sitter-javascript#396, #392, open | open the PR: [draft](upstream/javascript-statement-end.md) |
| javascript | `using` as a plain name (ours) | none | open the PR: [draft](upstream/javascript-using-name.md) |
| javascript | a bare `&` in JSX text (ours) | PR tree-sitter-javascript#388, open, fixes issue #366; the same fix, not ours | none: wait for it |
| javascript | a bare `&` in a JSX attribute's string (ours, #174) | none; PR #305, merged, allowed `& ` alone | open the PR: [draft](upstream/javascript-jsx-attribute-ampersand.md) |
| go | `new` with a value, Go 1.26 (#174) | PR tree-sitter-go#202, open, fixes issue #201; the same fix, not ours | none: wait for it |
| bash | `( ) \| < > & ;` literal in an expansion's word (ours) | issue tree-sitter-bash#267 (`;`), open; PR #369 fixes `;` only, open | open the PR: [draft](upstream/bash-expansion-word.md) |
| bash | `10#$d`, a base before a simple expansion (ours) | issue tree-sitter-bash#351, open; PR #377 closed unmerged | open the PR: [draft](upstream/bash-number-base.md) |
| bash | a here-string after a file redirect (ours) | issues tree-sitter-bash#232, #282, open; PR #373 closed unmerged | open the PR: [draft](upstream/bash-herestring.md) |
| bash | `${d:$off}`, an offset that is a variable (#174) | PR tree-sitter-bash#368, open; the same fix, not ours | none: wait for it |
| bash | `for o do` (ours, #174) | PR tree-sitter-bash#368, open, with more forms | none: wait for it |
| bash | `${X%]}`, a `]` in a removed pattern (ours, #174) | none | open the PR: [draft](upstream/bash-closing-bracket.md) |
| bash | `*"$b"/*)`, a path after a quoted part of a pattern (ours, #174) | issue tree-sitter-bash#382 (2), open | open the PR: [draft](upstream/bash-pattern-path.md) |
| bash | `[ "$s" = - ]` (ours, #174) | issue tree-sitter-bash#349 (4), open | open the PR: [draft](upstream/bash-test-hyphen.md) |
| bash | the forms of #188: `{ …; } <<<x`, `<<E &`, `<>`, `0x${b}`, `*"a"*"b"*`, escaped quotes in an expansion's word, `${X/]/y}`, `[ -w ~ ]`, `[ a \< b ]` (ours) | `<>`: issue tree-sitter-bash#352, PR #368; `<<E;` and `<<E &`: issue #346, PRs #355 and #356, all open; the others none found | open the PRs for the others: [draft](upstream/bash-valid-forms.md) |
| bash | `for o in; do`, `${d:$i+1}` (ours, #188) | PR tree-sitter-bash#368, open, has the empty list; its offset takes `$i` but no arithmetic on it | the list: none, wait for it; the offset: open the PR |
| bash | a character past 255 after a `{` (#189) | issues tree-sitter-bash#337, #361, open; PR #348, open, the same fix, not ours | none: wait for it |
| bash | the line after a pipeline of three stages (#192) | issues tree-sitter-bash#347, #366, open; PR #371, open, the same fix, not ours | none: wait for it |
| bash | the line after two assignments (ours, #192) | issue tree-sitter-bash#365, open | open the PR |
| bash | a redirect in `[ … ]`, of one command (ours, #192) | issue tree-sitter-bash#316, open | open the PR |
| bash | a heredoc's delimiter, all of its line and in any script (ours, #192) | issues tree-sitter-bash#367, #370, open; PRs #359 and #362, open, for the first | none: wait for them |
| rust | an attribute on a field of a struct pattern (#204) | PR tree-sitter-rust#319, open; the same fix, not ours | none: wait for it |
| rust | `pub type F;` in an `extern` block (#204) | PR tree-sitter-rust#281, open; the same fix, not ours | none: wait for it |
| rust | a unit struct's `where`, a closure's trailing comma, `a as u32 <= b`, `~` in a macro (#204) | PRs tree-sitter-rust#271, #282, #312, #317, open | none: wait for them |
| rust | `str![…]` (ours, #204) | issue tree-sitter-rust#322, open | with the next: [draft](upstream/rust-valid-forms.md) |
| rust | `dyn 'static + Fn()`, empty generic lists, `R<-25, 25>`, `*const Gray::<T>`, `where (): …`, `raw @ …` (ours, #204) | the first two in issue tree-sitter-rust#229's list, open; the others none found | open the PR: [draft](upstream/rust-valid-forms.md) |
| julia | assignments among a macro call's arguments (ours) | none | open the PR: [draft](upstream/julia-macro-assignment.md) |
| julia | quoted keywords, `:for`, `:begin`, `:end` (ours) | issue tree-sitter-julia#104, open | open the PR: [draft](upstream/julia-quoted-keyword.md) |

Nothing stays local by choice: every patch is a fix to valid code, and each
is meant for upstream.

Two things a person opening these should know:

- **Bash's PRs #373 and #377 were closed by their author** for defects a
  review found. The vendored patches now guard against the two that matter
  (a base value or a here-string's word taken across a blank or a line),
  for the released grammar's own forms as well; the drafts say how. The
  third, a heredoc ending at a line that starts with its delimiter, is the
  released grammar's and stays a known gap in `TIDEMARK.md`.
- **Upstream bash looks thinly maintained.** A reviewer on PR #369 pointed
  to a community fork that collects such fixes. Where to send the bash PRs
  is a person's call; the drafts fit either.

## Making an upstream branch

Each patch is a diff against the commit in the table above, which the
vendored copy reproduces byte for byte when unpatched (see each
`TIDEMARK.md`). Clone upstream at that commit, copy over the files the
`TIDEMARK.md` names (the grammar or scanner, and the corpus), keep only the
hunks of the one patch, move its corpus cases from `tidemark.txt` into the
upstream corpus file they belong to, regenerate with the CLI version the
`TIDEMARK.md` gives, and run `tree-sitter test`. Julia's patches were made
on v0.23.1 and need re-basing onto upstream's default branch.

## When a fix lands

When upstream releases a fix, run the tests the grammar's `TIDEMARK.md`
names against the release. If every vendored patch for that grammar is in
it, depend on the release in `rust/Cargo.toml` (pinned with `=`), delete the
directory, run `sh licences.sh` (the crate names do not change) and update
this table. If only some are, re-vendor the release with the rest and update
the table.
