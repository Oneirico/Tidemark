//! `--help` for every command, and what is said of a command or an option that
//! does not exist: the nearest one that does, and where the list is.
use std::io::{ErrorKind, Write};

use super::nearest::{did_you_mean, nearest};
use crate::engine::Error;

/// Every command, those with arguments of their own included.
pub(super) const COMMANDS: &[&str] = &[
    "check",
    "report",
    "baseline",
    "checks",
    "explain",
    "schema",
    "languages",
    "init",
    "mutate",
    "impact",
    "overview",
    "hook",
    "merge-baseline",
    "mcp",
    "help",
    "version",
];

pub(super) const HELP: &str = "\
tidemark <command> [options]

  check      Gate: fail (exit 1) on any finding above the mark — new since
             the baseline, or a measured one that grew. The default command.
  report     The same run, never failing: every finding, new ones tagged.
  baseline   Lower the mark to what is left. Shrink-only; `--accept-new`
             raises it, which the baseline's diff shows a reviewer.
             With no baseline yet, records everything (adoption).
             `--measures` holds each function of one name to its own size.
             v0.10.0 and older cannot read the file then: move every pin
             first (docs/adopting.md, Moving to a new version).
  checks     List the checks.
  explain    `tidemark explain <check>`: what a check finds, its settings and
             their defaults, the languages it reads, how to waive a finding.
  schema     Print the JSON Schema of .tidemark/config.json.
  languages  Print which languages each check reads, from what it needs
             and what each language's pack offers (docs/checks.md, #89).
  init       Write a starter .tidemark/config.json and the first baseline.
             `--own-domain a.com,b.com` names the organisation's domains;
             `--force` overwrites an existing config; `--agent-hooks` writes
             Claude Code's hooks into .claude/settings.json, or with
             `--agent gemini,codex,copilot` those agents' (#44).
  mutate     Plant a bug under each test that pins source text, run that
             test file alone, ratchet the survivors (#42): `tidemark mutate
             --help`. Runs the repository's own test commands.
  impact     The change map of one change (#54): `tidemark impact --base
             <commit>` writes tidemark/impact@1 JSON — the test files that
             reach each changed file through imports, the changed source no
             test reaches, and where the graph is blind. Report only.
  overview   Rounds side by side (#73): `tidemark overview --rounds
             initial=<ref>,round1=<ref>` measures each commit's tree by
             today's config — totals, findings per rule and directory,
             complexity and parameter bands, the most complex functions,
             the files that moved most. `--format json` writes
             tidemark/overview@1. Report only: `tidemark overview --help`.
  hook       `hook edit` / `hook stop` / `hook write`: Claude Code's hooks
             (#54, #88) — the changed files after an edit, the full check
             before stopping, and a new Markdown file outside
             documents.homes refused before it is written; exit 2 hands
             the findings to the agent. `--agent <name>` answers Gemini
             CLI, Codex or Copilot in their own terms (#44).
  merge-baseline <ancestor> <ours> <theirs>
             git's merge driver for the baseline (#90): merges three
             versions entry by entry, never weaker than either side; two
             moves that cannot both hold are left as conflict markers,
             exit 1. `tidemark merge-baseline --help` says how to wire it.
  mcp        An MCP server on stdin/stdout for any agent (#44): tools
             `check` (these files, or the whole tree) and `explain`.
             `--root <dir>`; no network.
  help       Print this. `--help` or `-h` after a command prints that
             command's own usage where it has one, else this.
  version    Print the version; also `--version`, `-V`.

Options: --root <dir> (default: cwd) · --format text|json|sarif|markdown ·
         --output <file> · --only <id,id> · --accept-new ·
         --measures (baseline) ·
         --strict (check): fail while an entry that fell is still recorded
           at its old value — `tidemark baseline` lowers it (#87) ·
         --own-domain <a.com,b.com> · --force (init) · --agent-hooks (init) ·
         --import <tool.sarif> (repeatable): another tool's findings, ratcheted ·
         --coverage: read the test layers' LCOV files (config `coverage`) and
           ratchet code no layer runs, or only end-to-end layers do ·
         --base <commit> (check, report): judge against the mark as it stood
           at that commit — its tree's findings, by today's config — not the
           baseline file; with it, `report` and JSON also list hotspots ·
         --changed (check, report): only the files that differ from HEAD (or
           from --base); short text, for an agent's edit hook ·
         --since 30d|12w|<YYYY-MM-DD> (report): rank the hotspots by commits
           in that window, up to HEAD's commit, instead of since --base, and
           list the files that keep changing together, with or without an
           import between them (#147)

The sweep, which reads every repository a GitHub App can see, is a script
around this binary, not part of it (ADR-0003 §2.3).

Exit: 0 clean · 1 findings above the mark (or, strict, a mark not
lowered) · 2 usage or config error.
";

pub(super) fn is_help(word: &str) -> bool {
    matches!(word, "--help" | "-h")
}

/// Whether `argv` asks for help, read past the value of `takes_value`: a
/// directory may be named `-h`.
pub(super) fn asks_help(argv: &[String], takes_value: &str) -> bool {
    let mut rest = argv.iter();
    while let Some(word) = rest.next() {
        if is_help(word) {
            return true;
        }
        if word == takes_value {
            rest.next();
        }
    }
    false
}

pub(super) fn unknown_command(word: &str) -> String {
    let near = did_you_mean(&nearest(word, COMMANDS));
    format!("unknown command \"{word}\"{near} `tidemark --help` lists the commands")
}

/// `known`: the options the command takes. `usage`: what prints them.
pub(super) fn unknown_option(word: &str, known: &[&str], usage: &str) -> String {
    let (name, value) = word.split_once('=').map_or((word, None), |(n, v)| (n, Some(v)));
    let near = nearest(name, known);
    let spaced = if value.is_some() && !near.is_empty() { " A value follows its option after a space." } else { "" };
    format!("unknown option \"{word}\"{}{spaced} `{usage}` lists the options", did_you_mean(&near))
}

/// Print a usage or a list. A reader that has seen enough (`| head -1`) closes
/// the pipe: that is no error, and `print!` would panic on it.
pub(super) fn say(body: &str) -> Result<u8, Error> {
    let mut out = std::io::stdout().lock();
    match out.write_all(body.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => Err(Error::Io(format!("stdout: {e}"))),
        _ => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_is_asked_for_by_an_option_not_by_the_value_of_one() {
        let asks = |words: &[&str]| asks_help(&words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>(), "--root");
        assert!(asks(&["--help"]) && asks(&["--root", "x", "-h"]) && asks(&["edit", "-h"]));
        assert!(!asks(&["--root", "-h"]) && !asks(&["help"]) && !asks(&[]));
    }

    #[test]
    fn the_usage_lists_every_command() {
        for command in COMMANDS {
            assert!(HELP.contains(&format!("\n  {command} ")), "{command}");
        }
    }
}
