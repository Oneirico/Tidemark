//! The `modules` capability for Bash (see ../modules.rs). A sourced file is
//! an edge of the change map (#94) when its path is written out: as a path
//! (`source lib/x.sh`, `. ./x.sh`), or from the script's own folder however
//! it is spelled (`"$(dirname "$0")/x.sh"`, `"${BASH_SOURCE%/*}/x.sh"`,
//! bats' `"$BATS_TEST_DIRNAME/x.sh"`). Bash reads a relative path against
//! the working directory, which the text cannot tell; it is read against the
//! script's folder, as a script run from there reads it, and one that names
//! no file is unresolved. A path built from any other variable
//! (`"$DIR/x.sh"`) is never guessed: it is a pattern, `**/x`, that the
//! change map reports and does not follow.
use crate::lang::Captures;
use crate::lang::modules::{Binds, Import, Modules, dirname, import_at, join, strip_any, unquoted};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: QUERY,
    read,
    relative,
    rooted: |_| None,
    module_id: Some(module_id),
    // A script that sources one that sources it back usually guards against
    // a second load with a variable: whether it loops is decided at run time.
    cycles: false,
    items: false,
    declares: None,
    local: None,
    // A heredoc's first run of text, and all of one without expansions, has
    // no node of its own: `@body` is the heredoc less the code inside it.
    strings: r"
[(string_content) (raw_string) (ansi_c_string) (heredoc_content)] @text
(heredoc_body) @body
",
    packages: None,
    manifest: None,
});

// `source f` and `. f`: the file is the first argument. bats' `load f`
// reads `f.bash`, or `f` as written, from the test's own folder: the
// extension is dropped from a file's node, so either lands on the same one.
// `bats_load_library` searches `BATS_LIB_PATH`, outside the repository.
const QUERY: &str = r#"
(command
  name: (command_name) @fn
  .
  argument: (_) @target
  (#match? @fn "^(source|\\.|load)$")) @import
"#;

/// The ways a script names its own folder.
const OWN_FOLDER: &[&str] = &[
    "$(dirname $0)",
    "$(dirname ${BASH_SOURCE[0]})",
    "$(dirname $BASH_SOURCE)",
    "$(dirname ${BASH_SOURCE})",
    "${BASH_SOURCE%/*}",
    "${BASH_SOURCE[0]%/*}",
    "${0%/*}",
    "$BATS_TEST_DIRNAME",
    "${BATS_TEST_DIRNAME}",
];

fn read(m: &Captures, text: &str) -> Option<Import> {
    let at = m.get("import")?;
    import_at(&at, unquoted(&m.get("target")?, text), Binds::Load)
}

fn module_id(path: &str) -> String {
    strip_any(path, &[".bash", ".sh"]).to_owned()
}

/// Any path but an absolute one or one from home, against the script's
/// folder; one built from a variable as a pattern (see the module's doc).
fn relative(target: &str, from: &str) -> Option<String> {
    let dir = dirname(from);
    if let Some(rest) = OWN_FOLDER.iter().find_map(|f| target.strip_prefix(f)) {
        return Some(module_id(&join(dir, rest.trim_start_matches('/'))));
    }
    if target.contains('$') {
        return Some(module_id(&built(target)));
    }
    (!target.starts_with(['/', '~'])).then(|| module_id(&join(dir, target)))
}

/// Each expansion (`$X`, `${X}`, `$(…)`) as `**`.
fn built(target: &str) -> String {
    let mut out = String::new();
    let mut chars = target.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('$', Some('{' | '(')) => {
                let close = if chars.next() == Some('{') { '}' } else { ')' };
                let mut depth = 1usize;
                for d in chars.by_ref() {
                    depth = match d {
                        '{' | '(' => depth + 1,
                        _ if d == close => depth - 1,
                        _ => depth,
                    };
                    if depth == 0 {
                        break;
                    }
                }
                push_any(&mut out);
            }
            ('$', _) => {
                while chars.next_if(|d| d.is_ascii_alphanumeric() || matches!(d, '_' | '@' | '*' | '#' | '?')).is_some()
                {
                }
                push_any(&mut out);
            }
            _ => out.push(c),
        }
    }
    out
}

fn push_any(out: &mut String) {
    if !out.ends_with("**") {
        out.push_str("**");
    }
}
