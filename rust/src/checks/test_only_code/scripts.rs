//! The files a `package.json` script runs by path (#121): `"migrate": "node
//! src/migrate.ts"` wires `src/migrate.ts` in as surely as an import would.
use std::collections::HashSet;

use serde_json::Value;

use crate::checks::context::Ctx;
use crate::lang::modules::{dirname, join};

const MANIFESTS: [&str; 2] = ["package.json", "**/package.json"];

/// Every path a script names, joined to its manifest's directory: with its
/// extension as written, and without, for a runner that drops it.
pub(super) fn run_by_scripts(ctx: &Ctx) -> HashSet<String> {
    let globs: Vec<String> = MANIFESTS.iter().map(|g| (*g).to_owned()).collect();
    let mut out = HashSet::new();
    for (rel, text) in ctx.read_others(&globs) {
        let Ok(Value::Object(json)) = serde_json::from_str::<Value>(&text) else { continue };
        let Some(Value::Object(scripts)) = json.get("scripts") else { continue };
        let dir = dirname(&rel);
        for command in scripts.values().filter_map(Value::as_str) {
            out.extend(paths_in(command).map(|p| join(dir, p)));
        }
    }
    out
}

/// The words of a command that name a file: `node --import tsx src/m.ts`
/// names `src/m.ts`; `--out=dist/x.js` names `dist/x.js`.
fn paths_in(command: &str) -> impl Iterator<Item = &str> {
    command
        .split(|c: char| c.is_whitespace() || matches!(c, '=' | ';' | '&' | '|'))
        .map(|w| w.trim_matches(['"', '\'']))
        .filter(|w| !w.starts_with('-') && (w.contains('/') || w.contains('.')))
}
