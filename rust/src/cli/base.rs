//! What a run is judged against, when it is not the committed baseline (#51),
//! which files it judges (#52), the files a feature keeps changing (#53), those
//! that change together (#147), and the tests that follow the code (#94).
//! All through the read-only git reader (`crate::git`): the old tree is read
//! from git's objects into memory and run by today's config.
use std::collections::BTreeSet;
use std::path::Path;

use super::since::{self, Window};
use super::{Args, Command, baseline_path, renames, render};
use crate::checks::finding::Finding;
use crate::engine::Error;
use crate::engine::baseline::{Baseline, Fell, compare, compare_floors, in_files, next_entries, read_baseline};
use crate::engine::config::{BASELINE_FILE, CONFIG_DIR, Config, load_config};
use crate::engine::health::{Health, delta};
use crate::engine::run::{RunOptions, RunResult, Tree, run_with};
use crate::git::{self, GitError};
use crate::report::{Changed, Coupling, HotWindow, Hotspot, Mark, Renamed, View};

mod coupling;
mod follows;
mod hotspots;
mod records;
pub(super) mod scratch;

use coupling::coupling;
use follows::follows;
use hotspots::rank;
use records::records;
use scratch::Scratch;

/// A git problem is the user's to fix and says so itself, as a config one does.
fn git_error(e: GitError) -> Error {
    Error::Config(e.0)
}

/// The commit a run is judged from — `--base`, or HEAD for `--changed` alone;
/// `within`, the files git tracks or would (an ignored build output is in no
/// commit, so it would all look new); and for `--changed`, which of those
/// differ from the commit.
struct Scope {
    commit: String,
    within: BTreeSet<String>,
    changed: Option<BTreeSet<String>>,
}

fn scope_of(root: &Path, base: Option<&str>, changed: bool) -> Result<Scope, GitError> {
    git::prefix_of(root)?; // a plain message outside a repository, before anything else
    if base.is_none() && changed && git::unborn(root) {
        // Before the first commit every file is one that differs from it (#215).
        let within = git::work_files(root)?;
        return Ok(Scope { commit: "HEAD".to_owned(), changed: Some(within.clone()), within });
    }
    let commit = git::resolve_commit(root, base.unwrap_or("HEAD"))?;
    let within = git::work_files(root)?;
    let changed = if changed { Some(git::changed_since(root, &commit, &within)?) } else { None };
    Ok(Scope { commit, within, changed })
}

/// Imported tools and coverage cannot be re-run on an old tree without
/// running them; their mark is the baseline file as committed then.
const FROM_OLD_BASELINE: [&str; 2] = ["sarif:", "coverage|"];

/// The mark as it stood at `commit`: Tidemark's findings on that tree, judged
/// by today's config, over the same files as today's run (`changed` names
/// paths, which are the same in both trees).
fn mark_at(
    args: &Args,
    commit: &str,
    config: &Config,
    changed: Option<&BTreeSet<String>>,
) -> Result<(Baseline, Option<Health>), Error> {
    let blobs = git::read_tree(&args.root, commit).map_err(git_error)?;
    let scratch = Scratch::new()?;
    scratch.write_others(&blobs)?;
    // No `now`: the mark is the tree as it was waived then, so a waiver that
    // has since expired shows its finding as new here, as `check` does.
    let options = RunOptions { only: args.only.clone(), changed: changed.cloned(), ..RunOptions::default() };
    let run = run_with(scratch.path(), config.clone(), Tree::Memory(&blobs), &options)?;
    let mut entries = next_entries(&run.findings, None, false, None);
    if !args.imports.is_empty() || args.coverage {
        let old = scratch.path().join(CONFIG_DIR).join(BASELINE_FILE);
        let at =
            |e: Error| Error::Baseline(format!("{CONFIG_DIR}/{BASELINE_FILE} at {commit}: {}", relative(&e, &old)));
        if let Some(was) = read_baseline(&old).map_err(at)? {
            entries.extend(was.entries.into_iter().filter(|(k, _)| FROM_OLD_BASELINE.iter().any(|p| k.starts_with(p))));
        }
    }
    Ok((Baseline { entries, floors: run.floors }, run.health))
}

