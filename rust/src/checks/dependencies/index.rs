//! What the repository declares, manifest by manifest, for `dependencies`:
//! read once per run with the shared readers (`checks::manifests`), and
//! what makes a bare name the repository's own rather than a package's.
use std::collections::BTreeSet;

use serde_json::Value;

use crate::checks::context::Ctx;
use crate::checks::manifests::{self, Declared, requirement};
use crate::lang::modules::{dirname, join};
use crate::lang::pack_of;
use crate::lang::packages::Registry;

pub(super) struct Manifest {
    pub rel: String,
    /// The directory whose files it governs: where it is, or above a
    /// `requirements/` folder.
    dir: String,
    registry: Registry,
    /// Everything it names, normalised (see `normal`).
    declared: BTreeSet<String>,
    /// Its direct dependencies as written, for `new-dependency`.
    pub deps: Vec<String>,
}

#[derive(Default)]
pub(super) struct Index {
    pub manifests: Vec<Manifest>,
    /// The repository's own packages, workspace members included, normalised.
    own: BTreeSet<(Registry, String)>,
    /// Files' and folders' names, for a language whose bare import may name one.
    local: BTreeSet<(Registry, String)>,
    /// What a config maps (`compilerOptions.paths`): a target starting with
    /// one is an alias. A prefix ending in `/` matches what follows it.
    aliases: Vec<String>,
    /// What sits under a `baseUrl`: a bare name among these is a path.
    rooted: BTreeSet<String>,
}

type Reader = fn(&str) -> (Declared, Vec<String>);

/// Each kind of manifest: its registry, where it may be, and how it is read
/// (what it declares, and the further names it may mean, read generously).
const KINDS: &[(Registry, &[&str], Reader)] = &[
    (Registry::Npm, &["package.json", "**/package.json"], |t| (manifests::package_json(t), Vec::new())),
    (Registry::Cargo, &["Cargo.toml", "**/Cargo.toml"], |t| (manifests::cargo(t), Vec::new())),
    (Registry::Python, &["pyproject.toml", "**/pyproject.toml"], |t| {
        (manifests::pyproject(t), manifests::pyproject_generous(t))
    }),
    (Registry::Python, &["requirements*.txt", "**/requirements*.txt", "**/requirements/*.txt"], |t| {
        (Declared { own: Vec::new(), deps: manifests::requirements(t) }, Vec::new())
    }),
    // Code, not a list: read only generously, for what it may declare
    // (`extras_require`), never for `new-dependency`.
    (Registry::Python, &["setup.py", "**/setup.py"], |t| (Declared::default(), manifests::pyproject_generous(t))),
    (Registry::Julia, &["Project.toml", "**/Project.toml", "JuliaProject.toml", "**/JuliaProject.toml"], |t| {
        (manifests::julia_project(t), Vec::new())
    }),
];

const TSCONFIG: &[&str] = &["tsconfig*.json", "**/tsconfig*.json", "jsconfig.json", "**/jsconfig.json"];

/// A name as its registry compares names: PyPI's folding, Cargo's `-` for `_`.
pub(super) fn normal(registry: Registry, name: &str) -> String {
    match registry {
        Registry::Python => requirement(name).unwrap_or_else(|| name.to_owned()),
        Registry::Cargo => name.replace('_', "-"),
        Registry::Npm | Registry::Julia => name.to_owned(),
    }
}

impl Index {
    pub fn read(ctx: &Ctx) -> Index {
        let mut index = Index::default();
        for (registry, places, read) in KINDS {
            let globs: Vec<String> = places.iter().map(|g| (*g).to_owned()).collect();
            for (rel, text) in ctx.read_tree(&globs) {
                let (declared, generous) = read(&text);
                let norm = |n: &String| normal(*registry, n);
                index.own.extend(declared.own.iter().map(|n| (*registry, norm(n))));
                let all: BTreeSet<String> =
                    declared.own.iter().chain(&declared.deps).map(norm).chain(generous).collect();
                let mut dir = dirname(&rel);
                if dir == "requirements" || dir.ends_with("/requirements") {
                    dir = dirname(dir);
                }
                let (dir, registry, deps) = (dir.to_owned(), *registry, declared.deps);
                index.manifests.push(Manifest { rel, dir, registry, declared: all, deps });
            }
        }
        for rel in ctx.tree {
            index.local_names(rel);
        }
        let configs: Vec<String> = TSCONFIG.iter().map(|g| (*g).to_owned()).collect();
        for (rel, text) in ctx.read_tree(&configs) {
            index.aliases(ctx, &rel, &text);
        }
        index
    }

