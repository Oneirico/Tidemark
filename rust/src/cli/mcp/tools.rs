//! The MCP server's tools. A malformed call is a JSON-RPC error
//! (`INVALID_PARAMS`); Tidemark failing to run — a broken config, a commit
//! git cannot find — is a result with `isError`, which the agent reads.
//! Findings above the mark are a result like any other: the report says so.
use std::collections::BTreeSet;
use std::path::{Component, Path};

use serde_json::{Map, Value, json};

use super::super::explain;
use super::super::{
    Format, VERSION, ages, baseline_path, error_text, judged, parse_args, renames, render, repository_files,
};
use super::{Failure, INVALID_PARAMS};
use crate::checks::finding::Finding;
use crate::engine::Error;
use crate::engine::baseline::{compare, compare_floors, in_files, read_baseline};
use crate::engine::config::load_config;
use crate::engine::run::{RunOptions, Tree, run_with};
use crate::report::{Changed, Mark, View, explained_text};

pub(super) fn list() -> Value {
    json!([
        {
            "name": "check",
            "title": "Check against the mark",
            "description": "Run Tidemark's gate. With `files`, only those files, with the checks that read one \
                file at a time — fast, for after an edit. Without, the whole repository against its baseline, \
                or against the commit `base` names. Says what is above the mark and what to do about each.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "files": { "type": "array", "items": { "type": "string" },
                        "description": "Paths relative to the repository's root" },
                    "base": { "type": "string", "description": "A commit or branch: judge against the mark as it stood there" },
                    "format": { "type": "string", "enum": ["text", "json"], "description": "Default text" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        },
        {
            "name": "explain",
            "title": "Why a check failed",
            "description": "What a check looks for, its settings and defaults, and how to waive a finding. Give `check` as the id or the \
                `check/rule` a finding names; with `file`, also what that check finds in that file now.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "check": { "type": "string", "description": "e.g. size or complexity/cyclomatic" },
                    "file": { "type": "string", "description": "A path relative to the repository's root" }
                },
                "required": ["check"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        }
    ])
}

fn invalid(why: impl Into<String>) -> Failure {
    (INVALID_PARAMS, why.into())
}

fn text_result(text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

pub(super) fn call(params: &Value, root: &Path) -> Result<Value, Failure> {
    let name = params.get("name").and_then(Value::as_str).ok_or_else(|| invalid("tools/call needs a name"))?;
    let empty = Map::new();
    let args = match params.get("arguments") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(m)) => m,
        Some(_) => return Err(invalid("arguments must be an object")),
    };
    let ran = match name {
        "check" => check(args, root)?,
        "explain" => explain(args, root)?,
        other => return Err(invalid(format!("unknown tool: {other}"))),
    };
    Ok(match ran {
        Ok(text) => text_result(text, false),
        Err(e) => text_result(error_text(&e), true),
    })
}

/// Refuses an argument the tool does not take, as the config does a key.
fn known(args: &Map<String, Value>, names: &[&str]) -> Result<(), Failure> {
    match args.keys().find(|k| !names.contains(&k.as_str())) {
        Some(k) => Err(invalid(format!("unknown argument: {k}"))),
        None => Ok(()),
    }
}

fn string<'a>(args: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>, Failure> {
    match args.get(name) {
        None => Ok(None),
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s)),
        Some(_) => Err(invalid(format!("{name} must be a non-empty string"))),
    }
}

/// A path inside the repository, as the run names files: relative, with `/`,
/// without `.` or `..`. Anything else is refused, not resolved.
fn repository_path(raw: &str) -> Result<String, Failure> {
    let refuse = || invalid(format!("{raw:?} is not a path inside the repository, relative to its root"));
    let mut parts = Vec::new();
    for part in Path::new(raw).components() {
        match part {
            Component::Normal(p) => parts.push(p.to_str().ok_or_else(refuse)?),
            Component::CurDir => {}
            _ => return Err(refuse()),
        }
    }
    if parts.is_empty() || raw.contains('\\') {
        return Err(refuse());
    }
    Ok(parts.join("/"))
}

type Ran = Result<String, Error>;

