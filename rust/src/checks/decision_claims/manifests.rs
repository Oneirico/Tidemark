//! What the repository has, for a claim to be matched against: every path
//! in the tree, the packages and scripts its manifests declare, and the keys
//! of the config files the check is told about. Read leniently: a manifest
//! that cannot be read declares nothing, and a name read too generously only
//! lets a claim pass, never fails one.
use std::collections::BTreeSet;

use serde_json::Value;

use super::claims::Registry;
use crate::checks::context::Ctx;

/// The manifests, by the name each ecosystem gives them, at any depth.
const PACKAGE_JSON: [&str; 2] = ["package.json", "**/package.json"];
const CARGO: [&str; 2] = ["Cargo.toml", "**/Cargo.toml"];
const PYPROJECT: [&str; 2] = ["pyproject.toml", "**/pyproject.toml"];
const REQUIREMENTS: [&str; 3] = ["requirements*.txt", "**/requirements*.txt", "**/requirements/*.txt"];

#[derive(Default)]
pub struct Known {
    /// Every file and directory in the tree, by its whole path.
    pub paths: BTreeSet<String>,
    /// Every run of whole segments of those: `src/a.rs` is in `rust/src/a.rs`.
    pub tails: BTreeSet<String>,
    pub scripts: BTreeSet<String>,
    /// `.gitmodules`' paths: what is under one is another repository's tree.
    submodules: Vec<String>,
    npm: BTreeSet<String>,
    cargo: BTreeSet<String>,
    python: BTreeSet<String>,
    keys: Vec<Value>,
}

fn globs(list: &[&str]) -> Vec<String> {
    list.iter().map(|g| (*g).to_owned()).collect()
}

impl Known {
    pub fn read(ctx: &Ctx, key_files: &[String]) -> Known {
        let mut known = Known::default();
        for rel in ctx.tree {
            let parts: Vec<&str> = rel.split('/').collect();
            for end in 1..=parts.len() {
                known.paths.insert(parts.get(..end).unwrap_or_default().join("/"));
                for start in 0..end {
                    known.tails.insert(parts.get(start..end).unwrap_or_default().join("/"));
                }
            }
        }
        for (_, text) in ctx.read_tree(&globs(&[".gitmodules"])) {
            let paths =
                text.lines().filter_map(|l| l.trim().strip_prefix("path")?.trim().strip_prefix('=').map(str::trim));
            known.submodules.extend(paths.map(|p| p.trim_end_matches('/').to_owned()));
        }
        for (_, text) in ctx.read_tree(&globs(&PACKAGE_JSON)) {
            known.package_json(&text);
        }
        for (_, text) in ctx.read_tree(&globs(&CARGO)) {
            cargo(&text, &mut known.cargo);
        }
        for (_, text) in ctx.read_tree(&globs(&PYPROJECT)) {
            pyproject(&text, &mut known.python);
        }
        for (_, text) in ctx.read_tree(&globs(&REQUIREMENTS)) {
            let names = text.lines().map(str::trim).filter(|l| !l.starts_with(['#', '-']));
            known.python.extend(names.filter_map(requirement));
        }
        if !key_files.is_empty() {
            let parsed = ctx.read_tree(key_files).into_iter();
            known.keys = parsed.filter_map(|(_, text)| serde_json::from_str(&text).ok()).collect();
        }
        known
    }

