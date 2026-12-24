//! Whether a stylesheet a file brings in is one the tree holds: what the
//! others define is not known.
use std::collections::BTreeSet;

/// Packages that bring in a font and no token.
const FONTS: &[&str] = &["@fontsource/", "@fontsource-variable/"];

const KINDS: &[&str] = &["css", "scss", "sass", "less", "pcss", "styl"];

pub struct Sheets<'t> {
    /// Every sheet in the tree, by path without its kind or a partial's `_`.
    paths: BTreeSet<String>,
    names: BTreeSet<&'t str>,
    /// The names of the tree's own packages.
    packages: BTreeSet<String>,
}

/// Whether `rel` is written in CSS or a language that becomes it.
pub fn is_sheet(rel: &str) -> bool {
    rel.rsplit_once('.').is_some_and(|(_, kind)| KINDS.contains(&kind.to_ascii_lowercase().as_str()))
}

/// The last part of a path, without its kind or a partial's `_`.
fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let name = if is_sheet(name) { name.rsplit_once('.').map_or(name, |(n, _)| n) } else { name };
    name.strip_prefix('_').unwrap_or(name)
}

fn plain(path: &str) -> String {
    path.rsplit_once('/').map_or_else(|| stem(path).to_owned(), |(dir, _)| format!("{dir}/{}", stem(path)))
}

impl<'t> Sheets<'t> {
    pub fn new(tree: &'t [String], packages: BTreeSet<String>) -> Sheets<'t> {
        let sheets = || tree.iter().filter(|rel| is_sheet(rel));
        Sheets { paths: sheets().map(|s| plain(s)).collect(), names: sheets().map(|s| stem(s)).collect(), packages }
    }

    /// Whether the tree holds what `import` names. A path is looked for by
    /// its last part alone, since what folder it is served or aliased from is
    /// a build's to say; a bare name is a package's unless a path ends in it.
    pub fn hold(&self, import: &str) -> bool {
        if import.starts_with("sass:") || FONTS.iter().any(|f| import.starts_with(f)) {
            return true;
        }
        if import.contains("//") {
            // A font service's address names no sheet; a package's copy on a host does.
            return !import.split(['?', '#']).next().is_some_and(is_sheet);
        }
        let path = import.trim_start_matches('~');
        let placed = path.starts_with(['.', '/', '#', '$', '{']) || import.starts_with("~/") || path.starts_with("@/");
        if placed || import.contains(['{', '$']) {
            return self.names.contains(stem(path));
        }
        let mut parts = path.splitn(3, '/');
        let first = parts.next().unwrap_or_default();
        let package = match parts.next() {
            Some(second) if first.starts_with('@') => format!("{first}/{second}"),
            _ => first.to_owned(),
        };
        let path = plain(path);
        let ends = format!("/{path}");
        self.packages.contains(&package) || self.paths.contains(&path) || self.paths.iter().any(|p| p.ends_with(&ends))
    }
}
