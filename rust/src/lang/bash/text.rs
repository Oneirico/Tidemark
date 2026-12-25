//! The `text` capability for this pack (see ../text.rs). Every `$NAME` is a
//! variable, from the environment or not (#135): a read with a fallback or a
//! demand (`${NAME:-value}`, `${NAME:?}`) is the environment's; a bare one is
//! when the file is a script of its own (a shebang: a file without one is
//! sourced), never sets the name and runs no other file's code in its scope
//! (`source`, `.`, `eval`). The shell's own variables are never configuration.
use tree_sitter::Node;

mod handlers;

use crate::lang::text::{Hatch, Level, Pair, Site, Text, inside};

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "(comment) @comment",
    hatches: HATCHES,
    env_reads: Some(ENV_READS),
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: Some(handlers::handler),
    handler_calls: None,
    in_test: None,
});

static HATCHES: &[Hatch] = &[Hatch {
    kind: "shellcheck-disable",
    level: Level::Low,
    what: "a shellcheck rule is suppressed",
    site: Site::Comment(r"#\s*shellcheck\s+disable="),
}];

// `-` and `:-` substitute the value; `:=`, `:?`, `#`, `%` and `/` do something else.
const ENV_DEFAULTS: &str = r#"
(expansion
  (variable_name) @name
  ["-" ":-"]
  [(word) (string) (raw_string)] @value)
"#;

/// What the shell sets or a login gives every process: never a deploy's knob.
macro_rules! not_shell_s {
    ($capture:literal) => {
        concat!(
            "(#not-match? ",
            $capture,
            r#" "^(BASH|LC|COMP|READLINE|HIST|PS[0-4]|ZSH)(_|$)")"#,
            "(#not-any-of? ",
            $capture,
            r#" "BASHOPTS" "BASHPID" "CDPATH" "COLUMNS" "DIRSTACK" "EDITOR" "EPOCHREALTIME" "EPOCHSECONDS" "EUID"
                "FUNCNAME" "GROUPS" "HOME" "HOSTNAME" "HOSTTYPE" "IFS" "LANG" "LINENO" "LINES" "LOGNAME"
                "MACHTYPE" "MAIL" "OLDPWD" "OPTARG" "OPTERR" "OPTIND" "OSTYPE" "PAGER" "PATH" "PIPESTATUS"
                "PPID" "PROMPT_COMMAND" "PWD" "RANDOM" "REPLY" "SECONDS" "SHELL" "SHELLOPTS" "SHLVL"
                "SRANDOM" "TERM" "TMPDIR" "UID" "USER" "VISUAL")"#
        )
    };
}

// A fallback with a value (`${X:-a}`, `${X:=a}`) or a demand (`${X:?}`) is
// the environment's: `@name`. Every other read (`$X`, `${X}`, `${X:-}`,
// `${X+…}`, `${#X}`) is `@bare`: the environment's only in a script of its
// own (`@script`, a shebang) that sources nothing and never sets `X`; a file
// without one is sourced, and reads what its caller set. Positional and
// special parameters are not a `variable_name`. What the script sets is
// `@local`, in the statement `@sets`.
const ENV_READS: &str = concat!(
    "((simple_expansion (variable_name) @bare)",
    not_shell_s!("@bare"),
    ")\n((expansion . (variable_name) @bare)",
    not_shell_s!("@bare"),
    ")\n((expansion (variable_name) @name [\"-\" \":-\" \"=\" \":=\"] (_))",
    not_shell_s!("@name"),
    ")\n((expansion (variable_name) @name [\"?\" \":?\"])",
    not_shell_s!("@name"),
    r#")
((program . (comment) @script) (#match? @script "^#!"))
(variable_assignment name: (variable_name) @local) @sets
(for_statement variable: (variable_name) @local)
(declaration_command ["local" "declare" "typeset"] (variable_name) @local)
((command name: (command_name) @_set argument: (word) @local) @sets
  (#any-of? @_set "read" "mapfile" "readarray" "getopts"))
((command name: (command_name) @_printf argument: (word) @_v . argument: (word) @local) @sets
  (#eq? @_printf "printf") (#eq? @_v "-v"))
(command name: (command_name) @sources (#any-of? @sources "source" "." "eval"))
"#
);

fn literal(node: &Node, _text: &str) -> Option<(usize, usize)> {
    matches!(node.kind(), "string" | "raw_string").then(|| inside(node, 1, 1)).flatten()
}

fn assignment<'t>(node: &Node<'t>, _text: &str) -> Option<Pair<'t>> {
    if node.kind() != "variable_assignment" {
        return None;
    }
    Some((node.child_by_field_name("name")?, node.child_by_field_name("value")?))
}

fn comparison<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    if node.kind() != "binary_expression" {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    matches!(text.get(op.byte_range()), Some("=" | "==" | "!="))
        .then(|| Some((node.child_by_field_name("left")?, node.child_by_field_name("right")?)))
        .flatten()
}
