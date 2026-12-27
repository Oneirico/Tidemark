//! The tidemark itself: the debt a repository already had, recorded so that it
//! passes while anything NEW fails. A finding's key is line-independent
//! (check, rule, file and what was found — never the line number), so moving
//! code does not make old debt look new.
//!
//! Per key the baseline stores how many there were (`n`) and, for a measured
//! finding such as a file's length, the largest measure (`m`). A key whose
//! findings measure differently stores each of them too (`ms`, #180:
//! `measures`). A run fails a key whose count rose or whose measure grew. The
//! baseline may only fall: rewriting it keeps, per key, the smaller of then and
//! now — unless the caller explicitly accepts new debt, which a reviewer then
//! sees in the diff.
//!
//! FLOORS are the other direction (#18): a count that may not FALL — a test
//! file's number of tests. The baseline keeps the highest seen, and a run whose
//! count is below it gets a finding. Rewriting raises a floor automatically;
//! lowering one takes `--accept-new`, the same reviewed step as raising the mark.
//!
//! The file is parsed strictly (ADR-0003 §1): in the JavaScript a misspelt
//! count read as `undefined` and a `null` floor compared as 0, and both passed
//! debt the intact file failed. Here neither can be built.
//!
//! The file is written one entry and one floor per line, sorted (#43): two
//! pull requests that each move the mark then touch different lines, and git
//! merges them unless the lines are neighbours. The JSON is the same, so a
//! Tidemark that wrote the older, nested layout reads this one, and this one
//! reads that.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::checks::finding::{BaselineState, Finding, Severity};
use crate::engine::Error;

pub const BASELINE_VERSION: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// How many findings the key had.
    pub n: u32,
    /// For a measured key, the largest measure.
    pub m: Option<u64>,
    /// Each finding's measure, largest first, when they differ; else empty. An
    /// older Tidemark wrote none, so an entry without it may hold several
    /// measures all the same: each finding under it is held to `m`.
    pub ms: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Baseline {
    /// `check|rule|file|key` → entry.
    pub entries: BTreeMap<String, Entry>,
    /// `check|file|key` → a count that may not fall.
    pub floors: BTreeMap<String, u64>,
}

/// The file's shape. serde already refuses a fraction, a negative or a `null`
/// where an integer is due; what it would let through is closed here.
mod file {
    use std::collections::BTreeMap;
    use std::fmt;
    use std::marker::PhantomData;

    use serde::Deserialize;
    use serde::de::{Deserializer, Error as _, MapAccess, Visitor};

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Read {
        // Checked before this parse; named so `deny_unknown_fields` accepts it.
        #[serde(rename = "version")]
        pub _version: u32,
        #[serde(deserialize_with = "unique")]
        pub entries: BTreeMap<String, RawEntry>,
        #[serde(default, deserialize_with = "unique")]
        pub floors: BTreeMap<String, u64>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct RawEntry {
        pub n: u32,
        // `default` alone would read `"m": null` as no measure, and an
        // unmeasured key never grows.
        #[serde(default, deserialize_with = "present")]
        pub m: Option<u64>,
        #[serde(default, deserialize_with = "present")]
        pub ms: Option<Vec<u64>>,
    }

    fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
        T::deserialize(d).map(Some)
    }

    /// A map that refuses a repeated key: JSON readers keep the last, so a
    /// second copy of an entry would silently replace the first.
    fn unique<'de, D, V>(d: D) -> Result<BTreeMap<String, V>, D::Error>
    where
        D: Deserializer<'de>,
        V: Deserialize<'de>,
    {
        struct Unique<V>(PhantomData<V>);
        impl<'de, V: Deserialize<'de>> Visitor<'de> for Unique<V> {
            type Value = BTreeMap<String, V>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut out = BTreeMap::new();
                while let Some((k, v)) = map.next_entry::<String, V>()? {
                    if out.contains_key(&k) {
                        return Err(A::Error::custom(format!("duplicate key `{k}`")));
                    }
                    out.insert(k, v);
                }
                Ok(out)
            }
        }
        d.deserialize_map(Unique(PhantomData))
    }
}

/// None when there is no file. A file that is not exactly a version-2 baseline
/// (a missing count, an unknown field, a negative or fractional number) is an error.
pub fn read_baseline(path: &Path) -> Result<Option<Baseline>, Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::Baseline(format!("{}: {e}", path.display()))),
    };
    parse_baseline(&text, &path.display().to_string()).map(Some)
}

