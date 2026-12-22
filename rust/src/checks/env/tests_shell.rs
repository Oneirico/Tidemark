//! Shell (#135): every `$NAME` reads alike, so a read of the environment is
//! told from the script's own variable by what the script assigns.
use serde_json::json;

use super::*;
use crate::checks::escape_hatches::testkit::run;

fn found(files: &[(&str, &str)]) -> Vec<String> {
    run(&Env, files, json!({})).iter().map(|f| format!("{}:{}:{}", f.rule, f.key, f.line)).collect()
}

/// Without an `.env.example`, each name is reported where it is first read.
fn names(src: &str) -> Vec<String> {
    found(&[("deploy.sh", src)]).iter().map(|f| f.split(':').nth(1).unwrap().to_owned()).collect()
}

/// `src` as a script of its own, run rather than sourced.
fn script(src: &str) -> Vec<String> {
    names(&format!("#!/bin/sh\n{src}"))
}

#[test]
fn a_read_of_a_variable_the_script_never_sets_is_an_environment_read() {
    let src = "#!/bin/sh\nset -eu\ncurl -fsS \"$API_URL/health\"\necho ${REGION}\nprintf '%s' \"${#DEPLOY_KEY}\"\n\
               [ -n \"${TOKEN:-}\" ] && echo ${VERBOSE:+-v}\n";
    assert_eq!(names(src), ["API_URL", "REGION", "DEPLOY_KEY", "TOKEN", "VERBOSE"]);
    let declared = found(&[(".env.example", "API_URL=\nREGION=\nTOKEN=\n# VERBOSE=1\n"), ("deploy.sh", src)]);
    assert_eq!(declared, ["undeclared:DEPLOY_KEY:0"]);
}

#[test]
fn a_fallback_or_a_demand_reads_the_environment_even_where_the_script_assigns_it_or_is_sourced() {
    let src = "API_URL=\"${API_URL:-http://localhost:8080}\"\n: \"${TOKEN:?set TOKEN}\"\n\
               : \"${CACHE_DIR:=/tmp/c}\"\nretries=${RETRIES-$((1 + 2))}\n: ${NAME:?}\n";
    assert_eq!(names(src), ["API_URL", "TOKEN", "CACHE_DIR", "RETRIES", "NAME"]);
}

// The nearest false positive: a file without a shebang is sourced, and reads
// what its caller set; `${X:-}` there is `set -u`'s guard, not a default.
#[test]
fn a_sourced_library_s_bare_and_empty_fallback_reads_are_its_caller_s() {
    let lib = "probe() {\n  echo \"$HOST:$PORT\" \"${CONTEXT}\"\n  [ -n \"${ALLOW_DELETE:-}\" ] && [ \"${DEBUG-}\" ]\n}\n\
               retries=\"${PROBE_RETRIES:-30}\"\n";
    assert_eq!(names(lib), ["PROBE_RETRIES"]);
    assert_eq!(script(lib), ["HOST", "PORT", "CONTEXT", "ALLOW_DELETE", "DEBUG", "PROBE_RETRIES"]);
}

// The nearest false positive of a fallback: one read after the script set the name.
#[test]
fn a_fallback_after_the_script_set_the_name_reads_the_script_s_own() {
    let src = "OUT=\"\"\ncase $1 in --out) OUT=$2 ;; esac\nOUT=\"${OUT:-$(mktemp -d)}\"\n\
               KEEP=\"$(query)\"\n[ \"${KEEP:-0}\" -ge 90 ]\nread -r LIMIT < f\necho \"${LIMIT:-1}\"\n\
               DIR=\"${DIR:-/tmp}\"\necho \"${DIR:-/var}\"\n";
    assert_eq!(names(src), ["DIR"]);
}

// The nearest false positives: a script's own variables, however it sets them.
#[test]
fn what_the_script_assigns_reads_or_loops_over_is_its_own() {
    let src = "OUT=dist\nexport TAG=v1\nlocal NAME\ndeclare -a FILES\nread -r HOST PORT < conf\n\
               printf -v STAMP '%s' now\nfor F in a b; do echo \"$F\"; done\nmapfile -t LINES < f\n\
               getopts 'ab' OPT\necho \"$OUT $TAG $NAME ${FILES[@]} $HOST $PORT $STAMP $LINES $OPT\"\n";
    assert!(script(src).is_empty(), "{:?}", script(src));
}

#[test]
fn the_shell_s_own_variables_and_parameters_are_not_reads() {
    let src = "echo \"$1 $# $@ $? $$ $! $0 $* $-\"\necho \"$HOME $PATH $PWD $USER $IFS $RANDOM $LINENO\"\n\
               echo \"${BASH_SOURCE[0]} $BASH_VERSION $FUNCNAME $PIPESTATUS $OPTARG $OPTIND $REPLY $SECONDS\"\n\
               echo \"$UID $EUID $PPID $OSTYPE $HOSTNAME $SHLVL $OLDPWD $TERM $LC_ALL $TMPDIR $SHELL\"\n\
               echo \"$lower_case $Mixed\"\n";
    assert!(script(src).is_empty(), "{:?}", script(src));
}

// A sourced file may set any name: a bare read there could be its variable,
// so only a read with a fallback is the environment's.
#[test]
fn after_a_source_only_a_read_with_a_fallback_counts() {
    let src = ". \"$(dirname \"$0\")/lib.sh\"\necho \"$ROOT\"\necho \"${PORT:-8080}\"\n";
    assert_eq!(script(src), ["PORT"]);
    assert_eq!(script("source ./env.sh\necho \"$ROOT\"\n"), Vec::<String>::new());
    assert_eq!(script("eval \"$(ssh-agent)\"\necho \"$SSH_AUTH_SOCK\"\n"), Vec::<String>::new());
}

#[test]
fn a_read_in_a_comment_a_single_quoted_string_or_a_heredoc_that_does_not_expand_is_text() {
    let src = "# echo $IN_COMMENT\necho '$IN_SINGLE_QUOTES'\ncat <<'EOF'\n$IN_HEREDOC\nEOF\n";
    assert!(script(src).is_empty(), "{:?}", script(src));
}

/// What every GitHub Actions job is given is the runner's; the token is not.
#[test]
fn a_runner_s_default_variables_are_the_platform_s_a_token_passed_in_is_not() {
    let src = "echo \"path=$RUNNER_TEMP/bin\" >> \"$GITHUB_OUTPUT\"\ncd \"$GITHUB_WORKSPACE\"\n\
               curl -H \"Authorization: Bearer $GITHUB_TOKEN\" \"$GITHUB_API_URL/repos/$GITHUB_REPOSITORY\"\n";
    assert_eq!(script(src), ["GITHUB_TOKEN"]);
}

/// Idioms from Tidemark's own scripts: defaults to the shell's variables,
/// a script's own names, and the platform's.
#[test]
fn tidemark_s_own_idioms_read_only_what_they_name() {
    let src = "#!/bin/sh\nset -eu\ncd \"$(dirname \"$0\")\"\nversion='' dir=\"${HOME:-}/.local/bin\" target=''\n\
               case \":${PATH:-}:\" in *\":$dir:\"*) ;; esac\nseconds=${1:-60}\ntargets=${*:-a b}\n\
               cargo \"+${TOOLCHAIN:-nightly}\" fuzz run \"$seconds\" $targets\n";
    assert_eq!(names(src), ["TOOLCHAIN"]);
}
