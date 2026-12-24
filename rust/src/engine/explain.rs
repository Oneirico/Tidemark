//! What Tidemark holds about one check, for `tidemark explain` (#156) and the
//! MCP server's `explain`: each fact is read from where a run or the config's
//! schema takes it, so the explanation cannot say otherwise. A finding can
//! also carry an id that is no check of `checks/`: `coverage`, `mutation`,
//! `waivers`, and `sarif:<tool>`. Those are answered here too.
use serde_json::{Map, Value};

use super::sarif::secret_scanner;
use super::schema::config_schema;
use crate::checks::{self, Check, Reads};
use crate::lang;

/// The ids that are no check of `checks/`, as `explain` takes them.
pub const OTHERS: &[&str] = &["coverage", "mutation", "waivers", "sarif"];

/// The checks whose high findings are marked `no_accept`: a finding carries
/// that, not its check, so a test holds this list to the checks' source.
const HIGH_NEVER_ACCEPTED: &[&str] = &["hidden-unicode", "mcp-tools"];

/// Whether `--accept-new` may record a finding once there is a baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accept {
    Yes,
    /// `tidemark mutate --record --accept-new`, not `baseline`.
    ByMutate,
    NotHigh,
    Never,
}

/// Its own settings: where in `.tidemark/config.json`, and the JSON Schema of
/// each as `tidemark schema` prints it.
#[derive(Debug, PartialEq)]
pub struct Settings {
    pub at: String,
    pub own: Map<String, Value>,
}

#[derive(Debug, PartialEq)]
pub struct Explained {
    pub id: String,
    pub title: String,
    pub description: String,
    /// What it reads, in a sentence's tail; None when it reads no file itself.
    pub reads: Option<String>,
    pub settings: Option<Settings>,
    /// A check of `checks/`, which also takes `exclude`, `mode` and `until`.
    pub native: bool,
    /// Whether a comment can waive its findings.
    pub waivable: bool,
    pub accept: Accept,
    /// The page of `docs/` that says more.
    pub page: &'static str,
}

/// The check `asked` names: an id, or the `check/rule` a finding shows.
pub fn explain(asked: &str) -> Option<Explained> {
    let id = asked.split('/').next().unwrap_or(asked);
    match id {
        "coverage" => Some(coverage()),
        "mutation" => Some(mutation()),
        "waivers" => Some(waivers()),
        "sarif" => Some(imported("<tool>")),
        _ => match id.strip_prefix("sarif:") {
            Some("") => None,
            Some(tool) => Some(imported(tool)),
            None => checks::by_id(id).map(native),
        },
    }
}

fn native(check: &dyn Check) -> Explained {
    let id = check.id();
    let own = check.settings().as_object().cloned().unwrap_or_default();
    Explained {
        id: id.to_owned(),
        title: check.title().to_owned(),
        description: check.description().to_owned(),
        reads: Some(reads(check)),
        settings: Some(Settings { at: format!("checks.{id}"), own }),
        native: true,
        waivable: true,
        accept: if HIGH_NEVER_ACCEPTED.contains(&id) { Accept::NotHigh } else { Accept::Yes },
        page: "checks.md",
    }
}

/// The languages whose pack has what the check needs, and those it skips.
fn reads(check: &dyn Check) -> String {
    let Reads::Code(_) = check.reads() else {
        return "no source file of a language: documents, manifests, settings or the tree".to_owned();
    };
    let ids = |read: bool| -> Vec<&str> {
        let packs = lang::packs().iter().filter(|p| super::languages::reads(check, p) == Some(read));
        packs.map(|p| p.id).collect()
    };
    let (mut read, skipped) = (ids(true), ids(false));
    if check.stylesheets() {
        read.push("stylesheets");
    }
    let not = if skipped.is_empty() { String::new() } else { format!("; not {}", skipped.join(", ")) };
    format!("{}{not}", read.join(", "))
}

/// The settings the config's schema has at `pointer`, written `at` in the file.
fn section(at: String, pointer: &str) -> Option<Settings> {
    let schema = config_schema();
    let own = schema.pointer(pointer)?.as_object()?.clone();
    Some(Settings { at, own })
}

fn other(id: &str, title: &str, description: &str, page: &'static str) -> Explained {
    Explained {
        id: id.to_owned(),
        title: title.to_owned(),
        description: description.to_owned(),
        reads: None,
        settings: None,
        native: false,
        waivable: true,
        accept: Accept::Yes,
        page,
    }
}

fn coverage() -> Explained {
    let description = "With --coverage, from the LCOV files each test layer's CI run wrote: a function no layer runs, one only end-to-end layers run, and one only tests that assert nothing run.";
    Explained {
        settings: section("coverage".to_owned(), "/properties/coverage/properties"),
        ..other("coverage", "Code the test layers do not run", description, "configuration.md")
    }
}

fn mutation() -> Explained {
    let description = "From `tidemark mutate`, never `check`: a bug planted under a test that pins source text left that test green, so the test does not notice what it reads.";
    Explained {
        settings: section("mutate".to_owned(), "/properties/mutate/properties"),
        // Its findings never pass through the waivers.
        waivable: false,
        accept: Accept::ByMutate,
        ..other("mutation", "A planted bug the test did not notice", description, "mutate.md")
    }
}

fn waivers() -> Explained {
    let description = "A `tidemark: allow <check>` with no reason after it waives nothing, and is a finding itself. Write the reason, or remove it. Runs always, and has no settings.";
    Explained { waivable: false, ..other("waivers", "A waiver says why", description, "configuration.md") }
}

fn imported(tool: &str) -> Explained {
    let description = format!(
        "The findings of another tool, read from the SARIF file `--import` names and ratcheted like Tidemark's own. The rules are the tool's: its documentation says what each means. Its name here is the SARIF driver's, in lower case with a dash for a space ({tool})."
    );
    Explained {
        settings: section(format!("sarif.{tool}"), "/properties/sarif/additionalProperties/properties"),
        accept: if secret_scanner(tool) { Accept::Never } else { Accept::Yes },
        ..other(&format!("sarif:{tool}"), "An imported tool's findings", &description, "wrapped-tools.md")
    }
}

#[cfg(test)]
#[path = "tests_explain.rs"]
mod tests;
