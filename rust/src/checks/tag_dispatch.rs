//! `tag-dispatch` (#44): code that branches on a tag — `file.lang === "py"`,
//! `switch (node.kind)`, `match view.kind:` — where it could call an
//! interface. One branch is not the fault; one closed vocabulary switched on
//! in many files is: every new member is an edit in each of them, and the one
//! that is missed fails quietly (shotgun surgery; Replace Conditional with
//! Polymorphism). Graded by spread, because spread is the cost.
//!
//! - A branch site is a function (or a file's top level) comparing one
//!   subject with `arms` (default 3) or more distinct tags.
//! - Sites join into a vocabulary by their tags, not their subject's name:
//!   "kind" names dozens of unrelated unions, and one union is reached as
//!   `a.kind`, `kind` and `start` alike. Two sites join when they share three
//!   tags, or two with Jaccard ≥ 0.5.
//! - A literal table keyed by a vocabulary that is also branched on joins by
//!   Jaccard ≥ 0.5 alone, so one wide table does not bridge vocabularies. One
//!   table is the registry — the cure, credited; tables in several files are
//!   the knowledge about one member spread across them, and each is a site.
//!   Tables join branches, never each other, and count only when every key
//!   is a tag a branch compares: a record whose fields share the tags' names
//!   (`{ id, name, label }`) is not keyed by them (#111).
//! - A place where a new tag fails the build (an exhaustive `switch`, a
//!   `Record<Kind, …>`) is not a site: nothing there is missed quietly (#142).
//!   It still says what the vocabulary is, so the places that would miss the
//!   tag are found beside it. A closed list on its own exempts nothing.
//! - Lookups (`PACKS[file.lang]`) are credited, never graded.
//!
//! What a language calls a comparison, a switch, a table and a lookup is its
//! pack's (capability `dispatch`). Tests are not read. One finding per file,
//! measured by that file's sites, graded on the spread, and keyed by the
//! three alphabetically first tags that file's own sites compare (#15). Not
//! the vocabulary's most common three: those are counted over every file,
//! so a change anywhere renamed the finding in files nobody touched. Only
//! the file's own tags can rename it now, and only a tag that sorts before
//! its third. The message still names the most common.
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::context::{Ctx, SourceFile};
use super::finding::{Finding, Severity};
use super::{Check, Output, parallel};

mod sites;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_exhaustive;
#[cfg(test)]
mod tests_rust;

use sites::{Form, Found, Site};

pub struct TagDispatch;

/// Not tags by default: the keyboard's `key` and `code`, and `platform`.
const DEFAULT_IGNORE: [&str; 3] = ["key", "code", "platform"];
const DEFAULT_ARMS: usize = 3;
/// Sites and files a vocabulary needs for each severity, most severe first.
const DEFAULT_GRADES: [(Severity, Grade); 3] = [
    (Severity::High, Grade { sites: Some(12), files: Some(6) }),
    (Severity::Medium, Grade { sites: Some(6), files: Some(3) }),
    (Severity::Low, Grade { sites: Some(3), files: Some(2) }),
];

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(default)]
    ignore: Vec<String>,
    arms: Option<usize>,
    #[serde(default)]
    allow: Vec<Allow>,
    #[serde(default)]
    grades: Grades,
}

/// A vocabulary dispatched on by design, and why.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Allow {
    tags: BTreeSet<String>,
    because: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Grades {
    low: Option<Grade>,
    medium: Option<Grade>,
    high: Option<Grade>,
}

#[derive(Deserialize, Clone, Copy, Default)]
#[serde(deny_unknown_fields)]
struct Grade {
    sites: Option<usize>,
    files: Option<usize>,
}

fn settings(map: &serde_json::Map<String, serde_json::Value>) -> Result<Settings, String> {
    let s: Settings = serde_json::from_value(serde_json::Value::Object(map.clone())).map_err(|e| e.to_string())?;
    if s.arms.is_some_and(|a| a < 2) {
        return Err("arms: a branch takes at least 2 tags".to_owned());
    }
    // An empty `tags` is a subset of every vocabulary: it would allow them all.
    if let Some(a) = s.allow.iter().find(|a| a.tags.is_empty() || a.because.trim().is_empty()) {
        let what = if a.tags.is_empty() { "tags" } else { "because" };
        return Err(format!("allow: every entry needs its {what}"));
    }
    Ok(s)
}

