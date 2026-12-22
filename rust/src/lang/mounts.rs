//! Part of the `modules` capability (see modules.rs): where a bare import
//! lands in the repository, read from the manifests a language keeps
//! (ADR-0006 §2.2). A pack reads a manifest into mounts; matching a target
//! against a mount is the same for every language.

/// Where bare imports may land, read from one manifest or named by config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// The bare name it answers (`@scope/pkg`); "" for a source root, which
    /// answers every name.
    pub name: String,
    /// Subpath (`.`, `./sub`, `./*`) to the repository paths to try, in
    /// order. A `*` in the subpath is the rest of the target, and stands for
    /// it in each path.
    pub map: Vec<(String, Vec<String>)>,
}

impl Mount {
    /// A source root: `pkg/mod` under it is `<dir>/pkg/mod`.
    pub fn root(dir: &str) -> Mount {
        let under = if dir.is_empty() || dir == "." { "*".to_owned() } else { format!("{dir}/*") };
        Mount { name: String::new(), map: vec![("./*".to_owned(), vec![under])] }
    }
}

pub struct Manifest {
    /// Its file name: `package.json`, `pyproject.toml`.
    pub file: &'static str,
    /// What the manifest at repository path `path` mounts.
    pub read: fn(path: &str, text: &str) -> Vec<Mount>,
    /// A bare target as a mount matches it: `@s/pkg/sub` as written,
    /// Python's `pkg.mod` as `pkg/mod`. None for a relative target.
    pub bare: fn(&str) -> Option<String>,
    /// Configs that map bare imports for the files under their folder only
    /// (TypeScript's `paths` and `baseUrl`): see mounts/aliases.rs.
    pub aliases: Option<&'static aliases::Aliases>,
}

/// The repository paths `spec` (as `Manifest::bare` gives it) may be under
/// `mount`, in the order to try; None when the mount does not answer it.
/// A named mount that answers with no path is an import the repository
/// should hold and does not.
pub fn mounted(mount: &Mount, spec: &str) -> Option<Vec<String>> {
    let sub = if mount.name.is_empty() {
        format!("./{spec}")
    } else if spec == mount.name {
        ".".to_owned()
    } else {
        format!("./{}", spec.strip_prefix(&mount.name)?.strip_prefix('/')?)
    };
    let Some(((_, paths), rest)) = matching(&mount.map, |(k, _)| k, &sub) else { return Some(Vec::new()) };
    Some(substituted(paths, rest))
}

/// The entry of `entries` whose key (as `key` reads it) matches `sub`: one
/// equal to it, else, of the `*` patterns that match, the one with the
/// longest fixed start, as Node picks among `exports` patterns and
/// TypeScript among `paths`. With it, what its `*` stands for (None for an
/// exact key) and the length of its fixed start.
pub(in crate::lang) fn matching<'e, 's, T>(
    entries: &'e [T],
    key: fn(&T) -> &String,
    sub: &'s str,
) -> Option<(&'e T, Option<&'s str>)> {
    if let Some(exact) = entries.iter().find(|e| key(e) == sub) {
        return Some((exact, None));
    }
    entries
        .iter()
        .filter_map(|e| {
            let (head, tail) = key(e).split_once('*')?;
            let rest = sub.strip_prefix(head)?.strip_suffix(tail)?;
            Some((head.len(), e, rest))
        })
        .max_by_key(|(len, _, _)| *len)
        .map(|(_, e, rest)| (e, Some(rest)))
}

/// Each path with its `*` standing for `rest`.
pub(in crate::lang) fn substituted(paths: &[String], rest: Option<&str>) -> Vec<String> {
    paths.iter().map(|p| rest.map_or_else(|| p.clone(), |r| p.replacen('*', r, 1))).collect()
}

pub mod aliases;
#[cfg(test)]
mod tests;
