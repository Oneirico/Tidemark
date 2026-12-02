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
    /// `.gitmodules`' paths and the folders the walk skipped: what is under
    /// one is there, but this run did not list it.
    unlisted: Vec<String>,
    npm: BTreeSet<String>,
    cargo: BTreeSet<String>,
    python: BTreeSet<String>,
    keys: Vec<Value>,
    /// What each runner can run; None when the repository has no file for
    /// it, or one too dynamic to read: then nothing it is told to run fails.
    targets: Option<BTreeSet<String>>,
    recipes: Option<BTreeSet<String>>,
    binaries: Option<BTreeSet<String>>,
}

const MAKEFILES: [&str; 3] = ["Makefile", "GNUmakefile", "*.mk"];
const JUSTFILES: [&str; 3] = ["justfile", "Justfile", ".justfile"];

fn globs(list: &[&str]) -> Vec<String> {
    list.iter().map(|g| (*g).to_owned()).collect()
}

impl Known {
    pub fn read(ctx: &Ctx, key_files: &[String]) -> Known {
        let mut known = Known { unlisted: ctx.skipped.to_vec(), ..Known::default() };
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
            known.unlisted.extend(paths.map(|p| p.trim_end_matches('/').to_owned()));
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
        known.targets = names(ctx.read_tree(&globs(&MAKEFILES)), make_targets);
        known.recipes = names(ctx.read_tree(&globs(&JUSTFILES)), just_recipes);
        let crates = ctx.read_tree(&globs(&CARGO));
        known.binaries = (!crates.is_empty()).then(|| {
            let mut bins: BTreeSet<String> = crates.iter().flat_map(|(_, text)| cargo_binaries(text)).collect();
            let in_bin = |rel: &String| {
                let (_, after) = rel.split_once("src/bin/")?;
                let name = after.strip_suffix("/main.rs").or_else(|| after.strip_suffix(".rs"))?;
                (!name.contains('/')).then(|| name.to_owned())
            };
            bins.extend(ctx.tree.iter().filter_map(in_bin));
            bins
        });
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

    pub fn has_target(&self, name: &str) -> bool {
        self.targets.as_ref().is_none_or(|t| t.contains(name))
    }

    pub fn has_recipe(&self, name: &str) -> bool {
        self.recipes.as_ref().is_none_or(|r| r.contains(name))
    }

    pub fn has_binary(&self, name: &str) -> bool {
        self.binaries.as_ref().is_none_or(|b| b.contains(name))
    }

    /// Whether `path` is in a submodule or a folder the walk skipped: there,
    /// but not listed, so not judged.
    pub fn unlisted(&self, path: &str) -> bool {
        self.unlisted.iter().any(|m| path == m || path.strip_prefix(m.as_str()).is_some_and(|r| r.starts_with('/')))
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

/// Every name the files define, or None when there are none or one of them
/// is too dynamic to read.
fn names(files: Vec<(String, String)>, read: fn(&str) -> Option<Vec<String>>) -> Option<BTreeSet<String>> {
    if files.is_empty() {
        return None;
    }
    let mut out = BTreeSet::new();
    for (_, text) in files {
        out.extend(read(&text)?);
    }
    Some(out)
}

/// A Makefile's targets: `a b: deps` at the start of a line, and `.PHONY`'s
/// names. A target computed from a variable (`$(BINS):`) cannot be read.
fn make_targets(text: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with(['\t', ' ', '#'])) {
        let Some((head, tail)) = line.split_once(':') else { continue };
        if tail.starts_with('=') || head.contains('=') || head.trim_start().starts_with("export") {
            continue;
        }
        if head.contains('$') {
            return None;
        }
        let phony = head.trim().starts_with('.');
        let words = if phony { tail.split_whitespace() } else { head.split_whitespace() };
        out.extend(words.filter(|w| !w.contains('%')).map(str::to_owned));
    }
    Some(out)
}

/// A justfile's recipes, `name args: deps` at the start of a line, and aliases.
/// An `import` brings recipes from a file not read here.
fn just_recipes(text: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with(['\t', ' ', '#', '['])) {
        let line = line.trim_start_matches('@');
        if line.starts_with("import") || line.starts_with("mod ") {
            return None;
        }
        if let Some(alias) = line.strip_prefix("alias ") {
            out.extend(alias.split(":=").next().map(|a| a.trim().to_owned()));
            continue;
        }
        let Some((head, tail)) = line.split_once(':') else { continue };
        if tail.starts_with('=') || head.starts_with("set ") || head.starts_with("export ") {
            continue;
        }
        out.extend(head.split_whitespace().next().map(str::to_owned));
    }
    Some(out)
}

/// A crate's binaries: its package's name (`src/main.rs`) and each `[[bin]]`'s.
fn cargo_binaries(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut table = String::new();
    for line in text.lines().map(|l| l.split('#').next().unwrap_or(l).trim()) {
        if line.starts_with('[') {
            table = line.trim_matches(['[', ']']).trim().to_owned();
        } else if let Some(value) = binary_name(line, &table) {
            out.extend(quoted(value).into_iter().next());
        }
    }
    out
}

/// The value of a `name =` line in `[package]` or `[[bin]]`.
fn binary_name<'a>(line: &'a str, table: &str) -> Option<&'a str> {
    let (key, value) = line.split_once('=')?;
    (key.trim() == "name" && matches!(table, "package" | "bin")).then_some(value)
}
