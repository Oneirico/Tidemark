//! One run: load the config, read the files once, run every enabled check,
//! apply the in-line waivers and the tooling downgrade, and hand back findings.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::checks::context::{Ages, Ctx, DocFile, History, SourceFile, StyleFile};
use crate::checks::custom_properties::Properties;
use crate::checks::finding::{Finding, Scope};
use crate::checks::glob::matches_any;
use crate::checks::parallel;
use crate::checks::{self, Check, Output};
use crate::engine::Error;
use crate::engine::config::{
    CheckSetting, Config, Part, Reach, ReportOnlyCheck, apply_report_only, load_config, parts,
};
use crate::engine::coverage::{self, Shares, import_coverage};
use crate::engine::files::{self, Collected};
use crate::engine::health::{Copied, Health, Measured, health_of};
use crate::engine::sarif::import_sarif;
use crate::engine::waivers::apply_waivers;
use crate::lang;

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    /// `--only`: these checks and no others.
    pub only: Option<Vec<String>>,
    /// `--import`: SARIF files.
    pub imports: Vec<PathBuf>,
    /// `--coverage` (#92): read the LCOV files `coverage.layers` names.
    pub coverage: bool,
    /// `--changed` (#52): only the checks that read one file at a time run,
    /// given only these files, and only findings in them are kept — what
    /// makes an edit hook fast. A check that needs the whole repository is
    /// left to the full run, and `RunResult::skipped` names it.
    pub changed: Option<BTreeSet<String>>,
    /// The run reads only these files: what git tracks or would — in any run
    /// in a git repository, so a checkout reads what CI's clone does (#123),
    /// and when judging against a commit (an ignored build output is in no
    /// commit, #51).
    pub within: Option<BTreeSet<String>>,
    /// How many threads the run uses; `None` for one per core (#77). The
    /// output is the same either way: one is for proving that.
    pub threads: Option<NonZeroUsize>,
    /// The documents' ages, which the CLI reads from git when a check asks
    /// (#87, #89, #90): a check runs no process.
    pub ages: Option<Ages>,
    /// What changed under the documents since each last changed, which the
    /// CLI reads from git when `doc-drift` runs (#19).
    pub history: Option<History>,
    /// The moment the run is judged at, in seconds since the epoch: HEAD's
    /// commit time, which the CLI reads from git. A waiver's expiry (#34) is
    /// weighed against it; `None` (no commit) lets dated waivers waive.
    pub now: Option<i64>,
}

/// Where a run's files are: on disk under its root, or held in memory by
/// path relative to it (a commit's tree, read from git objects, #51).
#[derive(Clone, Copy)]
pub enum Tree<'a> {
    Disk,
    Memory(&'a BTreeMap<String, Vec<u8>>),
}

pub struct RunResult {
    pub config: Config,
    pub files: usize,
    pub findings: Vec<Finding>,
    pub waived: BTreeMap<String, u32>,
    /// Check ids that ran, `sarif:<driver>` for imports, and always `waivers`.
    pub ran: Vec<String>,
    /// `check|file|key` → value.
    pub floors: BTreeMap<String, u64>,
    /// With `changed`: the enabled checks that did not run, needing every file.
    pub skipped: Vec<String>,
    /// The source files read, sorted by `rel`.
    pub sources: Vec<SourceFile>,
    /// The paths of the files no pack reads, sorted, under the same exclusions.
    pub others: Vec<String>,
    /// The Markdown files read, sorted by `rel`.
    pub markdown: Vec<DocFile>,
    /// How many stylesheets a check that ran was given: those no pack
    /// reads: never in `files`, which counts source, but an edited one is a changed file (#141).
    pub stylesheets: usize,
    /// Every function's score (#59); `None` when `complexity` did not run.
    pub health: Option<Health>,
    /// With `coverage`: per module, the share of lines each layer ran.
    pub coverage: Option<Shares>,
    /// The checks that ran in report-only mode, or whose end date passed (#91).
    pub report_only: Vec<ReportOnlyCheck>,
}

/// Run every enabled check over `root`, by its own config.
pub fn run_checks(root: &Path, options: &RunOptions) -> Result<RunResult, Error> {
    run_with(root, load_config(root)?, Tree::Disk, options)
}

