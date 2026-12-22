//! Coverage by test layer (#92). The adopter's CI writes one LCOV file per
//! layer — unit, integration, end to end, a regression campaign, in its own
//! words — and `--coverage` reads them as `--import` reads SARIF: Tidemark
//! runs no test and reaches nothing, it reads what is already on disk.
//!
//! Each line LCOV counts is attributed to the innermost named function that
//! holds it (Tidemark's own function spans, so a callback's lines are its
//! owner's). Two findings, ratcheted like any other:
//!
//!   `coverage/uncovered`        a function no layer ran a line of;
//!   `coverage/end-to-end-only`  a function only end-to-end layers ran:
//!                               a regression there is found late, and far
//!                               from the code that caused it;
//!   `coverage/padded`           a function only tests that assert nothing
//!                               ran (#106), where a layer says which test
//!                               ran each line (`padding`); a layer that
//!                               does not is named unmeasured in the report.
//!
//! The key is the function's name, never its line. Per module (a source
//! file's directory), the share of lines each layer ran goes in the JSON
//! report: measured first, since no source gives a healthy ratio.
//!
//! A configured file that is missing, malformed, or names no file Tidemark
//! reads is an error, never a pass: a collector that wrote nothing, or wrote
//! another machine's paths, must not read as code no test needs.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path};

use serde::Serialize;

use crate::checks::context::SourceFile;
use crate::checks::finding::{Finding, Severity};
use crate::checks::glob::matches_any;
use crate::engine::Error;
use crate::engine::config::CoverageSettings;
use crate::lang::functions::{ANONYMOUS, Function, functions_of};

/// Per judged file, per line (1-based): the tests that ran it, by id as the
/// collector wrote it. Read by `per_test`, written by the readers of each
/// format (`v8`).
type Ran = BTreeMap<String, BTreeMap<u32, BTreeSet<String>>>;

mod lcov;
mod padding;
mod per_test;
mod v8;

pub const CHECK: &str = "coverage";

/// One bit per layer, in the config's order.
type Mask = u64;

pub struct Imported {
    pub findings: Vec<Finding>,
    pub shares: Shares,
}

/// The JSON report's `coverage`: per layer, the share of lines it ran.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shares {
    pub layers: Vec<LayerOut>,
    pub total: Share,
    pub modules: BTreeMap<String, Share>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerOut {
    pub name: String,
    pub end_to_end: bool,
    /// Says which test ran each line: padding is measured in this layer.
    pub per_test: bool,
}

/// Of `lines` LCOV counts: the share each layer ran, the share none ran, and
/// the share only end-to-end layers ran. Shares are rounded to three places.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    pub lines: u64,
    pub layers: BTreeMap<String, f64>,
    pub uncovered: f64,
    pub end_to_end_only: f64,
}

/// Lines counted, and how many of them each layer, none, or only end to end ran.
#[derive(Clone, Default)]
struct Tally {
    lines: u64,
    by_layer: Vec<u64>,
    none: u64,
    e2e_only: u64,
}

impl Tally {
    fn add(&mut self, mask: Mask, e2e: Mask, layers: usize) {
        self.by_layer.resize(layers, 0);
        self.lines += 1;
        for (i, n) in self.by_layer.iter_mut().enumerate() {
            *n += u64::from(mask & (1 << i) != 0);
        }
        self.none += u64::from(mask == 0);
        self.e2e_only += u64::from(mask != 0 && mask & !e2e == 0);
    }