/// The run's settings, with the defaults filled in.
struct Rules {
    ignore: BTreeSet<String>,
    arms: usize,
    allowed: Vec<BTreeSet<String>>,
    grades: [(Severity, usize, usize); 3],
}

impl Rules {
    fn of(s: Settings) -> Rules {
        let given = |sev| match sev {
            Severity::High => s.grades.high,
            Severity::Medium => s.grades.medium,
            Severity::Low => s.grades.low,
        };
        let grades = DEFAULT_GRADES.map(|(sev, d)| {
            let g = given(sev).unwrap_or_default();
            (sev, g.sites.or(d.sites).unwrap_or(0), g.files.or(d.files).unwrap_or(0))
        });
        let mut ignore: BTreeSet<String> = DEFAULT_IGNORE.iter().map(|s| (*s).to_owned()).collect();
        ignore.extend(s.ignore);
        Rules {
            ignore,
            arms: s.arms.unwrap_or(DEFAULT_ARMS),
            allowed: s.allow.into_iter().map(|a| a.tags).collect(),
            grades,
        }
    }

    fn grade(&self, sites: usize, files: usize) -> Option<Severity> {
        self.grades.iter().find(|(_, s, f)| sites >= *s && files >= *f).map(|(sev, ..)| *sev)
    }
}

/// The way out for tags that are a closed list each place reads its own way:
/// a table of handlers is no cure there, and a waiver per place says one
/// thing many times over (#142).
const CLOSED: &str = "If each place must give the tags its own meaning, make it exhaustive, so that a new tag fails the build (it is then not counted), or name the vocabulary once in this check's `allow`, with the reason";

impl Check for TagDispatch {
    fn id(&self) -> &'static str {
        "tag-dispatch"
    }
    fn title(&self) -> &'static str {
        "Build on an interface, not on a tag"
    }
    fn description(&self) -> &'static str {
        "One vocabulary of tags switched on across files (`kind === \"a\"`, `switch (lang)`, per-member tables), graded by how far it has spread."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::DISPATCH])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, map: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        settings(map).map(|_| ())
    }
    fn settings(&self) -> serde_json::Value {
        let count = serde_json::json!({ "type": "integer", "minimum": 0 });
        let grade = serde_json::json!({
            "type": "object",
            "properties": { "sites": count, "files": count },
            "additionalProperties": false,
        });
        let defaults: Vec<String> = DEFAULT_GRADES
            .iter()
            .rev()
            .map(|(sev, g)| {
                format!("{} {} sites in {} files", sev.as_str(), g.sites.unwrap_or(0), g.files.unwrap_or(0))
            })
            .collect();
        let grades =
            format!("Sites and files a vocabulary needs for each severity. Defaults: {}.", defaults.join(", "));
        serde_json::json!({
            "ignore": {
                "type": "array",
                "items": { "type": "string" },
                "description": format!("Subject names that are not tags here, beside the defaults ({}).", DEFAULT_IGNORE.join(", ")),
            },
            "arms": {
                "type": "integer",
                "minimum": 2,
                "description": format!("Distinct tags one place must compare a subject with to be a branch site. Default {DEFAULT_ARMS}."),
            },
            "allow": {
                "type": "array",
                "description": "Vocabularies dispatched on by design, each place giving a tag its own meaning: one holding all of `tags` is not reported, wherever it is branched on. One entry with its reason, in place of a waiver at every site.",
                "items": {
                    "type": "object",
                    "properties": {
                        "tags": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                        "because": { "type": "string", "pattern": "\\S" },
                    },
                    "required": ["tags", "because"],
                    "additionalProperties": false,
                },
            },
            "grades": {
                "type": "object",
                "description": grades,
                "properties": { "low": grade, "medium": grade, "high": grade },
                "additionalProperties": false,
            },
        })
    }
    fn run(&self, ctx: &Ctx, map: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        // The engine validated the settings; were it not to, the defaults hold.
        let rules = Rules::of(settings(map).unwrap_or_default());
        let all = gather(ctx, &rules);
        let candidates: Vec<&Site> = all.sites.iter().chain(&all.tables).collect();
        clusters(&candidates, ctx.workers)
            .iter()
            .flat_map(|group| judge(group, &all, &rules))
            .map(Output::Finding)
            .collect()
    }
}

