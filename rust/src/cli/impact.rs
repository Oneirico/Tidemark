//! `tidemark impact` (#54, ADR-0006): the change map. Report only — it never
//! exits 1. The changed files come from the read-only git reader, as for
//! `--base`; the map is drawn by the engine from the working tree.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::checks::parallel;
use crate::engine::Error;
use crate::engine::config::{Config, load_config};
use crate::engine::files::collect_on;
use crate::engine::impact::{Input, Status, map};
use crate::git;
use crate::report::{ImpactBase, impact_json};

#[cfg(test)]
mod tests;

const USAGE: &str = "\
tidemark impact --base <commit> [--root <dir>] [--output <file>]

  Writes the change map, tidemark/impact@1 JSON (schema/impact.schema.json):
  the files that differ from <commit>, the test files that reach them through
  imports, with the path that links each, the changed source no test
  reaches, the changed code whose imports it cannot follow, the imports the
  graph could not follow, and the rules of
  .tidemark/config.json → impact.rules that matched. Report only.

Exit: 0 the map was written · 2 usage, config or git error. Never 1.
";

#[derive(Debug, PartialEq)]
pub(super) struct Args {
    root: PathBuf,
    base: Option<String>,
    output: Option<PathBuf>,
    help: bool,
}

pub(super) fn parse(argv: &[String], cwd: &Path) -> Result<Args, String> {
    let mut a = Args { root: cwd.to_path_buf(), base: None, output: None, help: false };
    let mut rest = argv.iter();
    while let Some(flag) = rest.next() {
        let mut value = || match rest.next() {
            Some(v) if !v.starts_with("--") => Ok(v.clone()),
            _ => Err(format!("{flag} needs a value")),
        };
        match flag.as_str() {
            "--root" => a.root = cwd.join(value()?),
            "--base" => a.base = Some(value()?),
            "--output" => a.output = Some(cwd.join(value()?)),
            "--help" | "-h" => a.help = true,
            other => return Err(format!("unknown option \"{other}\"")),
        }
    }
    if a.base.is_none() && !a.help {
        return Err("impact needs --base <commit>: the map is of one change".to_owned());
    }
    Ok(a)
}

pub(super) fn main(argv: &[String], cwd: &Path) -> ExitCode {
    let args = match parse(argv, cwd) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("tidemark: {e}");
            return ExitCode::from(2);
        }
    };
    if args.help {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", super::error_text(&e));
            ExitCode::from(2)
        }
    }
}

fn git_error(e: git::GitError) -> Error {
    Error::Config(e.0)
}

fn run(args: &Args) -> Result<(), Error> {
    let reference = args.base.as_deref().unwrap_or("HEAD");
    git::prefix_of(&args.root).map_err(git_error)?;
    let commit = git::resolve_commit(&args.root, reference).map_err(git_error)?;
    let within = git::work_files(&args.root).map_err(git_error)?;
    let changed = changed(&args.root, &commit, &within)?;
    let config = load_config(&args.root)?;
    let workers = parallel::workers(None);
    // `exclude` says which code Tidemark judges, not which code a test can
    // import: the graph holds every file a pack reads that git tracks.
    let whole = Config { exclude: Vec::new(), ..config.clone() };
    let collected = collect_on(&args.root, &whole, workers, Some(&within))?;
    let manifests = manifests(&args.root, &collected.tree);
    let input = Input {
        files: &collected.files,
        tree: &collected.tree,
        manifests: &manifests,
        changed: &changed,
        support: &config.tests,
        settings: &config.impact,
        workers,
    };
    let body = impact_json(&map(&input), super::VERSION, &ImpactBase { reference, commit: &commit });
    match &args.output {
        Some(path) => std::fs::write(path, body).map_err(|e| Error::Io(format!("{}: {e}", path.display()))),
        None => std::io::stdout().write_all(body.as_bytes()).map_err(|e| Error::Io(format!("stdout: {e}"))),
    }
}

/// The files that differ from `commit`: added or modified in the working
/// tree, or in the commit and gone from it.
fn changed(
    root: &Path,
    commit: &str,
    within: &std::collections::BTreeSet<String>,
) -> Result<BTreeMap<String, Status>, Error> {
    let was = git::tree_of(root, commit).map_err(git_error)?;
    let differ = git::changed_since(root, commit, within).map_err(git_error)?;
    let mut out: BTreeMap<String, Status> = differ
        .into_iter()
        .map(|rel| {
            let status = if was.contains_key(&rel) { Status::Modified } else { Status::Added };
            (rel, status)
        })
        .collect();
    for (rel, blob) in &was {
        let gone = root.join(rel).symlink_metadata().is_err();
        if blob.regular() && gone {
            out.insert(rel.clone(), Status::Deleted);
        }
    }
    Ok(out)
}

/// Every manifest a pack reads, by path: what says where bare imports land.
/// One that cannot be read as text is left out, as a source file would be.
fn manifests(root: &Path, tree: &[String]) -> Vec<(String, String)> {
    let names: Vec<&str> =
        crate::lang::packs().iter().filter_map(|p| p.caps.modules?.manifest).map(|m| m.file).collect();
    tree.iter()
        .filter(|rel| rel.rsplit('/').next().is_some_and(|name| names.contains(&name)))
        .filter_map(|rel| Some((rel.clone(), std::fs::read_to_string(root.join(rel)).ok()?)))
        .collect()
}
