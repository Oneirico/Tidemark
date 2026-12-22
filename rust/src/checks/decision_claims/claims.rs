//! What a decision's prose names, read from its code spans and links: a path,
//! an npm script, a package, a config key. Only what the syntax says is a
//! name counts: a path has a `/`, a script is `npm run x`, a package is an
//! install command, a scoped `@scope/name` or a registry link. A bare word in
//! backticks could be anything, so it is never a claim.
use crate::lang::markdown::Block;

pub mod commands;
pub mod mermaid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Registry {
    Npm,
    Cargo,
    Python,
}

impl Registry {
    pub fn as_str(self) -> &'static str {
        match self {
            Registry::Npm => "npm",
            Registry::Cargo => "cargo",
            Registry::Python => "python",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// A code span's path, read from the root and from the record's folder:
    /// each reading, and where its first segment would be. A reading names a
    /// path only if that first segment is in the tree.
    Path {
        candidates: Vec<(String, String)>,
    },
    /// A link's target: relative to the record, as Markdown resolves it.
    Link {
        target: String,
    },
    Script,
    Package(Registry),
    Key,
    /// `make x`: a Makefile's target.
    Target,
    /// `just x`: a justfile's recipe.
    Recipe,
    /// `cargo run --bin x`: a crate's binary.
    Binary,
    /// `./x.sh`: a script run from here, named explicitly, so its first
    /// folder need not be in the tree for it to be a claim.
    Invoked {
        candidates: Vec<(String, String)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub what: What,
    /// As the record writes it (a path without `./`, a package without its
    /// version); a link's target as a path from the root.
    pub name: String,
    pub line: u32,
    /// Where in the block's text the claim is written: a rename's link follows it.
    pub at: usize,
}

/// Every claim of `block`, in a record in directory `dir` (`""` at the root).
pub fn of(block: &Block, dir: &str) -> Vec<Claim> {
    if commands::is_shell(block) {
        return commands::fenced(block, dir, command);
    }
    if mermaid::is_mermaid(block) {
        return mermaid::claims(block, dir);
    }
    let mut out = Vec::new();
    for code in &block.code {
        let at = block.text.find(code.text.as_str()).unwrap_or(0);
        out.extend(in_span(&code.text, dir).into_iter().map(|(what, name)| Claim { what, name, line: code.line, at }));
    }
    for link in &block.links {
        let at = block.text.find(&format!("]({}", link.target)).unwrap_or(0);
        if let Some((what, name)) = in_link(&link.target, dir) {
            out.push(Claim { what, name, line: link.line, at });
        }
    }
    out
}

fn in_span(text: &str, dir: &str) -> Vec<(What, String)> {
    if text.split_whitespace().nth(1).is_some() {
        // `npm install && npm run x` is two commands, as a shell reads it.
        let parts = text.split(['&', '|', ';']).map(str::split_whitespace);
        return parts.flat_map(|words| command(&words.collect::<Vec<_>>(), dir)).collect();
    }
    let text = text.trim();
    if let Some(name) = scoped(text) {
        return vec![(What::Package(Registry::Npm), name)];
    }
    if is_key(text) {
        return vec![(What::Key, text.to_owned())];
    }
    path(text, dir).map(|(candidates, name)| vec![(What::Path { candidates }, name)]).unwrap_or_default()
}

/// `a.b.c`: dotted identifiers, as a config key is written.
fn is_key(text: &str) -> bool {
    let ident = |s: &str| {
        s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || "_$-".contains(c))
    };
    text.contains('.') && text.split('.').all(ident)
}

/// `@scope/name`, maybe with `@version`: an npm package, whatever surrounds it.
fn scoped(text: &str) -> Option<String> {
    let rest = text.strip_prefix('@')?;
    let (scope, name) = rest.split_once('/')?;
    let name = name.split('@').next().unwrap_or(name);
    let part = |s: &str| {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._~".contains(c))
    };
    (part(scope) && part(name)).then(|| format!("@{scope}/{name}"))
}

/// Characters that make a span a pattern, a placeholder, a URL or code, not a path.
const NOT_A_PATH: &[char] =
    &['…', '*', '?', '[', ']', '{', '}', '<', '>', '$', '=', '(', ')', '`', '"', '\'', ',', '|', ';', '\\'];

/// A URL, an elided or absolute path, a flag, a scope, a pattern.
fn not_a_path(text: &str) -> bool {
    let url_or_elided = text.contains("://") || text.contains("...");
    url_or_elided || text.starts_with(['/', '~', '-', '@']) || text.contains(NOT_A_PATH)
}

/// A code span that is a path: it has a `/` between names. `src/a.rs:12` and
/// `./src/` name `src/a.rs` and `src`.
pub(super) fn path(text: &str, dir: &str) -> Option<(Vec<(String, String)>, String)> {
    if not_a_path(text) {
        return None;
    }
    let text = text.split('#').next().unwrap_or(text);
    let text = strip_position(text);
    let name = text.trim_start_matches("./").trim_end_matches('/');
    if !name.contains('/') || name.split('/').any(str::is_empty) {
        return None;
    }
    // `../../src/a.rs` is judged by where `../../src` is.
    let parts: Vec<&str> = name.split('/').collect();
    let head = parts.iter().position(|p| *p != "..").and_then(|i| parts.get(..=i)).map(|p| p.join("/"));
    let head = head.unwrap_or_else(|| name.to_owned());
    let reading = |base: &str| normal(name, base).zip(normal(&head, base));
    let candidates: Vec<(String, String)> = ["", dir].into_iter().filter_map(reading).collect();
    (!candidates.is_empty()).then(|| (candidates, name.to_owned()))
}

/// `a.rs:12`, `a.rs:12:4` and `a.rs:12-20` are `a.rs`.
fn strip_position(text: &str) -> &str {
    let Some((head, tail)) = text.split_once(':') else { return text };
    let position = !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit() || c == ':' || c == '-');
    if position { head } else { text }
}