    fn share(&self, settings: &CoverageSettings) -> Share {
        let of = |n: u64| if self.lines == 0 { 0.0 } else { round(n as f64 / self.lines as f64) };
        let layers = settings.layers.iter().enumerate();
        Share {
            lines: self.lines,
            layers: layers.map(|(i, l)| (l.name.clone(), of(self.by_layer.get(i).copied().unwrap_or(0)))).collect(),
            uncovered: of(self.none),
            end_to_end_only: of(self.e2e_only),
        }
    }
}

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Read every configured layer's LCOV and judge `sources` by it;
/// `assertions` is `test-assertions`' settings, for which tests assert nothing.
pub fn import_coverage(
    root: &Path,
    sources: &[&SourceFile],
    settings: &CoverageSettings,
    assertions: &serde_json::Map<String, serde_json::Value>,
) -> Result<Imported, Error> {
    if settings.layers.is_empty() {
        return Err(Error::Coverage("--coverage: .tidemark/config.json names no coverage.layers".to_owned()));
    }
    if settings.layers.len() > Mask::BITS as usize {
        return Err(Error::Coverage(format!("coverage.layers: at most {} layers", Mask::BITS)));
    }
    let judged: HashMap<&str, &SourceFile> = sources
        .iter()
        .filter(|f| !f.is_test && !matches_any(&f.rel, &settings.exclude))
        .map(|f| (f.rel.as_str(), *f))
        .collect();
    let ran = read_layers(root, settings, &judged)?;
    let index = padding::Index::new(sources, assertions);
    let by_test = per_test::read(root, &roots_of(root), settings, &judged, &index)?;
    let bits = |keep: fn(&crate::engine::config::Layer) -> bool| -> Mask {
        settings.layers.iter().enumerate().filter(|(_, l)| keep(l)).map(|(i, _)| 1 << i).sum()
    };
    let (e2e, unmeasured) = (bits(|l| l.end_to_end), bits(|l| l.tests.is_none()));
    let mut files: Vec<&str> =
        judged.keys().copied().filter(|rel| ran.contains_key(*rel) || matches_any(rel, &settings.files)).collect();
    files.sort_unstable();
    let (mut total, mut modules) = (Tally::default(), BTreeMap::<String, Tally>::new());
    let mut findings = Vec::new();
    for rel in files {
        let Some(file) = judged.get(rel) else { continue };
        let lines = ran.get(rel).cloned().unwrap_or_else(|| never_loaded(file));
        let module = modules.entry(module_of(rel)).or_default();
        for mask in lines.values() {
            total.add(*mask, e2e, settings.layers.len());
            module.add(*mask, e2e, settings.layers.len());
        }
        let named = named_functions(file);
        findings.extend(judge(file, &named, &lines, e2e, settings));
        let runs = by_test.get(rel).map(|by_test| padding::Runs { lines: &lines, by_test, unmeasured });
        findings.extend(runs.iter().flat_map(|runs| padding::judge(file, &named, runs, &index)));
    }
    let shares = Shares {
        layers: settings
            .layers
            .iter()
            .map(|l| LayerOut { name: l.name.clone(), end_to_end: l.end_to_end, per_test: l.tests.is_some() })
            .collect(),
        total: total.share(settings),
        modules: modules.into_iter().map(|(m, t)| (m, t.share(settings))).collect(),
    };
    Ok(Imported { findings, shares })
}

/// Per judged file, per line LCOV counts: which layers ran it.
fn read_layers(
    root: &Path,
    settings: &CoverageSettings,
    judged: &HashMap<&str, &SourceFile>,
) -> Result<BTreeMap<String, BTreeMap<u32, Mask>>, Error> {
    let roots = roots_of(root);
    let mut out: BTreeMap<String, BTreeMap<u32, Mask>> = BTreeMap::new();
    for (i, layer) in settings.layers.iter().enumerate() {
        let mut hits = lcov::Hits::new();
        for path in &layer.lcov {
            let fail = |m: String| Error::Coverage(format!("coverage.layers.{}: {path}: {m}", layer.name));
            let text = std::fs::read_to_string(root.join(path)).map_err(|e| fail(e.to_string()))?;
            if lcov::read(&text, &mut hits).map_err(fail)? == 0 {
                return Err(fail("no SF record: not an LCOV tracefile, or an empty one".to_owned()));
            }
        }
        let mut named = 0;
        for (sf, lines) in hits {
            let Some(rel) = rel_of(&roots, &sf).filter(|r| judged.contains_key(r.as_str())) else { continue };
            named += 1;
            let file = out.entry(rel).or_default();
            for (line, n) in lines {
                *file.entry(line).or_insert(0) |= Mask::from(n > 0) << i;
            }
        }
        if named == 0 {
            return Err(Error::Coverage(format!(
                "coverage.layers.{}: names no source file Tidemark reads under {} (paths from another checkout?)",
                layer.name,
                root.display()
            )));
        }
    }
    Ok(out)
}

