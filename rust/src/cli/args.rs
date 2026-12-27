//! The command line, parsed by hand: no parser crate is compiled in (ADR-0003 §2.4).
use std::path::{Path, PathBuf};

use super::help::{is_help, unknown_command, unknown_option};
use super::since::{Window, parse_window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Check,
    Report,
    Baseline,
    Checks,
    Init,
    Schema,
    Languages,
    Help,
    Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
    Sarif,
    Markdown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub command: Command,
    pub root: PathBuf,
    pub format: Format,
    pub output: Option<PathBuf>,
    pub only: Option<Vec<String>>,
    pub accept_new: bool,
    /// `baseline --measures` (#227): list each finding's measure, which v0.10.0 refuses.
    pub measures: bool,
    /// `--strict` (#87): an entry that fell fails `check` until the mark is lowered.
    pub strict: bool,
    pub own_domains: Vec<String>,
    pub force: bool,
    pub imports: Vec<PathBuf>,
    /// `--coverage`: read the test layers' LCOV files the config names (#92).
    pub coverage: bool,
    /// `--base <commit>`: judge against the mark as it stood at that commit.
    pub base: Option<String>,
    /// `--since <window>` (report): rank the hotspots by commits in that window (#72).
    pub since: Option<Window>,
    /// `--changed`: only the files that differ from HEAD, or from `--base`.
    pub changed: bool,
    /// `init --agent-hooks`: write Claude Code's hooks too.
    pub agent_hooks: bool,
    /// `--agent <names>` (init): whose hooks `--agent-hooks` writes (#44).
    pub agents: Vec<String>,
}

/// `sweep` is not the binary's: it holds a credential and reaches the
/// network, so it stays a script that runs the binary (ADR-0003 §2.3).
const SWEEP: &str = "\"sweep\" is not part of the binary: run the sweep wrapper, which runs this binary once per repository (ADR-0003 §2.3)";

/// Every option `parse_args` takes, for the nearest to a mistyped one.
const OPTIONS: &[&str] = &[
    "--root",
    "--format",
    "--output",
    "--only",
    "--own-domain",
    "--import",
    "--base",
    "--since",
    "--agent",
    "--accept-new",
    "--measures",
    "--strict",
    "--force",
    "--coverage",
    "--changed",
    "--agent-hooks",
    "--version",
    "--help",
];

fn command_of(word: &str) -> Result<Command, String> {
    Ok(match word {
        "check" => Command::Check,
        "report" => Command::Report,
        "baseline" => Command::Baseline,
        "checks" => Command::Checks,
        "init" => Command::Init,
        "schema" => Command::Schema,
        "languages" => Command::Languages,
        "help" => Command::Help,
        "version" => Command::Version,
        "sweep" => return Err(SWEEP.to_owned()),
        w => return Err(unknown_command(w)),
    })
}

