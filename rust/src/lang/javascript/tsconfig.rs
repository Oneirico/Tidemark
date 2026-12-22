//! TypeScript's `compilerOptions.paths` and `baseUrl`, read from the nearest
//! `tsconfig.json` or `jsconfig.json` through what it `extends` (#66; see
//! ../aliases.rs). `@/lib/money` is then a file of the tree, not a package.
use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::lang::jsonc::object;
use crate::lang::modules::{dirname, join};
use crate::lang::mounts::aliases::{Alias, Aliases, Governed, Pattern, Texts};

pub(in crate::lang) static ALIASES: Aliases =
    Aliases { named, governing: &["tsconfig.json", "jsconfig.json"], refers, read };

/// `tsconfig.json`, `tsconfig.base.json`, `jsconfig.app.json`: what a config
/// is called, or one it extends usually is. A base with another name is read
/// when a config names it.
fn named(name: &str) -> bool {
    (name.starts_with("tsconfig") || name.starts_with("jsconfig")) && name.ends_with(".json")
}

/// Configs extending configs: deeper than this is a loop.
const DEPTH: usize = 16;

fn refers(paths: &[String], texts: &Texts) -> Vec<String> {
    let packages = packages(texts);
    let mut out = Vec::new();
    for path in paths {
        let Some(config) = texts.get(path).and_then(|t| object(t)) else { continue };
        out.extend(extended(&config).iter().flat_map(|spec| located(spec, path, &packages)));
        out.extend(references(&config, path));
    }
    out
}

fn read(paths: &[&str], texts: &Texts) -> Governed {
    let mut reader = Reader { texts, packages: packages(texts), memo: HashMap::new() };
    paths.iter().map(|path| ((*path).to_owned(), reader.aliases(path))).collect()
}

/// The compiler options a config ends with, through what it extends.
#[derive(Clone, Default)]
struct Options {
    /// `baseUrl`, joined to the folder of the config that set it.
    base: Option<String>,
    paths: Option<Paths>,
    /// The config's own `references`: not inherited.
    references: Vec<String>,
}

/// `paths` as written, and the folder of the config that set it: what its
/// targets are relative to when there is no `baseUrl`.
#[derive(Clone)]
struct Paths {
    entries: Vec<(String, Vec<String>)>,
    origin: String,
}

struct Reader<'t> {
    texts: &'t Texts,
    /// Workspace package name → its folder: what a bare `extends` names.
    packages: Vec<(String, String)>,
    /// Each config read once; None while it is being read, so a loop ends.
    memo: HashMap<String, Option<Options>>,
}

impl Reader<'_> {
    /// What the config at `path` maps. A config that maps nothing and only
    /// refers to others (`"files": []` beside `references`, as a solution
    /// config is written) maps what they map, in order.
    fn aliases(&mut self, path: &str) -> Vec<Alias> {
        let Some(options) = self.options(path, 0) else { return Vec::new() };
        if options.base.is_some() || options.paths.is_some() {
            return vec![alias(&options)];
        }
        let mut out = Vec::new();
        for candidates in options.references.chunks(2) {
            let Some(referred) = candidates.iter().find(|c| self.texts.contains_key(c.as_str())) else { continue };
            match self.options(referred, 1) {
                Some(o) if o.base.is_some() || o.paths.is_some() => out.push(alias(&o)),
                _ => {}
            }
        }
        out
    }

    fn options(&mut self, path: &str, depth: usize) -> Option<Options> {
        if let Some(known) = self.memo.get(path) {
            return known.clone();
        }
        if depth > DEPTH {
            return None;
        }
        let config = object(self.texts.get(path)?)?;
        self.memo.insert(path.to_owned(), None);
        let mut out = Options::default();
        // Later bases override earlier ones, and the config overrides them all.
        for spec in extended(&config) {
            let found = located(&spec, path, &self.packages).into_iter().find(|c| self.texts.contains_key(c));
            let Some(base) = found.and_then(|c| self.options(&c, depth + 1)) else { continue };
            out.base = base.base.or(out.base);
            out.paths = base.paths.or(out.paths);
        }
        let dir = dirname(path);
        let compiler = config.get("compilerOptions").and_then(Value::as_object);
        if let Some(base) = compiler.and_then(|c| c.get("baseUrl")).and_then(Value::as_str) {
            out.base = Some(join(dir, base));
        }
        if let Some(Value::Object(paths)) = compiler.and_then(|c| c.get("paths")) {
            out.paths = Some(Paths { entries: patterns(paths), origin: dir.to_owned() });
        }
        out.references = references(&config, path);
        self.memo.insert(path.to_owned(), Some(out.clone()));
        Some(out)
    }
}