/// The text of a baseline file; `name` heads each error. Apart from the read
/// for the merge driver (#90), which is handed git's temporary copies.
pub fn parse_baseline(text: &str, name: &str) -> Result<Baseline, Error> {
    let at = |m: String| Error::Baseline(format!("{name}: {m}"));
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| at(e.to_string()))?;
    // The version first, so a file of another version is named as such rather
    // than as a list of fields this one does not know.
    match value.get("version") {
        Some(v) if v.as_u64() == Some(u64::from(BASELINE_VERSION)) => {}
        Some(v) if v.as_u64() == Some(1) => {
            return Err(at(format!(
                "baseline version 1 was written by the JavaScript Tidemark; this Tidemark reads version {BASELINE_VERSION}. \
                 Record it again: delete the file and run `tidemark baseline`"
            )));
        }
        Some(v) => {
            return Err(at(format!("baseline version {v}, this Tidemark reads {BASELINE_VERSION}. {NEWER}")));
        }
        None => return Err(at(format!("no baseline version; this Tidemark reads {BASELINE_VERSION}"))),
    }
    let read: file::Read = serde_json::from_str(text).map_err(|e| at(unread(&e.to_string())))?;
    let mut entries = BTreeMap::new();
    for (k, e) in read.entries {
        if k.matches('|').count() < 3 {
            return Err(at(format!("entry `{k}` is not `check|rule|file|key`")));
        }
        if e.n == 0 {
            return Err(at(format!("entry `{k}` has n 0; an entry records at least one finding")));
        }
        let listed = e.ms.is_some();
        let entry = Entry { n: e.n, m: e.m, ms: e.ms.unwrap_or_default() };
        if let Some(wrong) = entry.malformed().filter(|_| listed) {
            return Err(at(format!("entry `{k}` has {wrong}")));
        }
        entries.insert(k, entry);
    }
    if let Some(k) = read.floors.keys().find(|k| k.matches('|').count() < 2) {
        return Err(at(format!("floor `{k}` is not `check|file|key`")));
    }
    Ok(Baseline { entries, floors: read.floors })
}

/// What to do about a file a newer version wrote.
const NEWER: &str = "If a newer Tidemark wrote the file, move this one to that version (the CI's pin, or your install), \
                     or restore the file from before the rewrite: docs/adopting.md, Moving to a new version";

/// Why the file does not parse; a field it does not know may be a newer version's.
fn unread(why: &str) -> String {
    if why.starts_with("unknown field") { format!("{why}. {NEWER}") } else { why.to_owned() }
}

/// Sorted keys, one entry or floor per line, trailing newline; creates `.tidemark/`.
pub fn write_baseline(path: &Path, baseline: &Baseline) -> Result<(), Error> {
    let io = |m: String| Error::Io(format!("{}: {m}", path.display()));
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| io(e.to_string()))?;
    }
    let text = render(baseline).map_err(|e| io(e.to_string()))?;
    std::fs::write(path, text).map_err(|e| io(e.to_string()))
}

/// The file's text. Keys go through serde_json so a quote or a control
/// character in a path is escaped as any JSON writer would.
fn render(baseline: &Baseline) -> Result<String, serde_json::Error> {
    let entries = baseline.entries.iter().map(|(k, e)| entry_member(k, e));
    let mut out = format!("{{\n  \"version\": {BASELINE_VERSION},\n  \"entries\": ");
    push_object(&mut out, &entries.collect::<Result<Vec<_>, _>>()?);
    if !baseline.floors.is_empty() {
        let floors = baseline.floors.iter().map(|(k, f)| floor_member(k, *f));
        out.push_str(",\n  \"floors\": ");
        push_object(&mut out, &floors.collect::<Result<Vec<_>, serde_json::Error>>()?);
    }
    out.push_str("\n}\n");
    Ok(out)
}

/// One entry's line, without its comma.
fn entry_member(k: &str, e: &Entry) -> Result<String, serde_json::Error> {
    let m = e.m.map(|m| format!(", \"m\": {m}")).unwrap_or_default();
    let ms = match e.ms.as_slice() {
        [] => String::new(),
        ms => format!(", \"ms\": [{}]", ms.iter().map(u64::to_string).collect::<Vec<_>>().join(", ")),
    };
    Ok(format!("{}: {{\"n\": {}{m}{ms}}}", serde_json::to_string(k)?, e.n))
}

