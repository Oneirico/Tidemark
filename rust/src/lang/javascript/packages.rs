//! Which npm package a JavaScript or TypeScript import names (see ../packages.rs).
use crate::lang::packages::{Packages, Registry};

pub(in crate::lang) static PACKAGES: Packages = Packages {
    registry: Registry::Npm,
    names,
    // A bare name is a package unless a config maps it (`paths`, `baseUrl`):
    // a folder of the same name is no evidence on its own.
    local_names: false,
    // `try { require("x") } catch {}`: an optional dependency, by design.
    local: Some("(try_statement body: (statement_block) @guarded)"),
};

/// Node's own modules (`require("module").builtinModules`): `fs` and
/// `fs/promises` are Node's, with or without `node:`.
const BUILTINS: &[&str] = &[
    "assert",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "domain",
    "events",
    "fs",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "repl",
    "stream",
    "string_decoder",
    "sys",
    "timers",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

/// `lodash/fp` is `lodash`'s, `@scope/pkg/x` is `@scope/pkg`'s, and either
/// may be declared by its types alone (`@types/lodash`, `@types/scope__pkg`).
/// Relative and absolute paths, `#` subpath imports, a scheme (`node:`,
/// `virtual:`, a URL) and a loader chain (`raw!./x`) name no package; nor
/// does a name npm would refuse, which only an alias can mean (`@/x`, `~/x`,
/// `$lib`).
fn names(target: &str) -> Vec<String> {
    if target.starts_with(['.', '/', '#']) || target.contains([':', '!']) {
        return Vec::new();
    }
    let mut parts = target.split('/');
    let first = parts.next().unwrap_or_default();
    let (name, types) = match first.strip_prefix('@') {
        Some(scope) => {
            let Some(pkg) = parts.next().filter(|p| valid(p) && valid(scope)) else { return Vec::new() };
            (format!("@{scope}/{pkg}"), format!("@types/{scope}__{pkg}"))
        }
        None if valid(first) && !BUILTINS.contains(&first) => (first.to_owned(), format!("@types/{first}")),
        None => return Vec::new(),
    };
    vec![name, types]
}

/// npm's rule for a name, or one part of a scoped one: URL-safe, and not
/// starting with `.` or `_`.
fn valid(part: &str) -> bool {
    part.starts_with(|c: char| c.is_ascii_alphanumeric())
        && part.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c))
}