    fn package_json(&mut self, text: &str) {
        let Ok(Value::Object(json)) = serde_json::from_str::<Value>(text) else { return };
        if let Some(name) = json.get("name").and_then(Value::as_str) {
            self.npm.insert(name.to_owned());
        }
        for field in ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"] {
            if let Some(Value::Object(deps)) = json.get(field) {
                self.npm.extend(deps.keys().cloned());
            }
        }
        if let Some(Value::Object(scripts)) = json.get("scripts") {
            self.scripts.extend(scripts.keys().cloned());
        }
    }

    pub fn in_submodule(&self, path: &str) -> bool {
        self.submodules.iter().any(|m| path == m || path.strip_prefix(m.as_str()).is_some_and(|r| r.starts_with('/')))
    }

    pub fn has_package(&self, registry: Registry, name: &str) -> bool {
        match registry {
            Registry::Npm => self.npm.contains(name),
            Registry::Cargo => self.cargo.contains(&name.replace('_', "-")),
            Registry::Python => requirement(name).is_some_and(|n| self.python.contains(&n)),
        }
    }

    /// Whether `key`'s first segment is a top-level key of a config file: only
    /// then is a dotted name a claim about that file, not a method or a field.
    pub fn names_a_key(&self, key: &str) -> bool {
        let first = key.split('.').next().unwrap_or(key);
        self.keys.iter().any(|v| v.as_object().is_some_and(|m| m.contains_key(first)))
    }

    pub fn has_key(&self, key: &str) -> bool {
        let path: Vec<&str> = key.split('.').collect();
        self.keys.iter().any(|v| under(v, &path))
    }
}

/// An array's elements are looked into whole: `rules.match` holds when one rule has `match`.
fn under(value: &Value, path: &[&str]) -> bool {
    let Some((head, rest)) = path.split_first() else { return true };
    match value {
        Value::Object(map) => map.get(*head).is_some_and(|child| under(child, rest)),
        Value::Array(items) => items.iter().any(|item| under(item, path)),
        _ => false,
    }
}

/// The dependency tables' keys (`[dependencies]`, `[dev-dependencies]`,
/// `[target.'cfg(x)'.dependencies]`, `[workspace.dependencies]`, a
/// `[dependencies.name]` table), what a `package = "…"` renames, and the
/// package's own name. Line by line, not TOML: enough for names.
fn cargo(text: &str, out: &mut BTreeSet<String>) {
    let mut table = String::new();
    for line in text.lines().map(|l| l.split('#').next().unwrap_or(l).trim()) {
        if line.starts_with('[') {
            table = line.trim_matches(['[', ']']).trim().to_owned();
            if let Some((_, name)) = table.rsplit_once('.').filter(|(head, _)| head.ends_with("dependencies")) {
                out.insert(name.trim_matches(['"', '\'']).replace('_', "-"));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim().trim_matches('"');
        if table.ends_with("dependencies") {
            out.insert(key.split('.').next().unwrap_or(key).replace('_', "-"));
            if let Some((_, renamed)) = value.split_once("package") {
                out.extend(quoted(renamed).first().map(|n| n.replace('_', "-")));
            }
        } else if (table == "package" && key == "name") || key == "package" {
            out.extend(quoted(value).first().map(|n| n.replace('_', "-")));
        }
    }
}

/// Every requirement a quoted string names, wherever it stands, and the keys
/// of Poetry's dependency tables: generous, so a package is never missed.
fn pyproject(text: &str, out: &mut BTreeSet<String>) {
    let mut table = String::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && !line.starts_with("[\"") {
            table = line.trim_matches(['[', ']']).trim().to_owned();
            continue;
        }
        if table.ends_with("dependencies")
            && let Some((key, _)) = line.split_once('=')
        {
            out.extend(requirement(key.trim().trim_matches('"')));
        }
        out.extend(quoted(line).iter().filter_map(|q| requirement(q)));
    }
}

/// The strings between quotes on a line.
fn quoted(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find(['"', '\'']) {
        let quote = rest.get(start..=start).unwrap_or("\"");
        let after = rest.get(start + 1..).unwrap_or_default();
        let Some(end) = after.find(quote) else { break };
        out.push(after.get(..end).unwrap_or_default().to_owned());
        rest = after.get(end + 1..).unwrap_or_default();
    }
    out
}

/// A requirement's name, normalised as PyPI compares them (PEP 503):
/// `Foo_Bar[x]>=1` is `foo-bar`.
fn requirement(text: &str) -> Option<String> {
    let name: String = text.trim().chars().take_while(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
    if !name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if "-_.".contains(c) {
            if !out.ends_with('-') {
                out.push('-');
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}