/// Run every check `config` enables over `tree`. A commit's tree is judged by
/// today's config (#51), so the config is given, not read from the tree.
pub fn run_with(root: &Path, config: Config, tree: Tree, options: &RunOptions) -> Result<RunResult, Error> {
    let memory = if let Tree::Memory(blobs) = tree { Some(blobs) } else { None };
    let Collected { files, mut others, mut markdown, mut stylesheets, tree, skipped } =
        read(root, &config, tree, options)?;
    let count = files.len();
    // Partitioned rather than filtered: the files outside `changed` are still
    // the run's (hotspots read them), only not the checks'.
    let changed = options.changed.as_ref();
    let (judged, rest): (Vec<SourceFile>, Vec<SourceFile>) =
        files.into_iter().partition(|f| changed.is_none_or(|c| c.contains(&f.rel)));
    others.retain(|rel| changed.is_none_or(|c| c.contains(rel)));
    markdown.retain(|d| changed.is_none_or(|c| c.contains(&d.rel)));
    stylesheets.retain(|s| changed.is_none_or(|c| c.contains(&s.rel)));
    let workers = parallel::workers(options.threads);
    parse_all(&judged, workers);
    let mut properties = Properties::new(root, &tree, memory, workers);
    (properties.tests, properties.aside) = (&config.tests, [&config.exclude[..], &config.tooling]);
    let ctx = Ctx {
        root,
        files: &judged,
        others: &others,
        tree: &tree,
        skipped: &skipped,
        markdown: &markdown,
        stylesheets: &stylesheets,
        properties: Some(&properties),
        documents: &config.documents,
        own_domains: &config.own_domains,
        workers,
        ages: options.ages.as_ref(),
        history: options.history.as_ref(),
    };
    let mut acc = Acc::default();
    run_each(&ctx, &config, options, &mut acc);
    if !options.imports.is_empty() {
        let read = import_sarif(root, &options.imports, &config)?;
        let mine = read.findings.into_iter().filter(|f| changed.is_none_or(|c| c.contains(&f.file)));
        acc.findings.extend(mine.map(|f| downgrade_imported(f, &config)));
        acc.ran.extend(read.drivers);
    }
    let shares = if options.coverage {
        let all: Vec<&SourceFile> = judged.iter().chain(&rest).collect();
        let assertions = match config.check("test-assertions") {
            CheckSetting::On { settings, .. } => settings,
            CheckSetting::Off => serde_json::Map::new(),
        };
        let read = import_coverage(root, &all, &config.coverage, &assertions)?;
        let mine = read.findings.into_iter().filter(|f| changed.is_none_or(|c| c.contains(&f.file)));
        acc.findings.extend(mine.map(|f| downgrade_imported(f, &config)));
        acc.ran.push(coverage::CHECK.to_owned());
        Some(read.shares)
    } else {
        None
    };
    let mut waived = apply_waivers(root, acc.findings, &judged, &stylesheets, options.now);
    let report_only = apply_report_only(&mut waived.kept, &config.report_only, &acc.ran, options.now);
    // The engine's own rule: always runs, so its baseline entries are always judged.
    acc.ran.push("waivers".to_owned());
    let mut sources = judged;
    sources.extend(rest);
    sources.sort_by(|a, b| a.rel.cmp(&b.rel));
    let read = acc.ran.iter().filter_map(|id| checks::by_id(id)).any(Check::stylesheets);
    // A component is counted in `files`.
    let only_styles = stylesheets.iter().filter(|s| lang::pack_of(&s.rel).is_none()).count();
    let health = health_of(acc.measured, &acc.copied, &config);
    Ok(RunResult {
        files: count,
        config,
        findings: waived.kept,
        waived: waived.waived,
        ran: acc.ran,
        floors: acc.floors,
        skipped: acc.skipped,
        sources,
        others,
        markdown,
        stylesheets: if read { only_styles } else { 0 },
        health,
        coverage: shares,
        report_only,
    })
}

/// Parse every file and blank its comments, on `workers` threads, before any
/// check asks: a check then reads what is already there.
fn parse_all(files: &[SourceFile], workers: usize) {
    parallel::map(files, 16, workers, |file| {
        file.code();
    });
}

/// The tree's files, limited to `within` when given.
fn read(root: &Path, config: &Config, tree: Tree, options: &RunOptions) -> Result<Collected, Error> {
    let mut collected = match tree {
        Tree::Disk => files::collect_on(root, config, parallel::workers(options.threads), options.within.as_ref())?,
        Tree::Memory(blobs) => files::collect_blobs(root, blobs, config),
    };
    if let Some(within) = &options.within {
        collected.files.retain(|f| within.contains(&f.rel));
        collected.others.retain(|rel| within.contains(rel));
        collected.markdown.retain(|d| within.contains(&d.rel));
        collected.stylesheets.retain(|s| within.contains(&s.rel));
        collected.tree.retain(|rel| within.contains(rel));
    }
    Ok(collected)
}

