# Changelog

Adopters pin a tag, so each entry says what a repository sees when it moves
to that version. An entry under **Adopters must** means CI goes red until the
step is taken. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions: [docs/releasing.md](docs/releasing.md).

## [0.2.0] — unreleased

Adoption-ready ([roadmap](docs/roadmap.md#v02--adoption-ready)).

### Added
- `tidemark init` writes a starter config naming every check, records the
  first baseline, and suggests the organisation's own domains without writing
  them (#8).
- The waiver rate per rule, in the JSON report (`rules`) and as a warning in
  the text report when a rule passes 10 % with at least 5 waivers (#11).
- Full validation of `.tidemark/config.json` at every depth, and its JSON
  Schema: `tidemark schema`, `schema/config.schema.json` (#13).
- The adoption guide, `docs/adopting.md` (#10); the roadmap; this changelog and
  the release procedure (#14).

### Fixed
- Code-shape rules (`any`, `.only`, `.skip`, empty `catch`) no longer match
  text inside a string literal (#9).
- Strings that span lines — JS template literals, Python and Julia triple
  quotes — are tracked, so a `//` or `#` inside one is no longer read as a
  comment and the URL after it is no longer hidden (#12).
- A waiver trailing a line of code no longer also waives the line below it.

### Adopters must
- Fix any misspelt setting in `.tidemark/config.json`: it was ignored before
  and is now an error (exit 2) naming its path.
- Expect the counts to move slightly: findings inside strings disappear, and
  findings inside multi-line strings appear. Run `tidemark report`, then
  `tidemark baseline` — or `--accept-new` for the few that newly appear,
  reviewed in the baseline's diff.

## [0.1.1] — 2026-10-10

### Fixed
- `package.json`, the README and `action.yml` named v0.1.0, a tag that does
  not exist (#2).

## [0.1.0] — 2026-10-10

First release: six checks (`config-in-code`, `env`, `escape-hatches`,
`size`, `error-handling`, `layers`), the ratchet, waivers, text/JSON/SARIF,
the composite Action. Never tagged; v0.1.1 is the same code.
