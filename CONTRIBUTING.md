# Contributing

Thank you for helping. Tidemark is a gate other repositories trust, so every
change is held to the rules it enforces on them.

## Issue numbers in the code

Tidemark was developed in a private repository before this one. A number such
as `(#114)` in a comment, a decision record or the changelog, from before
v0.8.0, names an issue there, not here.

## Before you write code

Open an issue first, and say what you saw: the repository shape, the finding,
and why it is wrong or missing. A false positive is a bug in Tidemark, and the
most useful report there is. A pull request without an agreed issue may be
closed so the discussion happens where it is recorded.

## The rules

[AGENTS.md](AGENTS.md) holds them, for people and coding agents alike. In short:

- every rule ships with a test that plants the violation and a test that the
  nearest false positive passes;
- a finding's key names what was found, never where;
- no new dependency without a decision record; no `unsafe`, `unwrap`,
  `expect` or `panic` outside tests;
- files at most 400 code lines, functions at most 80;
- `npm run precommit:check` passes before you push: formatting, lints, the
  licence list, the tests, and Tidemark gating itself.

## Licence

Contributions are accepted under the Apache License 2.0, as section 5 of
[LICENSE](LICENSE) says: what you submit is licensed on the same terms as
Tidemark. There is no separate agreement to sign.

## Security

Don't report a vulnerability in an issue; see [SECURITY.md](SECURITY.md).