fn patterns(paths: &Map<String, Value>) -> Vec<(String, Vec<String>)> {
    let targets = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    };
    paths.iter().map(|(key, v)| (key.clone(), targets(v))).collect()
}

/// The options as patterns over repository paths. A target in
/// `node_modules` or above the root is outside the tree; a declaration file
/// is its module.
fn alias(options: &Options) -> Alias {
    let map = options.paths.as_ref().map_or_else(Vec::new, |Paths { entries, origin }| {
        let base = options.base.as_deref().unwrap_or(origin);
        let pattern = |(key, targets): &(String, Vec<String>)| {
            let mut out = Pattern { key: key.clone(), paths: Vec::new(), external: false };
            for target in targets {
                let target =
                    [".d.ts", ".d.mts", ".d.cts"].iter().find_map(|s| target.strip_suffix(s)).unwrap_or(target);
                let path = join(base, target);
                if path.starts_with("..") || path.split('/').any(|part| part == "node_modules") {
                    out.external = true;
                } else {
                    out.paths.push(path);
                }
            }
            out
        };
        entries.iter().map(pattern).collect()
    });
    Alias { map, base: options.base.clone() }
}

/// `extends` as written: one name, or (TypeScript 5) a list.
fn extended(config: &Map<String, Value>) -> Vec<String> {
    match config.get("extends") {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

/// The paths `spec`, extended from the config at `from`, may be, in order:
/// relative to it; or, for a package name, in the workspace package of that
/// name (`@acme/tsconfig/base` is its `base.json`, the bare name its
/// `tsconfig.json`). A package outside the tree is in `node_modules`, which
/// the map never reads.
fn located(spec: &str, from: &str, packages: &[(String, String)]) -> Vec<String> {
    let with_json = |p: String| if p.ends_with(".json") { vec![p] } else { vec![p.clone(), format!("{p}.json")] };
    if spec.starts_with("./") || spec.starts_with("../") {
        return with_json(join(dirname(from), spec));
    }
    if spec.starts_with('/') || spec.contains(':') {
        return Vec::new();
    }
    for (name, dir) in packages {
        if spec == name {
            return vec![join(dir, "tsconfig.json")];
        }
        if let Some(rest) = spec.strip_prefix(name.as_str()).and_then(|r| r.strip_prefix('/')) {
            return with_json(join(dir, rest));
        }
    }
    Vec::new()
}

/// `references[].path`, two candidates each: a config named directly, or a
/// folder's `tsconfig.json`.
fn references(config: &Map<String, Value>, from: &str) -> Vec<String> {
    let paths = config.get("references").and_then(Value::as_array).into_iter().flatten();
    let mut out = Vec::new();
    for path in paths.filter_map(|r| r.get("path")?.as_str()) {
        let joined = join(dirname(from), path);
        out.push(format!("{joined}/tsconfig.json"));
        out.push(joined);
    }
    out
}

/// Each workspace package's name and folder, from the `package.json` files read.
fn packages(texts: &Texts) -> Vec<(String, String)> {
    let manifests = texts.iter().filter(|(p, _)| p.rsplit('/').next() == Some("package.json"));
    let mut out: Vec<(String, String)> = manifests
        .filter_map(|(path, text)| {
            let name = object(text)?.get("name")?.as_str()?.to_owned();
            Some((name, dirname(path).to_owned()))
        })
        .collect();
    // Longest name first, then by name: a fixed order whatever the tree's.
    out.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    out
}

#[cfg(test)]
mod tests;
