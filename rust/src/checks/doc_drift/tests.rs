use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::checks::context::{DocFile, Edit};
use crate::checks::documents::NO_DOCUMENTS;

/// The files the run reads, besides the documents.
const READ: [&str; 4] = ["src/a.js", "src/b.js", "action.yml", "package-lock.json"];

/// `README.md` last committed as commit 3; `src/a.js` changed by `edits`.
fn history(edits: &[(usize, u64)], lines: u64) -> History {
    let edits: Vec<Edit> = edits.iter().map(|&(at, lines)| Edit { at, lines }).collect();
    let mut h = History::default();
    h.last.insert("README.md".to_owned(), 3);
    for path in READ {
        h.edits.insert(path.to_owned(), edits.clone());
        h.lines.insert(path.to_owned(), lines);
    }
    h.edits.insert("docs/guide.md".to_owned(), (4..20).map(|at| Edit { at, lines: 5 }).collect());
    h
}

fn findings(readme: &str, history: Option<&History>, settings: Value) -> Vec<Finding> {
    let others: Vec<String> = READ.iter().map(|p| (*p).to_owned()).collect();
    let markdown = vec![
        DocFile::new("README.md".to_owned(), readme.to_owned()),
        DocFile::new("docs/guide.md".to_owned(), "# Guide\n".to_owned()),
    ];
    let ctx = Ctx { others: &others, markdown: &markdown, history, ..Ctx::new(Path::new("."), &[]) };
    let settings = settings.as_object().cloned().unwrap_or_default();
    DocDrift
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| if let Output::Finding(f) = o { Some(f) } else { None })
        .collect()
}

fn keys(readme: &str, history: &History) -> Vec<String> {
    findings(readme, Some(history), json!({})).into_iter().map(|f| f.key).collect()
}

/// Ten commits after the README's last, each a line of a 100-line file.
fn busy() -> History {
    history(&(4..14).map(|at| (at, 1)).collect::<Vec<_>>(), 100)
}

#[test]
fn a_document_whose_named_file_changed_in_many_commits_since_it_did_drifts() {
    let readme = "# App\n\nThe entry is `src/a.js`; inputs are in [the action](action.yml).\n";
    let got = findings(readme, Some(&busy()), json!({}));
    assert_eq!(
        got.iter().map(|f| (f.file.as_str(), f.key.as_str(), f.line)).collect::<Vec<_>>(),
        [("README.md", "action.yml", 3), ("README.md", "src/a.js", 3)]
    );
    assert!(got.iter().all(|f| f.advisory && f.rule == "drift"), "report-only");
    assert!(got[1].message.contains("10 commit(s), 10 %"), "{}", got[1].message);
    // Nine commits are under the default ten; a lower `commits` reports them.
    let nine = history(&(4..13).map(|at| (at, 1)).collect::<Vec<_>>(), 100);
    assert!(keys("`src/a.js`", &nine).is_empty());
    assert_eq!(findings("`src/a.js`", Some(&nine), json!({"commits": 9})).len(), 1);
}

#[test]
fn a_few_commits_that_rewrote_much_of_a_file_drift_too() {
    let rewritten = history(&[(5, 30), (6, 30)], 100);
    assert_eq!(keys("Start at `src/a.js`.", &rewritten), ["src/a.js"]);
    let touched = history(&[(5, 10), (6, 10)], 100);
    assert!(keys("Start at `src/a.js`.", &touched).is_empty(), "20 % is under 50 %");
    assert_eq!(findings("Start at `src/a.js`.", Some(&touched), json!({"churn": 20})).len(), 1);
}

#[test]
fn a_commit_that_changed_the_document_too_counts_as_read_and_earlier_ones_do_not_count() {
    // Commits 0..=3 are the README's own last commit and those before it.
    let before = history(&(0..4).map(|at| (at, 50)).collect::<Vec<_>>(), 100);
    assert!(keys("`src/a.js`", &before).is_empty());
}

#[test]
fn whitespace_only_commits_do_not_count() {
    let reformatted = history(&(4..30).map(|at| (at, 0)).collect::<Vec<_>>(), 100);
    assert!(keys("`src/a.js`", &reformatted).is_empty());
}

#[test]
fn a_lockfile_another_document_an_unread_file_or_an_ignored_one_is_named_in_passing() {
    let h = busy();
    let readme = "Run `npm ci` (it reads `package-lock.json`); see [the guide](docs/guide.md).\n\n\
                  Vendored in `vendor/x/y.js`, built into `dist/app.js`.\n";
    assert!(keys(readme, &h).is_empty());
    let ignored = findings("`src/a.js`", Some(&h), json!({"ignore": ["src/**"]}));
    assert!(ignored.is_empty());
}

#[test]
fn a_path_given_as_an_example_or_said_to_be_absent_or_removed_is_not_judged() {
    let h = busy();
    for readme in [
        "Put a module anywhere, e.g. `src/a.js`.",
        "A file such as `src/a.js` is read.",
        "For example `src/a.js`.",
        "Put a module anywhere, such\nas `src/a.js`.",
        "There is no\n`src/a.js` here.",
        "There is no `src/a.js` here.",
        "`src/a.js` was removed.",
        "## Retired\n\n`src/a.js`.",
    ] {
        assert!(keys(readme, &h).is_empty(), "{readme}");
    }
    // The nearest misses: a word that only ends like an example's.
    assert_eq!(keys("Unlike `src/b.js`, `src/a.js` is read.", &h), ["src/a.js", "src/b.js"]);
}

#[test]
fn without_history_or_a_last_commit_for_the_document_nothing_is_reported() {
    assert!(findings("`src/a.js`", None, json!({})).is_empty());
    let mut h = busy();
    h.last.clear();
    assert!(keys("`src/a.js`", &h).is_empty(), "a document git has no commit for is new");
}

#[test]
fn only_doc_claims_documents_are_read_and_files_replaces_the_default() {
    let documents = &NO_DOCUMENTS;
    let none = serde_json::Map::new();
    assert!(reads(documents, &none, "README.md"));
    assert!(reads(documents, &none, "pkg/AGENTS.md"));
    assert!(!reads(documents, &none, "docs/guide.md"));
    assert!(!reads(documents, &none, "CHANGELOG.md"));
    let given = json!({"files": ["docs/*.md"]});
    let given = given.as_object().unwrap();
    assert!(reads(documents, given, "docs/guide.md"));
    assert!(!reads(documents, given, "README.md"));
}

#[test]
fn above_a_ceiling_a_finding_gates() {
    let readme = "`src/a.js` and `src/b.js`";
    let under = findings(readme, Some(&busy()), json!({"ceiling": 2}));
    assert!(under.iter().all(|f| f.advisory));
    let over = findings(readme, Some(&busy()), json!({"ceiling": 1}));
    assert_eq!(over.len(), 2);
    assert!(over.iter().all(|f| !f.advisory));
}

#[test]
fn settings_are_refused_by_name() {
    assert!(
        DocDrift
            .validate(json!({"commits": 3, "churn": 25, "ignore": ["a"], "ceiling": 0}).as_object().unwrap())
            .is_ok()
    );
    let refused = |v: Value| DocDrift.validate(v.as_object().unwrap()).unwrap_err();
    assert_eq!(refused(json!({"commits": 0})), "commits: must be an integer of at least 1");
    assert_eq!(refused(json!({"churn": "x"})), "churn: must be an integer of at least 1");
    assert_eq!(refused(json!({"commit": 3})), "commit: unknown setting");
}