/// One floor's line, without its comma.
fn floor_member(k: &str, f: u64) -> Result<String, serde_json::Error> {
    Ok(format!("{}: {f}", serde_json::to_string(k)?))
}

/// `{}` when empty, else one member per line at four spaces.
fn push_object(out: &mut String, members: &[String]) {
    if members.is_empty() {
        out.push_str("{}");
        return;
    }
    out.push_str("{\n    ");
    out.push_str(&members.join(",\n    "));
    out.push_str("\n  }");
}

/// Entries of other files are not this run's business: keys are
/// `check|rule|file|key`, floors `check|file|key`.
pub fn in_files(mut mark: Baseline, changed: Option<&BTreeSet<String>>) -> Baseline {
    let Some(changed) = changed else { return mark };
    mark.entries.retain(|k, _| k.split('|').nth(2).is_some_and(|f| changed.contains(f)));
    mark.floors.retain(|k, _| k.split('|').nth(1).is_some_and(|f| changed.contains(f)));
    mark
}

/// The findings under one key, in run order: where each is, and its measure.
#[derive(Default)]
struct Tally(Vec<(usize, Option<u64>)>);

impl Tally {
    /// Every finding's measure; None when one has none.
    fn measures(&self) -> Option<Vec<u64>> {
        self.0.iter().map(|(_, m)| *m).collect()
    }

    /// The entry that records these findings and nothing above them.
    fn entry(&self) -> Entry {
        self.measures().map_or_else(
            || {
                let n = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
                Entry::flat(n, self.0.iter().filter_map(|(_, m)| *m).max())
            },
            Entry::of_measures,
        )
    }

    /// Which of the findings `entry` holds; the rest are new.
    ///
    /// Against each measure recorded, one to one, only the finding that has
    /// none left is new. Against one largest measure, the first `n` are held,
    /// and when it grew none is: which finding it was is not recorded.
    fn held(&self, entry: Option<&Entry>) -> Vec<bool> {
        let Some(e) = entry else { return vec![false; self.0.len()] };
        if let Some(measures) = self.measures().filter(|_| !e.ms.is_empty()) {
            return measures::within(&e.ms, &measures);
        }
        let largest = self.0.iter().filter_map(|(_, m)| *m).max();
        let grew = matches!((e.m, largest), (Some(w), Some(m)) if m > w);
        (0..self.0.len()).map(|i| !grew && i < e.n as usize).collect()
    }
}

fn tally(findings: &[Finding]) -> BTreeMap<String, Tally> {
    let mut out: BTreeMap<String, Tally> = BTreeMap::new();
    for (i, f) in findings.iter().enumerate() {
        out.entry(f.baseline_key()).or_default().0.push((i, f.measure));
    }
    out
}

/// Whether this run judged the key's check; one it skipped (`--only`) keeps its entries.
fn ran_check(key: &str, ran: Option<&[String]>) -> bool {
    let check = key.split('|').next().unwrap_or(key);
    ran.is_none_or(|r| r.iter().any(|c| c == check))
}

/// An entry of the mark that this run found smaller: what it was, and what it is
/// now (`n` 0 when the key is gone). A consumer counts a finding fixed by it (#143).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fell {
    pub key: String,
    pub was: Entry,
    pub now: Entry,
}

/// Set each finding's `baseline` state; return the entries of `was` that fell
/// (gone, fewer, or measuring less). `ran`: checks this run ran; entries of
/// others are left alone. None = every check ran.
///
/// Which findings of a key are inherited and which are new: `Tally::held`.
pub fn compare(findings: &mut [Finding], was: Option<&Baseline>, ran: Option<&[String]>) -> Vec<Fell> {
    let now = tally(findings);
    for (k, t) in &now {
        let held = t.held(was.and_then(|b| b.entries.get(k)));
        for ((at, _), held) in t.0.iter().zip(held) {
            if let Some(f) = findings.get_mut(*at) {
                f.baseline = Some(if held { BaselineState::Unchanged } else { BaselineState::New });
            }
        }
    }
    let judged = was.into_iter().flat_map(|b| &b.entries).filter(|(k, _)| ran_check(k, ran));
    judged
        .map(|(k, was)| {
            let now = now.get(k).map_or(Entry::flat(0, None), Tally::entry);
            Fell { key: k.clone(), was: was.clone(), now }
        })
        .filter(|f| f.was.fell_to(&f.now))
        .collect()
}