fn list(v: &str) -> Vec<String> {
    v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

fn format_of(v: &str) -> Result<Format, String> {
    match v {
        "text" => Ok(Format::Text),
        "json" => Ok(Format::Json),
        "sarif" => Ok(Format::Sarif),
        "markdown" => Ok(Format::Markdown),
        _ => Err("--format must be text, json, sarif or markdown".to_owned()),
    }
}

/// A flag that takes no value; false when `flag` is not one.
fn switch(a: &mut Args, flag: &str) -> bool {
    match flag {
        "--accept-new" => a.accept_new = true,
        "--measures" => a.measures = true,
        "--strict" => a.strict = true,
        "--force" => a.force = true,
        "--coverage" => a.coverage = true,
        "--version" | "-V" => a.command = Command::Version,
        "--changed" => a.changed = true,
        "--agent-hooks" => a.agent_hooks = true,
        _ => return false,
    }
    true
}

/// `argv` without the program name; `cwd` resolves a relative `--root`.
pub fn parse_args(argv: &[String], cwd: &Path) -> Result<Args, String> {
    let mut a = Args {
        command: Command::Check,
        root: cwd.to_path_buf(),
        format: Format::Text,
        output: None,
        only: None,
        accept_new: false,
        measures: false,
        strict: false,
        own_domains: Vec::new(),
        force: false,
        imports: Vec::new(),
        coverage: false,
        base: None,
        since: None,
        changed: false,
        agent_hooks: false,
        agents: Vec::new(),
    };
    let mut rest = argv.iter().peekable();
    if let Some(first) = rest.next_if(|w| !w.starts_with('-')) {
        a.command = command_of(first)?;
    }
    // `mutate`, `hook` and the like read their own arguments (cli/mutate.rs, cli/hook.rs).
    while let Some(flag) = rest.next() {
        if is_help(flag) {
            a.command = Command::Help;
            return Ok(a);
        }
        if switch(&mut a, flag) {
            continue;
        }
        let mut value = || match rest.next() {
            Some(v) if !v.starts_with("--") => Ok(v.as_str()),
            _ => Err(format!("{flag} needs a value")),
        };
        match flag.as_str() {
            "--root" => a.root = cwd.join(value()?),
            "--format" => a.format = format_of(value()?)?,
            "--output" => a.output = Some(PathBuf::from(value()?)),
            "--only" => a.only = Some(value()?.split(',').map(str::to_owned).collect()),
            "--own-domain" => a.own_domains = list(value()?),
            "--import" => a.imports.push(PathBuf::from(value()?)),
            "--base" => a.base = Some(value()?.to_owned()),
            "--since" => a.since = Some(parse_window(value()?)?),
            "--agent" => a.agents.extend(list(value()?)),
            f => return Err(unknown_option(f, OPTIONS, "tidemark --help")),
        }
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::super::help::HELP;
    use super::*;

    fn parse(words: &[&str]) -> Result<Args, String> {
        let argv: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        parse_args(&argv, Path::new("/work"))
    }

    #[test]
    fn defaults_to_check_in_the_working_directory() {
        let a = parse(&[]).unwrap();
        assert_eq!(a.command, Command::Check);
        assert_eq!(a.root, Path::new("/work"));
        assert_eq!(a.format, Format::Text);
        assert_eq!(a.output, None);
        assert_eq!(a.only, None);
    }

    #[test]
    fn reads_every_option() {
        let a = parse(&[
            "report",
            "--root",
            "repo",
            "--format",
            "sarif",
            "--output",
            "out.sarif",
            "--only",
            "parse,size",
            "--import",
            "a.sarif",
            "--import",
            "b.sarif",
            "--accept-new",
        ])
        .unwrap();
        assert_eq!(a.command, Command::Report);
        assert_eq!(a.root, Path::new("/work/repo"));
        assert_eq!(a.format, Format::Sarif);
        assert_eq!(a.output, Some(PathBuf::from("out.sarif")));
        assert_eq!(a.only, Some(vec!["parse".to_owned(), "size".to_owned()]));
        assert_eq!(a.imports, [PathBuf::from("a.sarif"), PathBuf::from("b.sarif")]);
        assert!(a.accept_new);
        assert_eq!(parse(&["--root", "/abs"]).unwrap().root, Path::new("/abs"));
    }

    #[test]
    fn init_takes_its_domains_and_force() {
        let a = parse(&["init", "--own-domain", "a.com, b.com,", "--force"]).unwrap();
        assert_eq!(a.command, Command::Init);
        assert_eq!(a.own_domains, ["a.com", "b.com"]);
        assert!(a.force);
    }

    #[test]
    fn version_and_help_are_flags_and_commands_alone_or_after_a_command() {
        for words in [&["--version"][..], &["-V"], &["version"], &["check", "-V"]] {
            assert_eq!(parse(words).unwrap().command, Command::Version, "{words:?}");
        }
        for words in [&["--help"][..], &["-h"], &["help"], &["check", "--help"], &["report", "--root", "x", "-h"]] {
            assert_eq!(parse(words).unwrap().command, Command::Help, "{words:?}");
        }
    }

    #[test]
    fn a_value_that_looks_like_help_is_the_value() {
        let a = parse(&["check", "--root", "-h", "--output", "help", "--only", "version"]).unwrap();
        assert_eq!((a.command, a.root.as_path()), (Command::Check, Path::new("/work/-h")));
        assert_eq!(a.output, Some(PathBuf::from("help")));
        assert_eq!(a.only, Some(vec!["version".to_owned()]));
        assert_eq!(parse(&["check", "--output", "-V"]).unwrap().command, Command::Check);
        assert_eq!(parse(&["check", "--root", "--help"]).unwrap_err(), "--root needs a value");
    }

    #[test]
    fn an_unknown_word_names_the_nearest_that_exists() {
        let says = |words: &[&str], what: &str| {
            let e = parse(words).unwrap_err();
            assert!(e.contains(what), "{words:?}: {e}");
        };
        says(&["chekc"], "\"chekc\"; did you mean check? `tidemark --help`");
        says(&["overveiw"], "did you mean overview?");
        says(&["check", "--chnaged"], "did you mean --changed?");
        says(&["-root", "x"], "did you mean --root?");
        says(&["--format=json"], "did you mean --format? A value follows its option after a space.");
    }

    #[test]
    fn the_options_listed_are_those_the_parser_takes() {
        for option in OPTIONS {
            if let Err(e) = parse(&["check", option]) {
                assert!(!e.contains("unknown"), "{e}");
            }
            assert!(HELP.contains(option), "{option} is not in the usage");
        }
        // And the other way: an option of the usage this parser takes is listed.
        let word = |c: char| !(c.is_ascii_lowercase() || c == '-');
        for option in HELP.split(word).filter(|w| w.starts_with("--") && w.len() > 2) {
            let unknown = parse(&["check", option]).is_err_and(|e| e.contains("unknown"));
            assert!(unknown || OPTIONS.contains(&option), "{option} is taken and not in OPTIONS");
        }
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        assert_eq!(parse(&["lint"]).unwrap_err(), "unknown command \"lint\"; `tidemark --help` lists the commands");
        assert_eq!(parse(&["--fast"]).unwrap_err(), "unknown option \"--fast\"; `tidemark --help` lists the options");
        assert_eq!(parse(&["--format", "xml"]).unwrap_err(), "--format must be text, json, sarif or markdown");
        assert_eq!(parse(&["--root"]).unwrap_err(), "--root needs a value");
        assert_eq!(parse(&["--output", "--only"]).unwrap_err(), "--output needs a value");
    }

    #[test]
    fn reads_the_options_of_a_scoped_run_and_refuses_sweep_by_name() {
        let a = parse(&["check", "--base", "main", "--changed"]).unwrap();
        assert_eq!((a.base.as_deref(), a.changed), (Some("main"), true));
        assert!(parse(&["init", "--agent-hooks"]).unwrap().agent_hooks);
        assert_eq!(
            parse(&["init", "--agent", "gemini,codex", "--agent", "copilot"]).unwrap().agents,
            ["gemini", "codex", "copilot"]
        );
        assert_eq!(parse(&["report", "--format", "markdown"]).unwrap().format, Format::Markdown);
        assert_eq!(parse(&["schema"]).unwrap().command, Command::Schema);
        assert_eq!(parse(&["languages"]).unwrap().command, Command::Languages);
        assert!(parse(&["sweep", "--org", "x"]).unwrap_err().contains("ADR-0003 §2.3"));
        assert_eq!(parse(&["check", "--base"]).unwrap_err(), "--base needs a value");
        assert_eq!(parse(&["report", "--since", "12w"]).unwrap().since.unwrap().text, "12w");
        assert!(parse(&["report", "--since", "30"]).unwrap_err().contains("30d, 12w"));
    }
}