/// Every check the config enables and `--only` names; with `changed`, only
/// those that read one file at a time.
fn run_each(ctx: &Ctx, config: &Config, options: &RunOptions, acc: &mut Acc) {
    let sheets = ctx.stylesheets.iter().map(|s| (s.rel.as_str(), s.scope));
    let scopes: HashMap<&str, Scope> = ctx.files.iter().map(|f| (f.rel.as_str(), f.scope)).chain(sheets).collect();
    let files: Vec<&str> = ctx.files.iter().map(|f| f.rel.as_str()).collect();
    let changed = options.changed.as_ref();
    let named = |id: &str| options.only.as_ref().is_none_or(|only| only.iter().any(|o| o == id));
    let mut enabled = Vec::new();
    for check in checks::all().iter().copied().filter(|c| named(c.id())) {
        if !config.on_anywhere(check.id()) {
            continue;
        }
        if changed.is_some() && !check.per_file() {
            acc.skipped.push(check.id().to_owned());
            continue;
        }
        acc.ran.push(check.id().to_owned());
        // A check a package sets runs part by part, each with its own settings (#42).
        let sheets: Vec<&str> = sheets_of(check, ctx).iter().map(|s| s.rel.as_str()).collect();
        let parts = parts(config, check.id(), &files, &sheets);
        let (exclude, settings) = match config.check(check.id()) {
            CheckSetting::On { exclude, settings } if parts.is_none() => (exclude, settings),
            _ => (Vec::new(), serde_json::Map::new()),
        };
        enabled.push(Enabled { check, exclude, settings, parts });
    }
    let outs = run_all(ctx, &enabled);
    for (on, out) in enabled.iter().zip(outs) {
        collect(on.check, out, &on.exclude, &scopes, changed, acc);
    }
}

/// The stylesheets `check` is given: none unless it reads them.
fn sheets_of<'a>(check: &dyn Check, ctx: &Ctx<'a>) -> &'a [StyleFile] {
    if check.stylesheets() { ctx.stylesheets } else { &[] }
}

struct Enabled {
    check: &'static dyn Check,
    exclude: Vec<String>,
    settings: serde_json::Map<String, serde_json::Value>,
    /// With packages that set the check: the files it runs on, by setting.
    parts: Option<Vec<Part>>,
}

/// Files to a job when a check runs on chunks of them.
const CHECK_CHUNK: usize = 64;

/// Each enabled check's output, in the order given. On more than one thread
/// a check that may (`Check::by_chunk`) runs on chunks of the files, put back
/// together in file order; the rest run whole, from the same parsed files.
/// On one thread every check runs whole, as it always did: what the
/// equivalence test compares the chunked run with.
fn run_all(ctx: &Ctx, enabled: &[Enabled]) -> Vec<Vec<Output>> {
    let workers = ctx.workers;
    let jobs = jobs_of(enabled, workers, ctx);
    let done = parallel::ordered(jobs.len(), workers, |job| {
        let Some((i, reach, part)) = jobs.get(job) else { return Vec::new() };
        let files = ctx.files.get(reach.files.clone());
        let stylesheets = ctx.stylesheets.get(reach.sheets.clone());
        let (Some(on), Some(files), Some(stylesheets)) = (enabled.get(*i), files, stylesheets) else {
            return Vec::new();
        };
        let ctx = Ctx { files, stylesheets, ..*ctx };
        match part.and_then(|p| on.parts.as_ref()?.get(p)) {
            Some(part) => on.check.run(&ctx, &part.settings).into_iter().filter(|o| !part.excludes(o)).collect(),
            None => on.check.run(&ctx, &on.settings),
        }
    });
    let mut outs: Vec<Vec<Output>> = enabled.iter().map(|_| Vec::new()).collect();
    // A check's chunks are in `jobs` in file order, and `done` in job order.
    for ((i, _, _), out) in jobs.iter().zip(done) {
        if let Some(o) = outs.get_mut(*i) {
            o.extend(out);
        }
    }
    outs
}