/// The entries to write: shrink-only unless `accept_new`; no baseline records everything.
pub fn next_entries(
    findings: &[Finding],
    was: Option<&Baseline>,
    accept_new: bool,
    ran: Option<&[String]>,
) -> BTreeMap<String, Entry> {
    let now = tally(findings);
    // A run limited to some checks (`--only`) leaves the others' entries as they were.
    let skipped = was.into_iter().flat_map(|b| &b.entries).filter(|(k, _)| !ran_check(k, ran));
    let mut out: BTreeMap<String, Entry> = skipped.map(|(k, e)| (k.clone(), e.clone())).collect();
    for (k, t) in &now {
        let entry = was.and_then(|b| b.entries.get(k));
        let next = if accept_new {
            accepted(entry, t, findings)
        } else if was.is_none() {
            Some(t.entry())
        } else {
            entry.map(|e| e.lower(&t.entry()))
        };
        out.extend(next.map(|e| (k.clone(), e)));
    }
    out
}

/// The entry `--accept-new` writes: what is there, but for what may not be
/// accepted wholesale (a hidden bidi character, a leaked secret: #19, #25),
/// which only a reasoned waiver on its line clears. What of that is above the
/// mark stays above it: it is written with the findings the mark held, lowered
/// as without `--accept-new`, and the accepted ones beside them.
fn accepted(was: Option<&Entry>, t: &Tally, findings: &[Finding]) -> Option<Entry> {
    let refused = |at: usize| findings.get(at).is_none_or(|f| f.no_accept);
    let marked = t.0.iter().copied().zip(t.held(was));
    let (kept, taken): (Vec<_>, Vec<_>) = marked.partition(|((at, _), held)| *held || refused(*at));
    if kept.iter().all(|(_, held)| *held) {
        return Some(t.entry());
    }
    let of = |part: Vec<((usize, Option<u64>), bool)>| {
        let part = Tally(part.into_iter().map(|(f, _)| f).collect());
        (!part.0.is_empty()).then(|| part.entry())
    };
    let kept = was.zip(of(kept)).map(|(was, kept)| was.lower(&kept));
    match (kept, of(taken)) {
        (Some(kept), Some(taken)) => Some(kept.and(&taken)),
        (kept, taken) => kept.or(taken),
    }
}

/// A `fell` finding (state New) for every floor the run fell below; a missing measurement counts as 0.
pub fn compare_floors(now: &BTreeMap<String, u64>, was: Option<&Baseline>, ran: Option<&[String]>) -> Vec<Finding> {
    let Some(was) = was else { return Vec::new() };
    let mut out = Vec::new();
    for (k, &floor) in &was.floors {
        let value = now.get(k).copied().unwrap_or(0);
        if !ran_check(k, ran) || value >= floor {
            continue;
        }
        let mut parts = k.splitn(3, '|');
        let (check, file, rest) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let message = format!(
            "{rest} fell from {floor} to {value} — what was removed, and why? \
             (`tidemark baseline --accept-new` records it, in a reviewed diff)"
        );
        let mut f = Finding::new(check, "fell", Severity::Medium, file, 0, rest, &message);
        f.baseline = Some(BaselineState::New);
        out.push(f);
    }
    out
}

/// Floors to write: each rises to now; one falls only with `accept_new`.
pub fn next_floors(
    now: &BTreeMap<String, u64>,
    was: Option<&Baseline>,
    accept_new: bool,
    ran: Option<&[String]>,
) -> BTreeMap<String, u64> {
    let floors = was.map(|b| &b.floors);
    // A skipped check keeps its floors; without `accept_new` a vanished file
    // keeps its floor too, until the removal is accepted.
    let kept = floors.into_iter().flatten().filter(|(k, _)| !ran_check(k, ran) || !accept_new);
    let mut out: BTreeMap<String, u64> = kept.map(|(k, f)| (k.clone(), *f)).collect();
    for (k, &value) in now {
        let floor = floors.and_then(|f| f.get(k)).copied();
        let next = if accept_new { value } else { floor.map_or(value, |f| f.max(value)) };
        out.insert(k.clone(), next);
    }
    out
}

mod measures;
pub mod merge;
pub mod moves;

#[cfg(test)]
mod tests;
