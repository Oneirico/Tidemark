//! A check's `reads()` is a declaration, so it can drift from what `run`
//! asks of a pack. These tests read each check's source and hold the two
//! together: a capability the code asks for is declared, unless it only
//! narrows what is read; a capability declared is asked for.
use std::collections::BTreeSet;
use std::path::Path;

use regex::Regex;

use super::{reads, table};
use crate::checks::{self, Need, Reads};
use crate::lang;

/// The pack helpers that ask a capability on a check's behalf.
const HELPERS: &[(&str, &str)] = &[
    ("functions_of", "functions"),
    ("tests_of", "testing"),
    ("imports_of", "modules"),
    ("local_imports_of", "modules"),
    ("strings_of", "modules"),
    ("packages_of", "modules"),
    ("assertion_literals", "gates"),
];

/// Capabilities a check asks for without skipping a file that lacks them:
/// it reads less of that file, or reads it some other way.
const OPTIONAL: &[(&str, &str)] = &[
    // Strings are scanned as prose when the pack has none.
    ("hidden-unicode", "text"),
    // A stub is found from `health`; `functions` only names it.
    ("stubs", "functions"),
    // Test files are not read; `testing` only marks tests in production files.
    ("duplication", "testing"),
    // Helpers that assert on a test's behalf: defined in the file, or imported.
    ("test-assertions", "functions"),
    ("test-assertions", "modules"),
    ("test-mocks", "functions"),
    ("test-mocks", "testing"),
    // A string target is read where the pack reads strings; Go's mocks name none.
    ("test-mocks", "gates"),
    // Tests are found by `testing`; functions only say what a test covers.
    ("test-mirror", "functions"),
    // Which function a pin sits in, where the pack has functions.
    ("source-pins", "functions"),
    // The scope a comparison sits in; without functions, the top level.
    ("tag-dispatch", "functions"),
    // A wrapper that only forwards, found among the file's functions.
    ("single-implementation", "functions"),
];

/// A check's own source: its file and its folder, its tests left out.
fn source(id: &str) -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/checks");
    let name = id.replace('-', "_");
    let mut text = std::fs::read_to_string(dir.join(format!("{name}.rs"))).unwrap();
    folder(&dir.join(&name), &mut text);
    text
}

/// The files under `dir`, its tests left out, at any depth.
fn folder(dir: &Path, text: &mut String) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() {
            folder(&entry.path(), text);
        } else if !file.starts_with("tests") {
            text.push_str(&std::fs::read_to_string(entry.path()).unwrap());
        }
    }
}

/// The capabilities, by `Caps` field, the source asks for.
fn asked(source: &str) -> BTreeSet<String> {
    let caps = Regex::new(r"caps\.(\w+)").unwrap();
    let mut out: BTreeSet<String> = caps.captures_iter(source).map(|c| c[1].to_owned()).collect();
    for (helper, cap) in HELPERS {
        if Regex::new(&format!(r"\b{helper}\(")).unwrap().is_match(source) {
            out.insert((*cap).to_owned());
        }
    }
    out
}

fn field(need: Need) -> &'static str {
    need.name.split('.').next().unwrap_or_default()
}

