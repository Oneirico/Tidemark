//! `doc-overlap`'s settings, read once into types for `validate` and `run`.
use serde_json::{Value, json};

use crate::checks::fields::{Object, Problems, list};

/// A generated copy: documents `copy` names are written from those `source`
/// names (or from source files it names), by `generator`.
#[derive(Clone, Debug, PartialEq)]
pub struct Mirror {
    pub source: String,
    pub copy: String,
    pub generator: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub ignore: Vec<String>,
    pub templates: Vec<String>,
    pub mirrors: Vec<Mirror>,
    pub roots: Vec<String>,
    pub min_words: usize,
    pub containment: f64,
    /// With git's ages: an orphan is reported only once untouched this long.
    pub orphan_days: Option<u64>,
}

/// Documents a reader opens first: what no link need point at. Names every
/// host or ecosystem gives the same meaning, not one repository's layout.
const ROOTS: &[&str] = &[
    "README.md",
    "AGENTS.md",
    "CLAUDE.md",
    "CHANGELOG.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "CODE_OF_CONDUCT.md",
    "LICENSE.md",
    "NOTICE.md",
    "NOTICES.md",
    ".github/**",
    // Claude Code loads its agents, commands and skills by path.
    ".claude/**",
];

const KNOWN: &[&str] = &["ignore", "templates", "mirrors", "roots", "minWords", "containment", "orphanDays"];

impl Settings {
    pub fn read(settings: &Object) -> Result<Settings, String> {
        let mut p = Problems::default();
        p.unknown(settings, KNOWN, "");
        let min_words = match settings.get("minWords") {
            None => 200,
            Some(v) => v.as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or_else(|| {
                p.add("minWords", "must be an integer of at least 0");
                0
            }),
        };
        let containment = match settings.get("containment") {
            None => 0.3,
            Some(v) => v.as_f64().filter(|c| *c > 0.0 && *c <= 1.0).unwrap_or_else(|| {
                p.add("containment", "must be a number above 0 and at most 1");
                1.0
            }),
        };
        let orphan_days = settings.get("orphanDays").map(|v| {
            v.as_u64().filter(|n| *n >= 1).unwrap_or_else(|| {
                p.add("orphanDays", "must be an integer of at least 1");
                1
            })
        });
        let out = Settings {
            ignore: p.strings(settings, "ignore", "").unwrap_or_default(),
            templates: p.strings(settings, "templates", "").unwrap_or_default(),
            mirrors: mirrors(settings, &mut p),
            roots: p.strings(settings, "roots", "").unwrap_or_else(|| ROOTS.iter().map(|r| (*r).to_owned()).collect()),
            min_words,
            containment,
            orphan_days,
        };
        p.into_result(out)
    }

    pub fn schema() -> Value {
        json!({
            "ignore": list("Markdown that is not compared, and has no orphans: archives, evidence, fixtures (default: none). Unlike `exclude`, which only drops findings, an ignored document is not read at all."),
            "templates": list("Documents others are written from: not compared, and their phrases are not counted in any other document (default: none)."),
            "mirrors": {
                "type": "array",
                "description": "Generated copies: a pair with one side in `source` and the other in `copy` is not reported. The list may only shrink: its length is a measure the baseline keeps.",
                "items": {
                    "type": "object",
                    "properties": {
                        "source": { "type": "string", "description": "Glob of what is copied (documents or source files)." },
                        "copy": { "type": "string", "description": "Glob of the documents written from it." },
                        "generator": { "type": "string", "description": "What writes the copies, for the reader." }
                    },
                    "required": ["source", "copy"],
                    "additionalProperties": false
                }
            },
            "roots": list("Documents a reader opens first, which need no inbound link (default: README.md, AGENTS.md, CLAUDE.md, CHANGELOG.md, CONTRIBUTING.md, SECURITY.md, CODE_OF_CONDUCT.md, LICENSE.md, NOTICE.md, NOTICES.md, .github/**, .claude/**). Specs and live changes declared in `documents` need none either."),
            "minWords": { "type": "integer", "minimum": 0, "description": "Words below which a document is too short to compare (default 200)." },
            "containment": { "type": "number", "exclusiveMinimum": 0, "maximum": 1, "description": "Share of the smaller document's 8-word phrases the other must hold to be reported (default 0.3)." },
            "orphanDays": { "type": "integer", "minimum": 1, "description": "Report an orphan only once no commit has touched it for this many days, judged from HEAD's commit time (default: none, every orphan; needs git)." }
        })
    }
}

fn mirrors(settings: &Object, p: &mut Problems) -> Vec<Mirror> {
    let Some(value) = settings.get("mirrors") else { return Vec::new() };
    let Some(entries) = value.as_array() else {
        p.add("mirrors", "must be an array");
        return Vec::new();
    };
    let mut out = Vec::new();
    for (n, entry) in entries.iter().enumerate() {
        let at = format!("mirrors[{n}]");
        let Some(object) = entry.as_object() else {
            p.add(&at, "must be an object");
            continue;
        };
        p.unknown(object, &["source", "copy", "generator"], &at);
        let mut side = |key: &str| {
            let s = p.string(object, key, &at);
            if !object.contains_key(key) {
                p.add(&format!("{at}.{key}"), "is required");
            }
            s.unwrap_or_default()
        };
        let (source, copy) = (side("source"), side("copy"));
        let generator = p.string(object, "generator", &at);
        out.push(Mirror { source, copy, generator });
    }
    out
}