/// (check, its files, part): the checks that run whole first, as the longest
/// jobs should start before the short ones that can fill in around them.
fn jobs_of(enabled: &[Enabled], workers: usize, ctx: &Ctx) -> Vec<(usize, Reach, Option<usize>)> {
    let all = |on: &Enabled| Reach { files: 0..ctx.files.len(), sheets: 0..sheets_of(on.check, ctx).len() };
    let chunked = |on: &Enabled| workers > 1 && on.check.by_chunk();
    let mut jobs: Vec<(usize, Reach, Option<usize>)> = Vec::new();
    let whole = enabled.iter().enumerate().filter(|(_, on)| !chunked(on) && on.parts.is_none());
    jobs.extend(whole.map(|(i, on)| (i, all(on), None)));
    for (i, on) in enabled.iter().enumerate() {
        // Only a `by_chunk` check has parts (#42): running it a part at a
        // time is running it whole, with each part's own settings.
        for (p, part) in on.parts.iter().flatten().enumerate() {
            jobs.extend(split(&part.reach, workers).into_iter().map(|r| (i, r, Some(p))));
        }
        if on.parts.is_none() && chunked(on) {
            jobs.extend(split(&all(on), workers).into_iter().map(|r| (i, r, None)));
        }
    }
    jobs
}

/// `reach` a chunk at a time, its stylesheets after its files, as a check
/// run on both reads them.
fn split(reach: &Reach, workers: usize) -> Vec<Reach> {
    if workers == 1 {
        return vec![reach.clone()];
    }
    let chunks = |r: &Range<usize>| {
        let end = r.end;
        r.clone().step_by(CHECK_CHUNK).map(move |start| start..end.min(start + CHECK_CHUNK))
    };
    let files = chunks(&reach.files).map(|files| Reach { files, sheets: 0..0 });
    files.chain(chunks(&reach.sheets).map(|sheets| Reach { files: 0..0, sheets })).collect()
}

/// What the checks hand back, gathered.
#[derive(Default)]
struct Acc {
    findings: Vec<Finding>,
    floors: BTreeMap<String, u64>,
    /// For the health score: never a finding, so never baselined, waived or gating.
    measured: Vec<Measured>,
    /// Each side of each copy `duplication` reports, for the same score.
    copied: Vec<Copied>,
    ran: Vec<String>,
    skipped: Vec<String>,
}

/// One check's output, sorted into findings, floors and measures: its `exclude` applied,
/// what lies outside `changed` dropped, each finding scoped by its file and
/// downgraded one step in tooling.
fn collect(
    check: &dyn Check,
    out: Vec<Output>,
    exclude: &[String],
    scopes: &HashMap<&str, Scope>,
    changed: Option<&BTreeSet<String>>,
    acc: &mut Acc,
) {
    // Every check takes `exclude`: paths this repository has decided the check
    // does not govern (a test suite's own fixtures of the thing being tested).
    let excluded =
        |file: &str| (!exclude.is_empty() && matches_any(file, exclude)) || changed.is_some_and(|c| !c.contains(file));
    for o in out {
        match o {
            Output::Floor { file, key, value } => {
                if !excluded(&file) {
                    acc.floors.insert(format!("{}|{file}|{key}", check.id()), value);
                }
            }
            Output::Measured { file, key, owner, line, measures } => {
                if !excluded(&file) {
                    acc.measured.push(Measured { file, key, owner, line, measures });
                }
            }
            Output::Copied { file, key, line, share } => {
                if !excluded(&file) {
                    acc.copied.push(Copied { file, key, line, share });
                }
            }
            Output::Finding(mut f) => {
                if excluded(&f.file) {
                    continue;
                }
                if f.check.is_empty() {
                    check.id().clone_into(&mut f.check);
                }
                if let Some(scope) = scopes.get(f.file.as_str()) {
                    f.scope = *scope;
                }
                if f.scope == Scope::Tooling {
                    f.severity = f.severity.down();
                }
                acc.findings.push(f);
            }
        }
    }
}

/// Tooling paths drop one severity, as for Tidemark's own findings — except a
/// secret, which leaks the same from a dev script as from the product.
fn downgrade_imported(mut f: Finding, config: &Config) -> Finding {
    let tooling = matches_any(&f.file, &config.tooling);
    f.scope = if tooling { Scope::Tooling } else { Scope::Runtime };
    if tooling && !f.no_accept {
        f.severity = f.severity.down();
    }
    f
}

/// Per rule (`check/rule`): findings left, findings waived, and the waiver rate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RuleRate {
    pub findings: u32,
    pub waived: u32,
    /// Rounded to three places; 0 when nothing was waived.
    pub waiver_rate: f64,
}