/// A file the layers should cover and no LCOV names: each line of code ran
/// in no layer. Line numbers are 1-based, as LCOV's.
fn never_loaded(file: &SourceFile) -> BTreeMap<u32, Mask> {
    let code = file.code().iter().enumerate().filter(|(_, l)| !l.trim().is_empty());
    code.filter_map(|(row, _)| u32::try_from(row + 1).ok()).map(|n| (n, 0)).collect()
}

/// The root as given and as the file system resolves it: a collector writes
/// either (macOS's `/var` is `/private/var`).
fn roots_of(root: &Path) -> Vec<std::path::PathBuf> {
    let mut out: Vec<std::path::PathBuf> = std::path::absolute(root).into_iter().collect();
    out.extend(std::fs::canonicalize(root).ok().filter(|c| !out.contains(c)));
    out
}

/// A path a collector wrote (`SF`, a report's key, a script's URL) relative
/// to the root, forward slashes; `None` outside it.
fn rel_of(roots: &[std::path::PathBuf], sf: &str) -> Option<String> {
    let sf = crate::engine::uri::local(sf.strip_prefix("file://").unwrap_or(sf));
    let path = Path::new(sf);
    let rel = if path.is_absolute() {
        roots.iter().find_map(|r| path.strip_prefix(r).ok())?.to_path_buf()
    } else {
        Path::new(&sf.replace('\\', "/")).to_path_buf()
    };
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/")).filter(|p| !p.is_empty())
}

/// A file's directory; `.` at the root.
fn module_of(rel: &str) -> String {
    rel.rfind('/').and_then(|at| rel.get(..at)).unwrap_or(".").to_owned()
}

fn named_functions(file: &SourceFile) -> Vec<Function> {
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    functions_of(file.pack, tree, &file.text).into_iter().filter(|f| f.name != ANONYMOUS).collect()
}

/// One finding per named function no layer ran, or only end-to-end ones did.
fn judge(
    file: &SourceFile,
    named: &[Function],
    lines: &BTreeMap<u32, Mask>,
    e2e: Mask,
    settings: &CoverageSettings,
) -> Vec<Finding> {
    let seen = attribute(named, lines);
    let mut out = Vec::new();
    for (f, (n, mask)) in named.iter().zip(seen) {
        let line = u32::try_from(f.span.start_line + 1).unwrap_or(u32::MAX);
        let (rule, severity, message) = if n == 0 || mask & !e2e != 0 {
            continue;
        } else if mask == 0 {
            ("uncovered", Severity::Medium, format!("{}() is run by no test layer ({n} lines)", f.name))
        } else {
            let by = layer_names(settings, mask);
            ("end-to-end-only", Severity::Low, format!("{}() is run only end to end, by {by}", f.name))
        };
        out.push(Finding::new(CHECK, rule, severity, &file.rel, line, &f.name, &message));
    }
    out
}

/// Per function: the lines counted in it, not in a named function nested in
/// it, and every layer that ran one of them.
fn attribute(named: &[Function], lines: &BTreeMap<u32, Mask>) -> Vec<(u64, Mask)> {
    let mut seen: Vec<(u64, Mask)> = vec![(0, 0); named.len()];
    for (line, mask) in lines {
        let row = usize::try_from(line.saturating_sub(1)).unwrap_or(usize::MAX);
        if let Some(slot) = owner(named, row).and_then(|i| seen.get_mut(i)) {
            slot.0 += 1;
            slot.1 |= mask;
        }
    }
    seen
}

/// The innermost named function holding row `row` (0-based).
fn owner(named: &[Function], row: usize) -> Option<usize> {
    let holding = named.iter().enumerate().filter(|(_, f)| f.span.start_line <= row && row <= f.span.end_line);
    holding.max_by_key(|(_, f)| f.span.start_byte).map(|(i, _)| i)
}

fn layer_names(settings: &CoverageSettings, mask: Mask) -> String {
    let named = settings.layers.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0);
    named.map(|(_, l)| l.name.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_padding;
