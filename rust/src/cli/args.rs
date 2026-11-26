//! The command line, parsed by hand: no parser crate is compiled in (ADR-0003 §2.4).
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Check,
    Report,
    Baseline,
    Checks,
    Init,
    Help,
    Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
    Sarif,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub command: Command,
    pub root: PathBuf,
    pub format: Format,
    pub output: Option<PathBuf>,
    pub only: Option<Vec<String>>,
    pub accept_new: bool,
    pub own_domains: Vec<String>,
    pub force: bool,
    pub imports: Vec<PathBuf>,
}

/// Commands and options of the JavaScript that the rebuild has not reached:
/// refused by name, so nobody takes their silence for a pass.
const NOT_YET_COMMANDS: [&str; 4] = ["schema", "sweep", "mutate", "hook"];
const NOT_YET_FLAGS: [&str; 3] = ["--base", "--changed", "--agent-hooks"];

fn not_yet(what: &str) -> String {
    format!("{what} is not rebuilt yet (#61)")
}

fn command_of(word: &str) -> Result<Command, String> {
    Ok(match word {
        "check" => Command::Check,
        "report" => Command::Report,
        "baseline" => Command::Baseline,
        "checks" => Command::Checks,
        "init" => Command::Init,
        "help" => Command::Help,
        w if NOT_YET_COMMANDS.contains(&w) => return Err(not_yet(&format!("\"{w}\""))),
        w => return Err(format!("unknown command \"{w}\"")),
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
        _ => Err("--format must be text, json or sarif".to_owned()),
    }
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
        own_domains: Vec::new(),
        force: false,
        imports: Vec::new(),
    };
    let mut rest = argv.iter().peekable();
    if let Some(first) = rest.next_if(|w| !w.starts_with('-')) {
        a.command = command_of(first)?;
    }
    while let Some(flag) = rest.next() {
        let mut value = || match rest.next() {
            Some(v) if !v.starts_with("--") => Ok(v.as_str()),
            _ => Err(format!("{flag} needs a value")),
        };
        match flag.as_str() {
            "--root" => a.root = cwd.join(value()?),
            "--format" => a.format = format_of(value()?)?,
            "--output" => a.output = Some(PathBuf::from(value()?)),
            "--only" => a.only = Some(value()?.split(',').map(str::to_owned).collect()),
            "--accept-new" => a.accept_new = true,
            "--own-domain" => a.own_domains = list(value()?),
            "--force" => a.force = true,
            "--import" => a.imports.push(PathBuf::from(value()?)),
            "--version" => a.command = Command::Version,
            f if NOT_YET_FLAGS.contains(&f) => return Err(not_yet(f)),
            f => return Err(format!("unknown option \"{f}\"")),
        }
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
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
    fn version_is_a_flag() {
        assert_eq!(parse(&["--version"]).unwrap().command, Command::Version);
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        assert_eq!(parse(&["lint"]).unwrap_err(), "unknown command \"lint\"");
        assert_eq!(parse(&["--fast"]).unwrap_err(), "unknown option \"--fast\"");
        assert_eq!(parse(&["--format", "xml"]).unwrap_err(), "--format must be text, json or sarif");
        assert_eq!(parse(&["--root"]).unwrap_err(), "--root needs a value");
        assert_eq!(parse(&["--output", "--only"]).unwrap_err(), "--output needs a value");
    }

    #[test]
    fn refuses_what_is_not_rebuilt_yet() {
        for w in [&["schema"][..], &["sweep", "--org", "x"], &["mutate"], &["hook", "edit"]] {
            assert!(parse(w).unwrap_err().contains("not rebuilt yet (#61)"), "{w:?}");
        }
        for f in [&["check", "--base", "main"][..], &["report", "--changed"], &["init", "--agent-hooks"]] {
            assert!(parse(f).unwrap_err().contains("not rebuilt yet (#61)"), "{f:?}");
        }
    }
}