/// The touched files whose health fell past `complexity.maxHealthFall` (#39);
/// none when the setting is not there or either tree has no health.
fn health_fell(
    root: &Path,
    scope: &Scope,
    now: Option<&Health>,
    was: Option<&Health>,
    config: &Config,
) -> Result<Vec<Finding>, Error> {
    let (Some(max), Some(now), Some(was)) = (delta::max_fall(config), now, was) else { return Ok(Vec::new()) };
    let touched = match &scope.changed {
        Some(c) => c.clone(),
        None => git::changed_since(root, &scope.commit, &scope.within).map_err(git_error)?,
    };
    Ok(delta::fallen(now, was, &touched, max, scope.commit.get(..10).unwrap_or(&scope.commit)))
}

/// `--since` (#72): the window and its first second, counted back from HEAD's commit.
fn window_of(root: &Path, window: &Window) -> Result<i64, Error> {
    let now =
        super::ages::now(root).ok_or_else(|| Error::Config("--since needs a commit to count back from".to_owned()))?;
    window.from(now).map_err(Error::Config)
}

/// What the history says, to report beside the findings.
#[derive(Default)]
struct Past {
    hotspots: Option<Vec<Hotspot>>,
    /// The window's first second, to show.
    from: Option<String>,
    coupling: Option<Coupling>,
}

/// The hotspots, over `--since`'s window when there is one, else since
/// `--base`; and with a window, read from the same commits, the files that
/// change together (#147). Nothing with neither.
fn past(args: &Args, scope: &Scope, run: &RunResult) -> Result<Past, Error> {
    let Some(window) = &args.since else {
        let Some(_) = &args.base else { return Ok(Past::default()) };
        let counts = git::commits_per_file(&args.root, &scope.commit).map_err(git_error)?;
        return Ok(Past { hotspots: Some(rank(&counts, &run.sources, &run.findings)), ..Past::default() });
    };
    let from = window_of(&args.root, window)?;
    let commits = git::touches_in_window(&args.root, from).map_err(git_error)?;
    // `--changed` is the edit hook's short answer: it parses only the files
    // edited, and the import graph would parse them all.
    let coupling = if args.changed { None } else { Some(coupling(&args.root, &scope.within, run, &commits)?) };
    Ok(Past {
        hotspots: Some(rank(&git::per_file(&commits), &run.sources, &run.findings)),
        from: Some(since::instant_of(from)),
        coupling,
    })
}

/// An error about a file in the scratch tree, without the scratch path.
fn relative(e: &Error, path: &Path) -> String {
    let text = e.to_string();
    let prefix = format!("{}: ", path.display());
    text.strip_prefix(&prefix).map_or_else(|| text.clone(), str::to_owned)
}

/// What the run reads, and how old the documents it weighs are.
fn options_of(args: &Args, scope: &Scope, config: &Config) -> RunOptions {
    RunOptions {
        only: args.only.clone(),
        imports: args.imports.clone(),
        coverage: args.coverage,
        changed: scope.changed.clone(),
        within: Some(scope.within.clone()),
        ages: if args.changed {
            None
        } else {
            super::ages::ages_for(&args.root, config, args.only.as_deref(), args.base.is_some())
        },
        now: super::ages::now(&args.root),
        ..RunOptions::default()
    }
}

/// The run held against its mark.
struct Compared {
    shrunk: Vec<Fell>,
    fell: Vec<Finding>,
    renamed: Option<Renamed>,
}

/// Compares `run` with `was`, and when something is new asks whether a rename
/// is why (#176).
fn compared(args: &Args, scope: &Scope, run: &mut RunResult, was: Option<Baseline>) -> Result<Compared, Error> {
    let changed = scope.changed.as_ref();
    let judge = |run: &mut RunResult, was: Option<&Baseline>, renamed| {
        let shrunk = compare(&mut run.findings, was, Some(&run.ran));
        let fell = compare_floors(&run.floors, was, Some(&run.ran));
        Compared { shrunk, fell, renamed }
    };
    let mine = was.clone().map(|b| in_files(b, changed));
    let first = judge(run, mine.as_ref(), None);
    let fresh = run.findings.iter().chain(&first.fell).any(Finding::is_new);
    if args.base.is_none() {
        let renamed = renames::hint(&args.root, run, was.as_ref(), fresh, changed);
        return Ok(Compared { renamed, ..first });
    }
    let found = if fresh { renames::since(&args.root, &scope.commit) } else { Vec::new() };
    let Some(mut was) = was.filter(|_| !found.is_empty()) else { return Ok(first) };
    if let Some(changed) = changed {
        // The old paths are not among the files that changed: they are gone.
        let with_old = changed.iter().chain(found.iter().map(|r| &r.from)).cloned().collect();
        was = mark_at(args, &scope.commit, &run.config, Some(&with_old))?.0;
    }
    let (was, renamed) = renames::at_commit(&args.root, run, was, &found, changed)?;
    let renamed = (renamed != Renamed::default()).then_some(renamed);
    Ok(judge(run, Some(&in_files(was, changed)), renamed))
}

