//! `error-reporting` (#125). Each service the repository names reports its
//! errors through a Sentry-protocol SDK, and does it safely. Off until
//! `entries` is written; an empty list turns it on with nothing adopted.
//!
//! An entry is a manifest, the SDK it must list, and the file that starts it.
//! Only those files are read: a test that mocks the SDK with a fake DSN is
//! never looked at.
//!
//!   not-configured  `entries` is empty: no service reports its errors;
//!   sdk-missing     the manifest is gone or does not list the SDK;
//!   init-missing    the init file is gone or calls no `init(`;
//!   dsn-literal     the init file writes a DSN rather than reading it from
//!                   the environment;
//!   pii             `sendDefaultPii: true` / `send_default_pii=True`;
//!   traces          `tracesSampleRate` / `traces_sample_rate` written above 0.
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::Problems;
use super::finding::{Finding, Severity};
use super::{Check, Output};

#[cfg(test)]
mod tests;

pub struct ErrorReporting;

const ID: &str = "error-reporting";
const ENTRIES: &str = "entries";
const FIELDS: [&str; 3] = ["manifest", "sdk", "init"];
const CONFIG: &str = ".tidemark/config.json";

struct Entry {
    manifest: String,
    sdk: String,
    init: String,
}

// Language-agnostic on purpose: the init file is one the config names, read as
// text, so the check needs no pack and has no language to skip.
static INIT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\binit\s*\(").ok());
static DSN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"["'`]https?://[^/@\s"'`]+@[^/"'`\s]+/\d+"#).ok());
static PII: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\bsendDefaultPii\s*:\s*true\b|\bsend_default_pii\s*=\s*True\b").ok());
static TRACES: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\b(?:tracesSampleRate\s*:|traces_sample_rate\s*=)\s*([0-9][0-9_]*(?:\.[0-9_]*)?(?:[eE][+-]?[0-9]+)?)")
        .ok()
});

const DEPENDENCY_TABLES: [&str; 4] = ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"];

impl Check for ErrorReporting {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Errors reported, and reported safely"
    }
    fn description(&self) -> &'static str {
        "A service whose manifest lacks its error-reporting SDK, whose init file starts none, or that writes its DSN, sends default PII or samples traces."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        entries(settings).map(|_| ())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            ENTRIES: {
                "type": "array",
                "description": "Each service that reports its errors: its manifest (`package.json`, `pyproject.toml`, …), the SDK the manifest must list (`@sentry/node`, `sentry-sdk`) and the file that calls its `init(`, all from the root. Off until set; an empty list reports that nothing is configured.",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": FIELDS,
                    "properties": {
                        "manifest": { "type": "string" },
                        "sdk": { "type": "string" },
                        "init": { "type": "string" },
                    },
                },
            },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let Ok(Some(entries)) = entries(settings) else { return Vec::new() };
        if entries.is_empty() {
            let message = "`error-reporting` is on with no `entries`: name each service's manifest, SDK and init file, or switch the check off.";
            let found = Finding::new(ID, "not-configured", Severity::Low, CONFIG, 0, "not-configured", message);
            return vec![Output::Finding(found)];
        }
        entries.iter().flat_map(|e| entry_findings(ctx, e)).map(Output::Finding).collect()
    }
}

/// `None` while `entries` is not written: the check is off.
fn entries(settings: &Map<String, Value>) -> Result<Option<Vec<Entry>>, String> {
    let mut p = Problems::default();
    p.unknown(settings, &[ENTRIES], "");
    if !settings.contains_key(ENTRIES) {
        return p.into_result(None);
    }
    let mut out = Vec::new();
    for (at, object) in p.objects(settings, ENTRIES) {
        p.unknown(object, &FIELDS, &at);
        let mut read = FIELDS.map(|f| p.present(object, f, &at));
        if let [Some(manifest), Some(sdk), Some(init)] = &mut read {
            out.push(Entry {
                manifest: std::mem::take(manifest),
                sdk: std::mem::take(sdk),
                init: std::mem::take(init),
            });
        }
    }
    p.into_result(Some(out))
}

fn read(ctx: &Ctx, rel: &str) -> Option<String> {
    ctx.read_tree(&[rel.to_owned()]).into_iter().find(|(r, _)| r == rel).map(|(_, text)| text)
}