    fn local_names(&mut self, rel: &str) {
        let Some(packages) = pack_of(rel).and_then(|p| p.caps.modules?.packages).filter(|p| p.local_names) else {
            return;
        };
        let mut parts: Vec<&str> = rel.split('/').collect();
        if let Some(file) = parts.pop() {
            parts.push(file.split('.').next().unwrap_or(file));
        }
        self.local.extend(parts.into_iter().map(|p| (packages.registry, p.to_owned())));
    }

    fn aliases(&mut self, ctx: &Ctx, rel: &str, text: &str) {
        let Some(options) = jsonc(text).and_then(|v| v.get("compilerOptions").cloned()) else { return };
        if let Some(Value::Object(paths)) = options.get("paths") {
            self.aliases.extend(paths.keys().map(|k| k.trim_end_matches('*').to_owned()).filter(|k| !k.is_empty()));
        }
        let Some(base) = options.get("baseUrl").and_then(Value::as_str) else { return };
        let root = join(dirname(rel), base);
        let prefix = if root == "." { String::new() } else { format!("{root}/") };
        for rest in ctx.tree.iter().filter_map(|p| p.strip_prefix(prefix.as_str())) {
            let first = rest.split('/').next().unwrap_or_default();
            self.rooted.insert(first.split('.').next().unwrap_or(first).to_owned());
        }
    }

    /// The manifests of `registry` that govern `file`, nearest first.
    pub fn governing(&self, registry: Registry, file: &str) -> Vec<&Manifest> {
        let mut out: Vec<&Manifest> = self
            .manifests
            .iter()
            .filter(|m| m.registry == registry && (m.dir.is_empty() || file.starts_with(&format!("{}/", m.dir))))
            .collect();
        out.sort_by_key(|m| std::cmp::Reverse(m.dir.len()));
        out
    }

    /// Whether any of `names` is declared by one of `manifests`, or is the
    /// repository's own package.
    pub fn declares(&self, registry: Registry, manifests: &[&Manifest], names: &[String]) -> bool {
        names.iter().any(|name| match name.strip_suffix("-*") {
            Some(family) => {
                let prefix = format!("{}-", normal(registry, family));
                let starts = |d: &String| d.starts_with(&prefix);
                manifests.iter().any(|m| m.declared.range(prefix.clone()..).next().is_some_and(starts))
            }
            None => {
                let n = normal(registry, name);
                self.own.contains(&(registry, n.clone())) || manifests.iter().any(|m| m.declared.contains(&n))
            }
        })
    }

    /// Whether `head` names a file or folder of the repository's code.
    pub fn is_local(&self, registry: Registry, head: &str) -> bool {
        self.local.contains(&(registry, head.to_owned()))
    }

    /// Whether `target` is a path a config maps, not a package.
    pub fn is_alias(&self, target: &str) -> bool {
        let head = target.split('/').next().unwrap_or(target);
        self.rooted.contains(head)
            || self.aliases.iter().any(|a| {
                let bare = a.trim_end_matches('/');
                target == bare || target.starts_with(&format!("{bare}/"))
            })
    }
}

/// A `tsconfig.json`, which may hold comments and trailing commas.
fn jsonc(text: &str) -> Option<Value> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|n| *n != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                while let Some(n) = chars.next() {
                    if n == '*' && chars.next_if_eq(&'/').is_some() {
                        break;
                    }
                }
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    serde_json::from_str(&out).ok().or_else(|| serde_json::from_str(&without_trailing_commas(&out)).ok())
}

/// `[1, 2,]` as `[1, 2]`: a comma before a closing bracket, outside strings.
fn without_trailing_commas(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    for c in text.chars() {
        if in_string {
            in_string = escaped || c != '"';
            escaped = !escaped && c == '\\';
        } else if c == '"' {
            in_string = true;
        } else if matches!(c, '}' | ']') {
            let kept = out.trim_end().len();
            if out.trim_end().ends_with(',') {
                out.truncate(kept.saturating_sub(1));
            }
        }
        out.push(c);
    }
    out
}