/// `check` and `report` with `--base` or `--changed`: the run, its mark, and the view.
pub(super) fn judged(args: &Args) -> Result<(u8, Option<String>), Error> {
    // A commit or an edit is a way to judge, never a way to write the mark.
    if args.command == Command::Baseline {
        return Err(Error::Config(
            "baseline takes neither --base, --changed nor --since: it writes the mark from the whole tree".to_owned(),
        ));
    }
    // A window judges nothing: there is no old tree in it to judge against.
    if args.command == Command::Check && args.since.is_some() {
        return Err(Error::Config(
            "check takes no --since: a window ranks hotspots and judges nothing; use `report --since`, or `check --base <commit>` to judge a feature".to_owned(),
        ));
    }
    let scope = scope_of(&args.root, args.base.as_deref(), args.changed).map_err(git_error)?;
    let config = load_config(&args.root)?;
    let options = options_of(args, &scope, &config);
    let mut run = run_with(&args.root, config, Tree::Disk, &options)?;
    let (was, old_health, mark) = match &args.base {
        Some(name) => {
            let (was, health) = mark_at(args, &scope.commit, &run.config, scope.changed.as_ref())?;
            (Some(was), health, Mark::Commit { commit: &scope.commit, reference: name })
        }
        None => (read_baseline(&baseline_path(&args.root))?, None, Mark::Baseline),
    };
    let Compared { shrunk, fell, renamed } = compared(args, &scope, &mut run, was)?;
    let (follow, records) = match args.base {
        Some(_) => (
            Some(follows(&args.root, &scope.commit, &run.sources).map_err(git_error)?),
            records(&args.root, &scope.commit, &run, options.ages.as_ref()).map_err(git_error)?,
        ),
        _ => (None, None),
    };
    let past = past(args, &scope, &run)?;
    let gating = args.command == Command::Check;
    // A count that fell is not a finding in a file; it is shown, and gates, like one.
    let mut findings: Vec<Finding> = std::mem::take(&mut run.findings);
    findings.extend(fell);
    findings.extend(health_fell(&args.root, &scope, run.health.as_ref(), old_health.as_ref(), &run.config)?);
    let changed = scope.changed.as_ref().map(|c| Changed {
        against: &scope.commit,
        files: run.sources.iter().filter(|f| c.contains(&f.rel)).count() + run.stylesheets,
        skipped: &run.skipped,
    });
    let origin = super::origin::origin_of(&args.root);
    let view = View {
        root: &origin.root,
        commit: origin.commit.as_deref(),
        version: super::VERSION,
        files: run.files,
        findings: &findings,
        ran: &run.ran,
        waived: &run.waived,
        shrunk: &shrunk,
        gating,
        // Strict (#87) judges the baseline file over the whole tree: `--base`
        // judges a commit, which no `tidemark baseline` lowers, and `--changed`
        // is the edit hook's, which should not stop an agent mid-fix.
        strict: false,
        mark,
        changed,
        hotspots: past.hotspots.as_deref(),
        hotspots_window: args
            .since
            .as_ref()
            .zip(past.from.as_deref())
            .map(|(w, from)| HotWindow { since: &w.text, from }),
        coupling: past.coupling.as_ref(),
        follows: follow.as_deref(),
        records: records.as_ref(),
        health: run.health.as_ref(),
        coverage: run.coverage.as_ref(),
        // `--changed` reads every file but parses only the edited: listing
        // the rest would parse the whole tree on every edit.
        inventory: scope.changed.is_none().then_some(&run.sources[..]),
        report_only: &run.report_only,
        renamed: renamed.as_ref(),
    };
    let body = render(args.format, &view);
    Ok((u8::from(view.failed()), Some(body)))
}

#[cfg(test)]
mod tests;