#[test]
fn every_capability_a_check_asks_for_is_declared_and_every_one_declared_is_asked_for() {
    let mut wrong = Vec::new();
    let mut excused = BTreeSet::new();
    for check in checks::all() {
        let id = check.id();
        let asked = asked(&source(id));
        let declared: BTreeSet<&str> = match check.reads() {
            Reads::Code(needs) => needs.iter().map(|n| field(*n)).collect(),
            Reads::NoSource => BTreeSet::new(),
        };
        for cap in &asked {
            if OPTIONAL.contains(&(id, cap.as_str())) {
                excused.insert((id, cap.clone()));
            } else if !declared.contains(cap.as_str()) {
                wrong.push(format!("{id} asks for `{cap}` and does not declare it"));
            }
        }
        for cap in declared {
            if !asked.contains(cap) {
                wrong.push(format!("{id} declares `{cap}` and never asks for it"));
            }
        }
    }
    // An excuse nothing needs is stale: it would hide a real omission later.
    for (id, cap) in OPTIONAL {
        if !excused.contains(&(*id, (*cap).to_owned())) {
            wrong.push(format!("{id} is excused `{cap}` and does not ask for it"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_check_that_needs_what_a_pack_lacks_skips_its_language_and_one_needing_nothing_reads_every_one() {
    let lacking = lang::packs().iter().find(|p| !Need::MOCKS.met(&p.caps)).unwrap();
    let mocks = checks::by_id("test-mocks").unwrap();
    assert_eq!(reads(mocks, lacking), Some(false));
    let having = lang::packs().iter().find(|p| Need::MOCKS.met(&p.caps)).unwrap();
    assert_eq!(reads(mocks, having), Some(true));
    // The nearest pass: `parse` needs nothing, so it reads every language.
    let parse = checks::by_id("parse").unwrap();
    assert!(lang::packs().iter().all(|p| reads(parse, p) == Some(true)));
    assert_eq!(reads(checks::by_id("doc-links").unwrap(), lacking), None);
}

#[test]
fn the_table_has_a_row_per_check_that_reads_source_and_names_the_rest() {
    let table = table();
    for check in checks::all() {
        let row = format!("| `{}` |", check.id());
        let listed = format!("`{}`", check.id());
        match check.reads() {
            Reads::Code(_) => assert!(table.contains(&row), "{}", check.id()),
            Reads::NoSource => assert!(!table.contains(&row) && table.contains(&listed), "{}", check.id()),
        }
    }
}

/// README.md's front page says how many checks there are; it said 43 when there were 47.
#[test]
fn the_readme_counts_every_check() {
    let readme = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../README.md")).unwrap();
    let said = Regex::new(r"(?m)^(\d+) checks, in ").unwrap();
    let count: usize = said.captures(&readme).expect("README.md says \"N checks, in …\"")[1].parse().unwrap();
    assert_eq!(count, checks::all().len());
}

/// docs/architecture.md is where the website takes its numbers from: each is worked out here again.
#[test]
fn the_architecture_page_counts_the_checks_by_group_and_by_language() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs");
    let page = std::fs::read_to_string(docs.join("architecture.md")).unwrap();
    let reference = std::fs::read_to_string(docs.join("checks.md")).unwrap();
    let all = checks::all();
    let code = all.iter().filter(|c| matches!(c.reads(), Reads::Code(_))).count();
    let mut want = vec![
        format!("runs {} checks over them", all.len()),
        format!("checks[\"{} checks\"]", all.len()),
        format!("\n{} checks, in five groups.", all.len()),
        format!(
            "Of the {}, {code} read source through a language pack. The other {} read",
            all.len(),
            all.len() - code
        ),
        format!("| Language | Of the {code} |"),
    ];
    for pack in lang::packs() {
        let read = all.iter().filter(|c| reads(**c, pack) == Some(true)).count();
        want.push(format!("(`{}`) | {read} |\n", pack.id));
    }
    // The groups are checks.md's headings, up to its table of languages; every check is in one.
    let (groups, _) = reference.split_once("\n## Languages\n").unwrap();
    let row = Regex::new(r"(?m)^\| `[a-z-]+` \|").unwrap();
    let mut grouped = 0;
    for group in groups.split("\n## ").skip(1) {
        let rows = row.find_iter(group).count();
        if rows > 0 {
            grouped += rows;
            want.push(format!("| {} | {rows} |\n", group.lines().next().unwrap()));
        }
    }
    assert_eq!(grouped, all.len());
    let missing: Vec<&String> = want.iter().filter(|w| !page.contains(w.as_str())).collect();
    assert!(missing.is_empty(), "docs/architecture.md does not say: {missing:?}");
}