fn check(args: &Map<String, Value>, root: &Path) -> Result<Ran, Failure> {
    known(args, &["files", "base", "format"])?;
    let format = match string(args, "format")? {
        None | Some("text") => Format::Text,
        Some("json") => Format::Json,
        Some(_) => return Err(invalid("format must be text or json")),
    };
    let base = string(args, "base")?;
    let Some(files) = args.get("files") else { return Ok(whole(root, base, format)) };
    let files = files.as_array().ok_or_else(|| invalid("files must be a list of paths"))?;
    if base.is_some() {
        return Err(invalid("give files or base, not both: files are judged against the baseline"));
    }
    let mut set = BTreeSet::new();
    for f in files {
        set.insert(repository_path(f.as_str().ok_or_else(|| invalid("files must be a list of paths"))?)?);
    }
    if set.is_empty() {
        return Err(invalid("files is empty: leave it out to check the whole repository"));
    }
    Ok(of_files(root, &set, None, format))
}

/// The whole repository, as `tidemark check [--base]` runs it.
fn whole(root: &Path, base: Option<&str>, format: Format) -> Ran {
    let mut argv: Vec<String> = vec!["check".into(), "--root".into(), root.display().to_string()];
    if let Some(b) = base {
        argv.extend(["--base".to_owned(), b.to_owned()]);
    }
    if format == Format::Json {
        argv.extend(["--format".to_owned(), "json".to_owned()]);
    }
    let args = parse_args(&argv, root).map_err(Error::Config)?;
    judged(&args).map(|(_, body)| body.unwrap_or_default())
}

/// `files` alone, by the checks that read one file at a time, against the
/// baseline's entries for them: `check --changed` with the files named.
fn of_files(root: &Path, files: &BTreeSet<String>, only: Option<Vec<String>>, format: Format) -> Ran {
    let config = load_config(root)?;
    let options = RunOptions {
        only,
        changed: Some(files.clone()),
        within: repository_files(root)?,
        now: ages::now(root),
        ..RunOptions::default()
    };
    let mut run = run_with(root, config, Tree::Disk, &options)?;
    let whole = read_baseline(&baseline_path(root))?;
    let was = whole.clone().map(|b| in_files(b, Some(files)));
    let shrunk = compare(&mut run.findings, was.as_ref(), Some(&run.ran));
    let fresh = run.findings.iter().any(Finding::is_new);
    let renamed = renames::hint(root, &run, whole.as_ref(), fresh, Some(files));
    let mut findings: Vec<Finding> = std::mem::take(&mut run.findings);
    findings.extend(compare_floors(&run.floors, was.as_ref(), Some(&run.ran)));
    let origin = crate::cli::origin::origin_of(root);
    let view = View {
        root: &origin.root,
        commit: origin.commit.as_deref(),
        version: VERSION,
        files: run.files,
        findings: &findings,
        ran: &run.ran,
        waived: &run.waived,
        shrunk: &shrunk,
        gating: true,
        strict: false,
        mark: Mark::Baseline,
        changed: Some(Changed {
            against: "HEAD",
            files: run.sources.iter().filter(|f| files.contains(&f.rel)).count() + run.stylesheets,
            skipped: &run.skipped,
        }),
        hotspots: None,
        hotspots_window: None,
        coupling: None,
        follows: None,
        records: None,
        health: run.health.as_ref(),
        coverage: run.coverage.as_ref(),
        inventory: None,
        report_only: &run.report_only,
        renamed: renamed.as_ref(),
    };
    Ok(render(format, &view))
}

fn explain(args: &Map<String, Value>, root: &Path) -> Result<Ran, Failure> {
    known(args, &["check", "file"])?;
    let asked = string(args, "check")?.ok_or_else(|| invalid("explain needs check: an id such as size"))?;
    let explained = explain::find(asked)
        .map_err(|unknown| invalid(format!("{unknown} the checks are {}", explain::ids().join(", "))))?;
    let mut text = explained_text(&explained, VERSION);
    let Some(file) = string(args, "file")? else { return Ok(Ok(text)) };
    let file = repository_path(file)?;
    let Some(c) = crate::checks::by_id(&explained.id).filter(|c| c.per_file()) else {
        let id = &explained.id;
        text.push_str(&match crate::checks::by_id(id) {
            Some(_) => {
                format!("\n{id} reads the whole repository: call check without files to see its findings.\n")
            }
            None => format!("\n{id} is not a check this server runs on one file.\n"),
        });
        return Ok(Ok(text));
    };
    let files = BTreeSet::from([file]);
    Ok(of_files(root, &files, Some(vec![c.id().to_owned()]), Format::Text).map(|report| text + "\n" + &report))
}
