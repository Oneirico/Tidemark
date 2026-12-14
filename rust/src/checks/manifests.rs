//! What a manifest declares, by name: shared by the checks that compare the
//! repository's code or documents with its manifests (`decision-claims`,
//! `dependencies`). Line by line, not a full TOML or JSON reader beyond what
//! `serde_json` gives: enough for names, and lenient, so a manifest that
//! cannot be read declares nothing.
use serde_json::Value;

/// What one manifest names: the package it is, and what it depends on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    /// The package itself (`name`), and a library's own name (`[lib] name`).
    pub own: Vec<String>,
    /// Its direct dependencies, of every kind (dev, build, optional, peer).
    pub deps: Vec<String>,
}

/// `package.json`: its `name`, and the keys of its dependency fields.
pub fn package_json(text: &str) -> Declared {
    let mut out = Declared::default();
    let Ok(Value::Object(json)) = serde_json::from_str::<Value>(text) else { return out };
    out.own.extend(json.get("name").and_then(Value::as_str).map(str::to_owned));
    for field in ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"] {
        if let Some(Value::Object(deps)) = json.get(field) {
            out.deps.extend(deps.keys().cloned());
        }
    }
    out
}

/// `Cargo.toml`: the dependency tables' keys (`[dependencies]`,
/// `[dev-dependencies]`, `[target.'cfg(x)'.dependencies]`,
/// `[workspace.dependencies]`, a `[dependencies.name]` table) and what a
/// `package = "…"` renames, `-` for `_`; the package's and library's names.
pub fn cargo(text: &str) -> Declared {
    let mut out = Declared::default();
    let mut table = String::new();
    let dashed = |n: &str| n.replace('_', "-");
    for line in text.lines().map(|l| l.split('#').next().unwrap_or(l).trim()) {
        if line.starts_with('[') {
            table = line.trim_matches(['[', ']']).trim().to_owned();
            if let Some((_, name)) = table.rsplit_once('.').filter(|(head, _)| head.ends_with("dependencies")) {
                out.deps.push(dashed(name.trim_matches(['"', '\''])));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim().trim_matches('"');
        if table.ends_with("dependencies") {
            out.deps.push(dashed(key.split('.').next().unwrap_or(key)));
            if let Some((_, renamed)) = value.split_once("package") {
                out.deps.extend(quoted(renamed).first().map(|n| dashed(n)));
            }
        } else if (matches!(table.as_str(), "package" | "lib") && key == "name") || key == "package" {
            out.own.extend(quoted(value).first().map(|n| dashed(n)));
        }
    }
    out
}

/// Every requirement a quoted string in `pyproject.toml` (or `setup.py`)
/// names, wherever it stands, and the keys of Poetry's dependency tables: generous, so a
/// package is never missed, at the price of words that are no package.
pub fn pyproject_generous(text: &str) -> Vec<String> {
    let mut out = Vec::new();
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
    out
}

/// `pyproject.toml` read strictly: `[project]`'s `name` and `dependencies`,
/// `[project.optional-dependencies]`, `[dependency-groups]`, the build
/// system's `requires`, and Poetry's dependency tables but `python`.
pub fn pyproject(text: &str) -> Declared {
    let mut out = Declared::default();
    let mut table = String::new();
    let mut in_list = false;
    for line in text.lines().map(|l| l.split(" #").next().unwrap_or(l).trim()).filter(|l| !l.starts_with('#')) {
        if !in_list && line.starts_with('[') && !line.starts_with("[\"") {
            table = line.trim_matches(['[', ']']).trim().to_owned();
            continue;
        }
        let (key, value) = match line.split_once('=').filter(|_| !in_list) {
            Some((k, v)) => (k.trim().trim_matches('"'), v.trim()),
            None => ("", line),
        };
        if table == "project" && key == "name" {
            out.own.extend(quoted(value).first().and_then(|n| requirement(n)));
        }
        out.deps.extend(poetry_dependency(&table, key));
        let listed = in_list || lists_dependencies(&table, key);
        let (strings, closes) = outside_tables(value);
        if listed {
            out.deps.extend(quoted(&strings).iter().filter_map(|q| requirement(q)));
        }
        in_list = listed && (in_list || value.starts_with('[')) && !closes;
    }
    out
}

/// Whether `key` of `table` holds a list of requirements.
fn lists_dependencies(table: &str, key: &str) -> bool {
    let each_key = matches!(table, "project.optional-dependencies" | "dependency-groups") && !key.is_empty();
    each_key || matches!((table, key), ("project", "dependencies") | ("build-system", "requires"))
}

/// A key of a Poetry dependency table is a requirement; `python` is the interpreter.
fn poetry_dependency(table: &str, key: &str) -> Option<String> {
    let poetry = table.starts_with("tool.poetry") && table.ends_with("dependencies");
    (poetry && !key.is_empty() && key != "python").then(|| requirement(key)).flatten()
}

/// A line of a list without its inline tables (`{ include-group = "dev" }`
/// names a group, not a package), and whether a `]` outside quotes ends it.
fn outside_tables(value: &str) -> (String, bool) {
    let (mut out, mut quote, mut depth, mut closes) = (String::new(), None, 0usize, false);
    for c in value.chars() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '{') => depth = depth.saturating_add(1),
            (None, '}') => depth = depth.saturating_sub(1),
            (None, ']') if depth == 0 => closes = true,
            _ => {}
        }
        if depth == 0 && c != '}' {
            out.push(c);
        }
    }
    (out, closes)
}

/// A `requirements*.txt`: one requirement a line, comments and options left out.
pub fn requirements(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.starts_with(['#', '-'])).filter_map(requirement).collect()
}

/// Julia's `Project.toml`: its `name`, and the keys of `[deps]`,
/// `[weakdeps]` and `[extras]`.
pub fn julia_project(text: &str) -> Declared {
    let mut out = Declared::default();
    let mut table = String::new();
    for line in text.lines().map(|l| l.split('#').next().unwrap_or(l).trim()) {
        if line.starts_with('[') {
            table = line.trim_matches(['[', ']']).trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim().trim_matches('"');
        match table.as_str() {
            "" if key == "name" => out.own.extend(quoted(value).into_iter().next()),
            "deps" | "weakdeps" | "extras" => out.deps.push(key.to_owned()),
            _ => {}
        }
    }
    out
}

/// `go.mod`: its `module`, and each `require`d module that is not
/// `// indirect` (what the code imports, not what its imports pull in).
pub fn go_mod(text: &str) -> Declared {
    let mut out = Declared::default();
    let mut block = false;
    for line in text.lines().map(str::trim) {
        let (code, comment) = line.split_once("//").unwrap_or((line, ""));
        let mut words = code.split_whitespace();
        let first = words.next();
        let path = match (block, first) {
            (true, Some(")")) => {
                block = false;
                continue;
            }
            (false, Some("module")) => {
                out.own.extend(words.next().map(|m| m.trim_matches('"').to_owned()));
                continue;
            }
            (false, Some("require")) => match words.next() {
                Some("(") => {
                    block = true;
                    continue;
                }
                next => next,
            },
            (true, path) => path,
            _ => None,
        };
        if let Some(path) = path.filter(|_| comment.trim() != "indirect") {
            out.deps.push(path.trim_matches('"').to_owned());
        }
    }
    out
}

/// The strings between quotes on a line.
pub use crate::lang::text::quoted;

/// A requirement's name, normalised as PyPI compares them (PEP 503):
/// `Foo_Bar[x]>=1` is `foo-bar`.
pub fn requirement(text: &str) -> Option<String> {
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

#[cfg(test)]
mod tests;