/// Every file's sites, weak sites, tables and lookups, gathered once.
fn gather(ctx: &Ctx, rules: &Rules) -> Found {
    let mut all = Found::default();
    let read: Vec<&SourceFile> = ctx.files.iter().filter(|f| !f.is_test && f.pack.caps.dispatch.is_some()).collect();
    let each =
        ctx.each(&read, |file| file.pack.caps.dispatch.map(|d| sites::sites_in(file, d, &rules.ignore, rules.arms)));
    for found in each.into_iter().flatten() {
        all.sites.extend(found.sites);
        all.weak.extend(found.weak);
        all.tables.extend(found.tables);
        for (name, n) in found.lookups {
            *all.lookups.entry(name).or_insert(0) += n;
        }
    }
    all
}

/// The tags two sites share, and whether that is half their union or more
/// (Jaccard ≥ 0.5), in whole numbers.
fn shared(a: &BTreeSet<String>, b: &BTreeSet<String>) -> (usize, bool) {
    let common = a.intersection(b).count();
    let union = a.len().saturating_add(b.len()).saturating_sub(common);
    (common, common > 0 && common.saturating_mul(2) >= union)
}

/// One vocabulary: three tags in common, or two with Jaccard ≥ 0.5 — one
/// common word ("refused", "table") does not join two unions. A table joins
/// by Jaccard alone: a twenty-key entity table shares three keys with many
/// small vocabularies, and must not bridge them into one.
/// Two tables never join each other: records with fields in common chain
/// into one vocabulary no branch compares, and bridge the branches that
/// each touches one of them (#111). A table joins the branches it is keyed by.
fn joins(a: &Site, b: &Site) -> bool {
    let (common, half) = shared(&a.values, &b.values);
    match (a.form, b.form) {
        (Form::Table, Form::Table) => return false,
        (Form::Table, _) | (_, Form::Table) => return half,
        _ => {}
    }
    common >= 3 || (common >= 2 && half)
}

fn root(parent: &[usize], mut i: usize) -> usize {
    while let Some(&p) = parent.get(i).filter(|&&p| p != i) {
        i = p;
    }
    i
}

/// Sites joined into vocabularies, each in the order its sites were found.
fn clusters<'a>(sites: &[&'a Site], workers: usize) -> Vec<Vec<&'a Site>> {
    let index: Vec<usize> = (0..sites.len()).collect();
    // Which later sites each joins: every pair, so the costly part, spread
    // over the cores (#77). The joining itself stays in order, as before.
    let later = |&i: &usize| -> Vec<usize> {
        let Some(a) = sites.get(i) else { return Vec::new() };
        let after = sites.iter().enumerate().skip(i.saturating_add(1));
        after.filter(|(_, b)| joins(a, b)).map(|(j, _)| j).collect()
    };
    let mut parent: Vec<usize> = index.clone();
    for (i, joined) in parallel::map(&index, 64, workers, later).into_iter().enumerate() {
        for j in joined {
            let (ri, rj) = (root(&parent, i), root(&parent, j));
            if let Some(p) = parent.get_mut(rj) {
                *p = ri;
            }
        }
    }
    let mut groups: Vec<(usize, Vec<&Site>)> = Vec::new();
    for (i, site) in sites.iter().enumerate() {
        let r = root(&parent, i);
        match groups.iter_mut().find(|(g, _)| *g == r) {
            Some((_, members)) => members.push(site),
            None => groups.push((r, vec![site])),
        }
    }
    groups.into_iter().map(|(_, members)| members).collect()
}

/// One vocabulary's findings, or none when nobody branches on it or it is allowed.
fn judge(group: &[&Site], all: &Found, rules: &Rules) -> Vec<Finding> {
    let branches: Vec<&Site> = group.iter().copied().filter(|s| s.form == Form::Branch).collect();
    let tags: BTreeSet<&String> = group.iter().flat_map(|s| &s.values).collect();
    let joined: Vec<&Site> = all.weak.iter().filter(|w| w.values.iter().all(|v| tags.contains(v))).collect();
    // A vocabulary nobody branches on is data (a family of records), not
    // dispatch. A table alone does not establish one for two-armed sites to
    // join: each table is its own group, so each would count them again.
    if branches.is_empty() {
        return Vec::new();
    }
    if rules.allowed.iter().any(|a| a.iter().all(|v| tags.contains(v))) {
        return Vec::new();
    }
    // Tables keyed by this vocabulary, one per file (rows of one matrix are
    // one table): one is its registry; several are its knowledge scattered.
    // Keyed by it means every key is a tag a branch compares: a literal with
    // a field no branch names (`{ id, name, slug }`) is a record (#111).
    let compared: BTreeSet<&String> = branches.iter().chain(&joined).flat_map(|s| &s.values).collect();
    let mut keyed: Vec<&Site> = Vec::new();
    for t in group.iter().copied().filter(|s| s.form == Form::Table && s.values.iter().all(|v| compared.contains(v))) {
        match keyed.iter_mut().find(|k| k.file == t.file) {
            // The one a new tag can miss speaks for its file.
            Some(k) if k.exhaustive && !t.exhaustive => *k = t,
            Some(_) => {}
            None => keyed.push(t),
        }
    }
    let scattered = keyed.len() > 1;
    let mut counted: Vec<&Site> = branches.into_iter().chain(joined).collect();
    if scattered {
        counted.extend(&keyed);
    }
    // Only subjects are looked up: a table has no name to be indexed by.
    let names: BTreeSet<&str> = counted.iter().filter(|s| s.form == Form::Branch).map(|s| s.name.as_str()).collect();
    let lookups = names.iter().map(|n| all.lookups.get(*n).copied().unwrap_or(0)).sum();
    let registry = if scattered { None } else { keyed.first().copied() };
    report(&counted, registry, lookups, rules)
}

