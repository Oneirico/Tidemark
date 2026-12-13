//! A project's `pyproject.toml`, read for its source roots (ADR-0006 §2.2):
//! the directories an absolute import resolves against. The project's own
//! directory is one; a `src/` layout names another, in whichever of the
//! build backends' keys it uses. Read line by line: only these keys matter.
use crate::lang::modules::{dirname, join};
use crate::lang::mounts::{Manifest, Mount};

pub(in crate::lang) static MANIFEST: Manifest = Manifest { file: "pyproject.toml", read, bare, aliases: None };

/// `pkg.mod` is `pkg/mod`; a relative import is not bare.
fn bare(target: &str) -> Option<String> {
    (!target.starts_with('.') && !target.is_empty()).then(|| target.replace('.', "/"))
}

fn read(path: &str, text: &str) -> Vec<Mount> {
    let dir = dirname(path);
    let mut roots = vec![dir.to_owned()];
    roots.extend(declared(text).iter().map(|r| join(dir, r)));
    roots.sort();
    roots.dedup();
    roots.iter().map(|r| Mount::root(r)).collect()
}

/// The roots the file names, relative to it:
/// - setuptools: `where = ["src"]` under `[tool.setuptools.packages.find]`,
///   and `package-dir = {"" = "src"}`;
/// - Poetry: `from = "src"` in `packages`;
/// - Hatch: `packages = ["src/pkg"]`, whose folder is the root.
fn declared(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut table = "";
    for line in text.lines().map(|l| l.split(" #").next().unwrap_or(l).trim()) {
        if line.starts_with('[') && !line.starts_with("[\"") {
            table = line.trim_matches(['[', ']']).trim();
            continue;
        }
        let (key, value) = line.split_once('=').map_or(("", line), |(k, v)| (k.trim(), v.trim()));
        match (table, key) {
            ("tool.setuptools.packages.find", "where") => out.extend(quoted(value)),
            ("tool.setuptools", "package-dir") => out.extend(empty_key(value)),
            ("tool.hatch.build.targets.wheel", "packages") => {
                out.extend(quoted(value).iter().map(|p| dirname(p).to_owned()));
            }
            _ => {}
        }
        if table.starts_with("tool.poetry") {
            out.extend(poetry_from(line));
        }
    }
    out.retain(|r| !r.is_empty() && r != "." && !r.starts_with('/') && !r.split('/').any(|p| p == ".."));
    out
}

/// `{"" = "src"}`: the folder of the root package.
fn empty_key(value: &str) -> Option<String> {
    let inner = value.trim_matches(['{', '}']);
    inner.split(',').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k.trim() == "\"\"" || k.trim() == "''").then(|| quoted(v).into_iter().next()).flatten()
    })
}

/// `{ include = "pkg", from = "src" }`, wherever a line holds one.
fn poetry_from(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("from") {
        let after = rest.get(at + 4..).unwrap_or_default().trim_start();
        if let Some(value) = after.strip_prefix('=') {
            out.extend(quoted(value).into_iter().next());
        }
        rest = rest.get(at + 4..).unwrap_or_default();
    }
    out
}

/// The strings between quotes in `text`, in order.
fn quoted(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(['"', '\'']) {
        let quote = rest.get(start..=start).unwrap_or("\"");
        let after = rest.get(start + 1..).unwrap_or_default();
        let Some(end) = after.find(quote) else { break };
        out.push(after.get(..end).unwrap_or_default().to_owned());
        rest = after.get(end + 1..).unwrap_or_default();
    }
    out
}
