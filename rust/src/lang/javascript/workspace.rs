//! A workspace package's `package.json`, read for where its name's imports
//! land (ADR-0006 §2.2): `exports` first, else `main`, `module` and `types`.
use serde_json::Value;

use crate::lang::modules::{dirname, join};
use crate::lang::mounts::{Manifest, Mount};

pub(in crate::lang) static MANIFEST: Manifest =
    Manifest { file: "package.json", read, bare, aliases: Some(&super::tsconfig::ALIASES) };

/// A bare specifier is matched as written; a relative one is not bare.
fn bare(target: &str) -> Option<String> {
    let relative = target.starts_with("./") || target.starts_with("../") || target.starts_with('/');
    (!relative && !target.is_empty()).then(|| target.to_owned())
}

/// Folders a build writes to: a path under one names the build of a source
/// the tree may hold under `src/`.
const BUILT: &[&str] = &["dist/", "build/", "out/"];

fn read(path: &str, text: &str) -> Vec<Mount> {
    let Ok(Value::Object(manifest)) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let Some(name) = manifest.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()) else {
        return Vec::new();
    };
    let dir = dirname(path);
    let map = match manifest.get("exports") {
        Some(exports) => exported(exports),
        None => {
            let fields = ["main", "module", "types", "typings"];
            let mut entry: Vec<String> =
                fields.iter().filter_map(|f| manifest.get(*f).and_then(Value::as_str)).map(str::to_owned).collect();
            entry.extend(["./index".to_owned(), "./src/index".to_owned()]);
            vec![(".".to_owned(), entry), ("./*".to_owned(), vec!["./*".to_owned(), "./src/*".to_owned()])]
        }
    };
    let map = map.into_iter().map(|(sub, paths)| (sub, in_tree(dir, &paths))).collect();
    vec![Mount { name: name.to_owned(), map }]
}

/// `exports` as subpath → paths: a string or a list is `.`'s; an object
/// whose keys start with `.` maps subpaths; any other object is `.`'s
/// conditions.
fn exported(exports: &Value) -> Vec<(String, Vec<String>)> {
    match exports {
        Value::Object(o) if o.keys().any(|k| k.starts_with('.')) => {
            o.iter().filter(|(k, _)| k.starts_with('.')).map(|(k, v)| (k.clone(), leaves(v))).collect()
        }
        other => vec![(".".to_owned(), leaves(other))],
    }
}

/// Every path a target names, through conditions and fallback lists. A
/// `null` target hides the subpath: it has none.
fn leaves(target: &Value) -> Vec<String> {
    match target {
        Value::String(s) => vec![s.clone()],
        Value::Array(items) => items.iter().flat_map(leaves).collect(),
        Value::Object(conditions) => conditions.values().flat_map(leaves).collect(),
        _ => Vec::new(),
    }
}

/// Each path joined to the package's folder, a declaration file as its
/// module, and a built one followed by its source under `src/`.
fn in_tree(dir: &str, paths: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in paths {
        let p = [".d.ts", ".d.mts", ".d.cts"].iter().find_map(|s| p.strip_suffix(s)).unwrap_or(p);
        let rel = p.strip_prefix("./").unwrap_or(p);
        let source = BUILT.iter().find_map(|b| rel.strip_prefix(b)).map(|rest| join(dir, &format!("src/{rest}")));
        for path in std::iter::once(join(dir, rel)).chain(source) {
            if !out.contains(&path) {
                out.push(path);
            }
        }
    }
    out
}