/// The tags of a vocabulary, most used first.
fn tags_of(group: &[&Site]) -> Vec<String> {
    let mut freq: BTreeMap<&str, usize> = BTreeMap::new();
    for v in group.iter().flat_map(|s| &s.values) {
        *freq.entry(v).or_insert(0) += 1;
    }
    let mut tags: Vec<(&str, usize)> = freq.into_iter().collect();
    tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    tags.into_iter().map(|(t, _)| t.to_owned()).collect()
}

/// A file's key: the first three tags, alphabetically, that its own sites
/// compare — what nothing outside the file can change.
fn key_of(here: &[&Site]) -> String {
    let own: BTreeSet<&str> = here.iter().flat_map(|s| &s.values).map(String::as_str).collect();
    own.into_iter().take(3).collect::<Vec<_>>().join("|")
}

/// The findings for one vocabulary: one per file holding a site a new tag
/// can miss. The exhaustive ones still name their file's key, so making one
/// `switch` exhaustive does not rename the finding on the rest (#142).
fn report(all: &[&Site], registry: Option<&Site>, lookups: usize, rules: &Rules) -> Vec<Finding> {
    let group: Vec<&Site> = all.iter().copied().filter(|s| !s.exhaustive).collect();
    let mut files: Vec<(&str, Vec<&Site>)> = Vec::new();
    for s in group.iter().copied() {
        match files.iter_mut().find(|(f, _)| *f == s.file) {
            Some((_, here)) => here.push(s),
            None => files.push((&s.file, vec![s])),
        }
    }
    let Some(severity) = rules.grade(group.len(), files.len()) else { return Vec::new() };
    let tags = tags_of(&group);
    let subjects: BTreeSet<&str> = group.iter().filter(|s| s.form == Form::Branch).map(|s| s.name.as_str()).collect();
    let subjects = subjects.into_iter().collect::<Vec<_>>();
    let shown = tags.iter().take(5).map(String::as_str).collect::<Vec<_>>().join(", ");
    let more = if tags.len() > 5 { ", …" } else { "" };
    let by = if subjects.is_empty() { "tables".to_owned() } else { subjects.join(", ") };
    let table_count = group.iter().filter(|s| s.form == Form::Table).count();
    let tables = if table_count > 0 { format!("; {table_count} of them per-member tables") } else { String::new() };
    let cure = match registry {
        Some(r) => format!("the table at {}:{} already holds it — route these through it", r.file, r.line),
        None if lookups > 0 => format!(
            "{lookups} lookup(s) by {} already dispatch through a table — route these through it",
            subjects.join("/")
        ),
        None => "an interface (a table of handlers, a method per member) makes a new member one edit".to_owned(),
    };
    let (total, spread) = (group.len(), files.len());
    files
        .into_iter()
        .map(|(file, here)| {
            let line = here.iter().map(|s| s.line).min().unwrap_or(0);
            let own: Vec<&Site> = all.iter().copied().filter(|s| s.file == file).collect();
            let key = key_of(&own);
            let message = format!(
                "{{{shown}{more}}} is dispatched on in {total} places across {spread} files ({} here; by {by}{tables}) — {cure}. {CLOSED}",
                here.len()
            );
            let mut f = Finding::new("tag-dispatch", "branch", severity, file, line, &key, &message);
            f.measure = u64::try_from(here.len()).ok();
            f
        })
        .collect()
}