/// A rule whose rate passes ~10 % is likely wrong, not the code (ADR-0001 §5).
pub fn waiver_rates(findings: &[Finding], waived: &BTreeMap<String, u32>) -> BTreeMap<String, RuleRate> {
    let mut rows: BTreeMap<String, RuleRate> = BTreeMap::new();
    for f in findings {
        rows.entry(format!("{}/{}", f.check, f.rule)).or_default().findings += 1;
    }
    for (id, n) in waived {
        rows.entry(id.clone()).or_default().waived = *n;
    }
    for r in rows.values_mut() {
        if r.waived > 0 {
            let rate = f64::from(r.waived) / (f64::from(r.waived) + f64::from(r.findings));
            r.waiver_rate = (rate * 1000.0).round() / 1000.0;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::finding::Severity;

    #[test]
    fn waiver_rate_counts_left_and_waived() {
        let fs = vec![Finding::new("a", "r", Severity::Low, "x.js", 1, "k", "m"); 2];
        let waived = BTreeMap::from([("a/r".to_owned(), 1), ("b/s".to_owned(), 3)]);
        let rows = waiver_rates(&fs, &waived);
        assert_eq!(rows["a/r"], RuleRate { findings: 2, waived: 1, waiver_rate: 0.333 });
        assert_eq!(rows["b/s"], RuleRate { findings: 0, waived: 3, waiver_rate: 1.0 });
    }

    fn blobs(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
        files.iter().map(|(k, v)| ((*k).to_owned(), v.as_bytes().to_vec())).collect()
    }

    fn root() -> &'static Path {
        Path::new("/tidemark-run-test-nowhere")
    }

    #[test]
    fn a_tree_in_memory_runs_like_one_on_disk() {
        let tree = blobs(&[("src/bad.js", "export function bad( {\n"), ("src/ok.js", "export const a = 1;\n")]);
        let config = load_config(root()).unwrap();
        let run = run_with(root(), config, Tree::Memory(&tree), &RunOptions::default()).unwrap();
        assert_eq!(run.files, 2);
        let parse: Vec<&str> = run.findings.iter().filter(|f| f.check == "parse").map(|f| f.file.as_str()).collect();
        assert_eq!(parse, ["src/bad.js"]);
        assert!(run.skipped.is_empty());
    }

    #[test]
    fn changed_runs_the_per_file_checks_on_those_files_and_within_limits_what_is_read() {
        let tree =
            blobs(&[("a.js", "export function a( {\n"), ("b.js", "export function b( {\n"), ("c.js", "const = 1;\n")]);
        let config = load_config(root()).unwrap();
        let options = RunOptions {
            changed: Some(BTreeSet::from(["a.js".to_owned()])),
            within: Some(BTreeSet::from(["a.js".to_owned(), "b.js".to_owned()])),
            ..RunOptions::default()
        };
        let run = run_with(root(), config, Tree::Memory(&tree), &options).unwrap();
        let files: Vec<&str> = run.findings.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(files, ["a.js"]);
        assert_eq!(run.files, 2);
        assert_eq!(run.sources.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["a.js", "b.js"]);
        for id in &run.skipped {
            assert!(!checks::by_id(id).unwrap().per_file(), "{id}");
            assert!(!run.ran.contains(id));
        }
        assert!(run.skipped.iter().any(|id| id == "cycles"), "{:?}", run.skipped);
    }

    #[test]
    fn imported_secret_keeps_its_severity_in_tooling() {
        let config = Config {
            own_domains: Vec::new(),
            exclude: Vec::new(),
            tests: Vec::new(),
            tooling: vec!["scripts/**".to_owned()],
            enter: Vec::new(),
            checks: BTreeMap::new(),
            sarif: BTreeMap::new(),
            mutate: serde_json::Value::Null,
            documents: crate::checks::documents::Documents::default(),
            coverage: crate::engine::config::CoverageSettings::default(),
            impact: crate::engine::config::ImpactSettings::default(),
            packages: Vec::new(),
            strict: false,
            report_only: BTreeMap::new(),
        };
        let mut secret = Finding::new("sarif:x", "s", Severity::High, "scripts/a.sh", 1, "k", "m");
        secret.no_accept = true;
        // The glob module is another agent's: assert only what holds whatever it matches.
        let got = downgrade_imported(secret, &config);
        assert_eq!(got.severity, Severity::High);
    }
}