/// `rel` under `dir`, with `.` and `..` resolved; None above the root.
pub fn normal(rel: &str, dir: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A link: a registry's page names a package; a relative target names a path.
fn in_link(target: &str, dir: &str) -> Option<(What, String)> {
    if let Some((registry, name)) = registry_page(target) {
        return Some((What::Package(registry), name));
    }
    if target.contains("://") || target.starts_with(['#', '<']) || target.contains(':') {
        return None;
    }
    let path = target.split(['#', '?']).next().unwrap_or(target).replace("%20", " ");
    let resolved = match path.strip_prefix('/') {
        Some(from_root) => normal(from_root, ""),
        None => normal(&path, dir),
    }?;
    Some((What::Link { target: resolved.clone() }, resolved))
}

/// The registries' own package pages.
const PAGES: [(&str, Registry); 3] = [
    ("npmjs.com/package/", Registry::Npm),
    ("crates.io/crates/", Registry::Cargo),
    ("pypi.org/project/", Registry::Python),
];

fn registry_page(target: &str) -> Option<(Registry, String)> {
    let (_, rest) = target.split_once("://")?;
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    PAGES.iter().find_map(|(page, registry)| {
        let tail = rest.strip_prefix(page)?;
        let mut parts = tail.split(['/', '?', '#']).filter(|p| !p.is_empty());
        let first = parts.next()?;
        let name = if first.starts_with('@') { format!("{first}/{}", parts.next()?) } else { first.to_owned() };
        Some((*registry, name))
    })
}

/// Package managers and how each names a script or installs a package.
const NODE: [&str; 4] = ["npm", "pnpm", "yarn", "bun"];
/// Flags whose value is the next word, not a package.
const VALUED: [&str; 18] = [
    "--features",
    "-F",
    "--rename",
    "--path",
    "--git",
    "--branch",
    "--tag",
    "--rev",
    "--registry",
    "-p",
    "--package",
    "--manifest-path",
    "--group",
    "-G",
    "--extra",
    "--optional",
    "-i",
    "--index-url",
];
/// Flags after which the words are not this repository's packages: a global
/// tool, a requirements file, a local path.
const ELSEWHERE: [&str; 6] = ["-g", "--global", "-r", "--requirement", "-e", "--editable"];

/// `npm run x`, `npm test`, `npm install a b`, `cargo add a`, `pip install a`;
/// and what the other runners name (`commands::runner`).
fn command(words: &[&str], dir: &str) -> Vec<(What, String)> {
    let words: Vec<&str> = words.iter().map(|w| w.trim_matches(['"', '\''])).collect();
    let (registry, rest) = match words.as_slice() {
        [tool, "run", script, ..] if NODE.contains(tool) => return vec![(What::Script, (*script).to_owned())],
        [tool, script @ ("test" | "start")] if NODE.contains(tool) => {
            return vec![(What::Script, (*script).to_owned())];
        }
        [tool, "install" | "i" | "add", rest @ ..] if NODE.contains(tool) => (Registry::Npm, rest),
        ["cargo", "add", rest @ ..] => (Registry::Cargo, rest),
        ["pip" | "pip3", "install", rest @ ..]
        | ["python" | "python3", "-m", "pip", "install", rest @ ..]
        | ["uv", "pip", "install", rest @ ..]
        | ["uv" | "poetry", "add", rest @ ..] => (Registry::Python, rest),
        _ => return commands::runner(&words, dir),
    };
    if rest.iter().any(|w| ELSEWHERE.contains(w)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut skip = false;
    for word in rest {
        if std::mem::take(&mut skip) || word.starts_with('-') {
            skip = VALUED.contains(word);
            continue;
        }
        if let Some(name) = package_name(registry, word) {
            out.push((What::Package(registry), name));
        }
    }
    out
}

/// The name in `left-pad@1.3`, `serde@1`, `requests[socks]>=2`; None for a
/// path, a URL or a tarball.
fn package_name(registry: Registry, word: &str) -> Option<String> {
    if word.contains("://") || word.starts_with(['.', '/', '~']) {
        return None;
    }
    if registry == Registry::Npm && word.starts_with('@') {
        return scoped(word);
    }
    let name: String = word.chars().take_while(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
    let name = if registry == Registry::Npm { word.split('@').next().unwrap_or(&name).to_owned() } else { name };
    let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && !name.contains('/');
    valid.then_some(name)
}