fn entry_findings(ctx: &Ctx, entry: &Entry) -> Vec<Finding> {
    let mut out = Vec::new();
    let manifest = read(ctx, &entry.manifest);
    if !manifest.as_deref().is_some_and(|text| lists(&entry.manifest, text, &entry.sdk)) {
        let why = if manifest.is_some() { "does not list" } else { "is gone, so nothing lists" };
        let message = format!(
            "`{}` {why} `{}`: add it as a dependency, or correct the entry in `.tidemark/config.json`.",
            entry.manifest, entry.sdk
        );
        let key = format!("sdk-missing:{}:{}", entry.manifest, entry.sdk);
        out.push(Finding::new(ID, "sdk-missing", Severity::Medium, &entry.manifest, 0, &key, &message));
    }
    let Some(text) = read(ctx, &entry.init) else {
        out.push(init_missing(entry, "is gone"));
        return out;
    };
    let code = blank_comments(&text);
    if !INIT.as_ref().is_some_and(|re| re.is_match(&code)) {
        out.push(init_missing(entry, "calls no `init(`"));
    }
    out.extend(unsafe_settings(entry, &text, &code));
    out
}

fn init_missing(entry: &Entry, why: &str) -> Finding {
    let message = format!("`{}` {why}: call `{}`'s `init(` there, before the service starts.", entry.init, entry.sdk);
    let key = format!("init-missing:{}", entry.init);
    Finding::new(ID, "init-missing", Severity::Medium, &entry.init, 0, &key, &message)
}

/// The DSN, PII and tracing settings written in the init file. A DSN is
/// looked for in `text`, comments and all: commented out, its key is still
/// published. The settings are looked for in `code`, which has none.
fn unsafe_settings(entry: &Entry, text: &str, code: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut add = |rule: &str, before: &str, message: String| {
        let line = u32::try_from(before.matches('\n').count() + 1).unwrap_or(0);
        let key = format!("{rule}:{}", entry.init);
        out.push(Finding::new(ID, rule, Severity::Medium, &entry.init, line, &key, &message));
    };
    if let Some(m) = DSN.as_ref().and_then(|re| re.find(text)) {
        add(
            "dsn-literal",
            text.get(..m.start()).unwrap_or_default(),
            format!(
                "`{}` writes its DSN as a literal: read it from the environment (`process.env.SENTRY_DSN`, `os.environ[\"SENTRY_DSN\"]`), and rotate the key it published.",
                entry.init
            ),
        );
    }
    if let Some(m) = PII.as_ref().and_then(|re| re.find(code)) {
        add(
            "pii",
            code.get(..m.start()).unwrap_or_default(),
            format!(
                "`{}` turns on default PII (IP addresses, cookies, user details): remove the setting, and attach what a report needs on purpose.",
                entry.init
            ),
        );
    }
    let traces = TRACES.as_ref().and_then(|re| re.captures(code));
    if let Some((m, rate)) = traces.and_then(|c| Some((c.get(0)?, c.get(1)?)))
        && rate.as_str().replace('_', "").parse::<f64>().is_ok_and(|r| r > 0.0)
    {
        add(
            "traces",
            code.get(..m.start()).unwrap_or_default(),
            format!(
                "`{}` samples traces at {}: set the rate to 0, or read it from the environment where tracing is wanted.",
                entry.init,
                rate.as_str()
            ),
        );
    }
    out
}

/// Whether the manifest lists `sdk` as a dependency.
fn lists(manifest: &str, text: &str, sdk: &str) -> bool {
    if manifest.ends_with(".json") {
        let Ok(json) = serde_json::from_str::<Value>(text) else { return false };
        return DEPENDENCY_TABLES.iter().any(|t| json.get(t).and_then(|d| d.get(sdk)).is_some());
    }
    // `pyproject.toml`, `requirements.txt`, `Cargo.toml`, …: the name as a
    // whole token on a line that is not a comment.
    let Ok(token) = Regex::new(&format!(r#"(?:^|[\s"'\[,]){}(?:$|[\s"'\[\]=<>~!;,.@])"#, regex::escape(sdk))) else {
        return false;
    };
    text.lines().filter(|l| !l.trim_start().starts_with('#')).any(|l| token.is_match(l))
}

/// Whole-line comments blanked, line count kept: a commented-out `init(` or
/// setting does nothing. A trailing comment stays, as `https://` holds a `//`.
fn blank_comments(text: &str) -> String {
    let comment = |l: &str| ["//", "#", "/*", "*"].iter().any(|c| l.trim_start().starts_with(c));
    text.lines().map(|l| if comment(l) { "" } else { l }).collect::<Vec<_>>().join("\n")
}
