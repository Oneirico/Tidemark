//! Shell (#135): what swallows a failure in a script. Only shapes whose
//! intent to swallow is unstated; a probe or a condition is not one.
use serde_json::json;

use super::*;
use crate::checks::escape_hatches::testkit::{run, summary};

fn found(src: &str) -> Vec<String> {
    summary(&run(&ErrorHandling, &[("ci/deploy.sh", src)], json!({})))
}

fn none(src: &str) {
    let got = found(src);
    assert!(got.is_empty(), "{got:?}\n{src}");
}

#[test]
fn or_true_after_a_build_test_or_deploy_step_swallows_its_failure() {
    let src = "set -eu\nnpm test || true\ncargo build --release || :\nkubectl apply -f k8s/ 2>/dev/null || true\n\
               cd \"$dir\" || true\ngit push origin main || true\nmake || true\n";
    assert_eq!(
        found(src),
        [
            "ci/deploy.sh:swallowed@2:medium",
            "ci/deploy.sh:swallowed@3:medium",
            "ci/deploy.sh:swallowed@4:medium",
            "ci/deploy.sh:swallowed@5:medium",
            "ci/deploy.sh:swallowed@6:medium",
            "ci/deploy.sh:swallowed@7:medium"
        ]
    );
    let got = run(&ErrorHandling, &[("ci/deploy.sh", "npm   test ||  true\n")], json!({}));
    assert_eq!(got[0].key, "npm test || true");
    assert!(got[0].message.contains("`npm`"), "{}", got[0].message);
}

// The nearest false positives: probes, whose failure is an answer.
#[test]
fn a_probe_or_cleanup_followed_by_or_true_is_not_swallowing() {
    none(
        "set -e\ncommand -v shellcheck >/dev/null || true\ngrep -q pattern file || true\n\
          rm -f \"$tmp\" || true\nkill \"$pid\" 2>/dev/null || true\ndiff -u a b || true\n\
          docker rm -f web || true\nmkdir -p out || true\n((count++)) || true\nread -r -d '' body || true\n\
          git commit -m wip || true\ngit fetch --unshallow || true\nmake clean || true\nnpm || true\n",
    );
}

#[test]
fn a_condition_a_substitution_or_a_handled_failure_is_not_swallowing() {
    none(
        "if npm test || true; then :; fi\nwhile make || true; do break; done\n\
          version=$(git describe --tags 2>/dev/null || true)\n\
          npm test || exit 1\ncargo build || return 1\nnpm test || fail \"tests failed\"\n\
          npm test && echo ok || true\nnpm test | tee log || true\n",
    );
}

#[test]
fn a_comment_that_gives_the_reason_states_the_intent() {
    none(
        "npm audit || true # advisory only: the report is read by hand\n# lint is advisory until #12\nnpm run lint || true\n",
    );
    none(
        "brew install \"$tool\" || true\n# an install can fail partway: what follows checks the tool\ncommand -v \"$tool\"\n",
    );
    // A comment a blank line away is about something else.
    assert_eq!(found("# build it\n\nnpm run build || true\n\n# next\n"), ["ci/deploy.sh:swallowed@3:medium"]);
}

#[test]
fn set_plus_e_left_on_after_errexit_swallows_every_later_failure() {
    assert_eq!(
        found("set -euo pipefail\nnpm ci\nset +e\nnpm test\nnpm run build\n"),
        ["ci/deploy.sh:swallowed@3:medium"]
    );
    assert_eq!(found("#!/bin/bash -e\nset +o errexit\ndeploy\n"), ["ci/deploy.sh:swallowed@2:medium"]);
}

#[test]
fn set_plus_e_that_is_restored_or_whose_status_is_read_or_without_errexit_is_fine() {
    none("set -e\nset +e\nnpm test\nset -e\n");
    none("set -e\nset +e\nout=$(npm test)\nstatus=$?\nexit \"$status\"\n");
    none("set +e\nnpm test\n");
    none("set -e\nf() {\n  set +e\n  probe\n}\n");
    none("set -e\nset +e # the remaining steps are best effort\nnotify\n");
    none("set -e\nset -x\nset -- a b\n");
}

#[test]
fn an_err_trap_that_only_logs_without_errexit_lets_the_script_go_on() {
    assert_eq!(found("trap 'echo \"failed at $LINENO\" >&2' ERR\ndeploy\n"), ["ci/deploy.sh:swallowed@1:medium"]);
    // With errexit the script still stops after the trap; one that exits stops it.
    none("set -e\ntrap 'echo \"failed at $LINENO\" >&2' ERR\ndeploy\n");
    none("trap 'echo failed >&2; exit 1' ERR\ndeploy\n");
    none("trap on_error ERR\ntrap 'rm -rf \"$tmp\"' EXIT\ntrap 'echo bye' EXIT INT TERM\n");
}

#[test]
fn text_that_merely_looks_like_a_swallow_is_not_one() {
    none("# npm test || true\necho 'npm test || true'\ncat <<'EOF'\nnpm test || true\nset +e\nEOF\n");
}

/// Idioms from Tidemark's own scripts: `|| true` after a probe inside a
/// substitution, and failures answered by `fail` or a block that exits.
#[test]
fn tidemark_s_own_idioms_swallow_nothing() {
    none(
        "set -eu\nwant=$(grep -Eo \"x\" \"$tmp/action.yml\" | cut -d ' ' -f 1 | head -n 1 || true)\n\
          bad=$(cargo tree --locked | grep -v '^tidemark ' || true)\n\
          [ -z \"$bad\" ] || { echo \"not permitted:\"; echo \"$bad\"; exit 1; }\n\
          curl -fsSL -o \"$2\" \"$1\" || fail \"could not download $1\"\n\
          rustup show active-toolchain > /dev/null 2>&1 || rustup toolchain install\n\
          trap 'rm -rf \"$tmp\"' EXIT INT TERM\n(cd rust && cargo build --locked --release)\n",
    );
}
