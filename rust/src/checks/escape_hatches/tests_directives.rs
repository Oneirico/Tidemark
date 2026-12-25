//! The suppressions of oxlint, biome, pylint, ty, bandit and semgrep, and
//! Python's file-wide ones (#166): each planted, and its nearest false positive.
use serde_json::json;

use super::EscapeHatches;
use super::testkit::{run, summary};

fn found(file: &str, src: &str) -> Vec<String> {
    let got = summary(&run(&EscapeHatches, &[(file, src)], json!({})));
    got.iter().map(|f| f.trim_start_matches(file).trim_start_matches(':').to_owned()).collect()
}

/// Each source of `sources` alone, so that one's finding cannot stand for another's.
fn each(file: &str, sources: &[&str], expected: &[&str]) {
    for src in sources {
        assert_eq!(found(file, src), expected, "{src}");
    }
}

const PASSES: &[&str] = &[];

#[test]
fn oxlint_for_a_line_is_low_and_for_the_rest_of_a_file_medium() {
    let lines = [
        "f(); // oxlint-disable-line no-console\n",
        "// oxlint-disable-next-line no-console, typescript/no-floating-promises -- why\nf();\n",
        "// oxlint-disable-next-line\nf();\n",
        "// oxlint-disable-next-line eslint(eqeqeq) as printed\nf();\n",
        "/* oxlint-disable-next-line eqeqeq */\nf();\n",
        "//oxlint-disable-line no-console because we print\n",
    ];
    each("a.ts", &lines, &["oxlint-disable@1:low"]);
    let files = [
        "/* oxlint-disable */\n",
        "// oxlint-disable no-console\n",
        "/* oxlint-disable no-console, no-alert */\nf();\n/* oxlint-enable no-console, no-alert */\n",
        "/* oxlint-disable\n  no-console */\n",
        "/* oxlint-disable -- generated */\n",
    ];
    each("a.js", &files, &["oxlint-disable-file@1:medium"]);
    assert_eq!(
        found(
            "a.tsx",
            "const a = (\n  <p>\n    {/* oxlint-disable-next-line react/no-danger */}\n    <b />\n  </p>\n);\n"
        ),
        ["oxlint-disable@3:low"]
    );
}

#[test]
fn oxlint_in_prose_in_a_string_and_switched_on_passes() {
    let sources = [
        "/* oxlint-enable no-console */\n",
        "// we use oxlint-disable-next-line for this\n",
        "// oxlint-disable comments are counted\n",
        "// oxlint-disable-next-line comments need a reason\n",
        "// oxlint-disabled\n",
        "const s = '// oxlint-disable-line no-console';\n",
    ];
    each("a.ts", &sources, PASSES);
}

#[test]
fn biome_for_a_line_is_low_and_for_a_range_or_a_file_medium() {
    let lines = [
        "// biome-ignore lint/suspicious/noDebugger: needed\ndebugger;\n",
        "/* biome-ignore format: a table */\n",
        "/** biome-ignore lint: x */\n",
        "// biome-ignore lint(style/useConst) format: older form\n",
        "// biome-ignore lint/a11y lint/style: two\n",
    ];
    each("a.ts", &lines, &["biome-ignore@1:low"]);
    each("a.ts", &["// biome-ignore-all lint/suspicious/noDebugger: generated\n"], &["biome-ignore-all@1:medium"]);
    let range = "// biome-ignore-start lint: legacy\na == b;\n// biome-ignore-end lint: legacy\n";
    each("a.ts", &[range], &["biome-ignore-start@1:medium"]);
    let block = "/*\n * Why.\n * biome-ignore lint/style: a\n * biome-ignore lint/a11y: b\n */\n";
    assert_eq!(found("a.ts", block), ["biome-ignore@3:low", "biome-ignore@4:low"]);
    assert_eq!(
        found("a.jsx", "const a = (\n  <p>\n    {/* biome-ignore lint/a11y: x */}\n    <b />\n  </p>\n);\n"),
        ["biome-ignore@3:low"]
    );
}

#[test]
fn biome_in_prose_in_a_string_and_without_a_category_passes() {
    let sources = [
        "// we use biome-ignore for generated code: it is short\n",
        "// biome-ignore comments need a category: see the docs\n",
        "// use `biome-ignore lint: reason`\n",
        "// biome-ignore-end lint: legacy\n",
        "const s = '// biome-ignore lint: x';\n",
    ];
    each("a.ts", &sources, PASSES);
}

#[test]
fn pylint_for_a_line_or_a_block_is_low_and_at_module_level_medium() {
    let lines = [
        "x = f()  # pylint: disable=no-member\n",
        "x = f()  # noqa: E501 pylint:disable=no-member,invalid-name\n",
        "x = f()  # why # pylint: disable=no-member; the stub is wrong\n",
        "# pylint: disable-next=no-member\nx = f()\n",
        "x = f()  # pylint: disable = W0611\n",
    ];
    for src in lines {
        let got: Vec<String> = found("a.py", src).into_iter().filter(|f| !f.starts_with("noqa")).collect();
        assert_eq!(got, ["pylint-disable@1:low"], "{src}");
    }
    assert_eq!(found("a.py", "def f():\n    # pylint: disable=no-member\n    g()\n"), ["pylint-disable@2:low"]);
    let files = [
        "# pylint: skip-file\n",
        "# pylint: disable=invalid-name\nx = 1\n",
        "x = 1  # pylint: disable=all\n",
        "# pylint: disable=no-member\nf()\n# pylint: enable=no-member\n",
    ];
    each("a.py", &files, &["pylint-disable-file@1:medium"]);
}

#[test]
fn pylint_in_prose_in_a_string_and_switched_on_passes() {
    let sources = [
        "# pylint: enable=no-member\n",
        "# we write pylint: disable=no-member for the generated stubs\n",
        "# add `pylint: disable=no-member` there\n",
        "# add `# pylint: disable=no-member` or `# nosec` there\n",
        "# pylint: disable comments are counted\n",
        "s = '# pylint: disable=no-member'\n",
    ];
    each("a.py", &sources, PASSES);
}

#[test]
fn ty_for_a_line_is_low_and_before_any_code_medium() {
    let lines = [
        "x = f()  # ty: ignore\n",
        "x = f()  # ty:ignore[missing-argument, unresolved-import]\n",
        "x = f()  # fmt: skip  # ty: ignore[missing-argument]\n",
        "x = f()  # ty: ignore the stub is wrong\n",
    ];
    each("a.py", &lines, &["ty-ignore@1:low"]);
    assert_eq!(found("a.py", "\"\"\"Doc.\"\"\"\n# ty: ignore[missing-argument]\nf()\n"), ["ty-ignore@2:low"]);
    assert_eq!(
        found("a.py", "#!/usr/bin/env python\n# ty: ignore[missing-argument]\nf()\n"),
        ["ty-ignore-file@2:medium"]
    );
}

#[test]
fn ty_in_prose_and_in_a_string_passes() {
    let sources = [
        "# use ty: ignore for this\n",
        "x = 1  # silence it with `# ty: ignore[missing-argument]`\n",
        "# empty: ignore\n",
        "x = 1  # ty: ignored\n",
        "s = '# ty: ignore'\n",
    ];
    each("a.py", &sources, PASSES);
}

#[test]
fn nosec_is_low_and_passes_in_prose_and_in_a_string() {
    let lines = [
        "f()  # nosec\n",
        "f()  #nosec B602, B607\n",
        "f()  # nosec the input is ours\n",
        "f()  # the input is ours  # nosec assert_used\n",
        "f()  # nosec: B101 # why\n",
        "# nosec B608\n",
    ];
    each("a.py", &lines, &["nosec@1:low"]);
    let sources = [
        "# add # nosec to silence bandit\n",
        "# nosec comments are counted\n",
        "x = 1  # we never write nosec\n",
        "x = 1  # not `# nosec`\n",
        "x = 1  # nosecurity\n",
        "s = '# nosec'\n",
    ];
    each("a.py", &sources, PASSES);
}

#[test]
fn nosemgrep_is_low_in_both_languages_and_passes_in_prose_and_in_a_string() {
    let py = [
        "f()  # nosemgrep\n",
        "# nosemgrep: python.lang.security.audit\nf()\n",
        "f()  # nosem\n",
        "f()  # why # nosemgrep: a.b-c\n",
        "f()  # why nosemgrep: a.b-c\n",
    ];
    each("a.py", &py, &["nosemgrep@1:low"]);
    let ts = ["f(); // nosemgrep\n", "/* nosemgrep: a.b.c, d.e */\nf();\n", "f(); // why // NOSEMGREP:a.b\n"];
    each("a.ts", &ts, &["nosemgrep@1:low"]);
    each(
        "a.py",
        &[
            "# we use nosemgrep for this\n",
            "# add # nosemgrep to it\n",
            "# not `# nosemgrep: a.b`\n",
            "s = '# nosemgrep'\n",
        ],
        PASSES,
    );
    each("a.ts", &["// the nosemgrep comment\n", "const s = '// nosemgrep';\n", "// nosemantics\n"], PASSES);
}

#[test]
fn a_whole_file_noqa_is_medium_and_not_a_lines_noqa() {
    let ruff = ["# ruff: noqa\n", "# ruff: noqa: F401, E402\nimport a\n", "#ruff:NOQA\n", "# why # ruff: noqa: F401\n"];
    each("a.py", &ruff, &["ruff-noqa-file@1:medium"]);
    each("a.py", &["# flake8: noqa\n", "# flake8: noqa: E501\n"], &["flake8-noqa-file@1:medium"]);
    // The line's own directive is still counted once, and as itself.
    each("a.py", &["import a  # noqa: F401\n"], &["noqa@1:low"]);
}

#[test]
fn a_whole_file_noqa_after_code_in_prose_or_without_a_code_passes() {
    let sources = [
        // Ruff and flake8 warn about it and suppress nothing.
        "import a  # ruff: noqa\n",
        "import a  # flake8: noqa\n",
        "# we use ruff: noqa for generated files\n",
        "# add # ruff: noqa to generated files\n",
        "# add `# ruff: noqa: F401` to generated files\n",
        "# ruff: noqa: unused-import\n",
        "# ruff: isort: skip_file\n",
        "s = '''\n# ruff: noqa\n'''\n",
    ];
    each("a.py", &sources, PASSES);
}

#[test]
fn a_type_checker_loosened_for_a_file_is_medium() {
    let mypy = ["# mypy: ignore-errors\n", "# mypy: disallow-any-generics, ignore_errors = True\n"];
    each("a.py", &mypy, &["mypy-ignore-errors@1:medium"]);
    let pyright = [
        "# pyright: basic\n",
        "#pyright:basic, reportPrivateUsage=error\n",
        "# pyright: strict, reportPrivateUsage=false\n",
        "# pyright: reportMissingImports = none\n",
    ];
    each("a.py", &pyright, &["pyright-file@1:medium"]);
}

#[test]
fn a_type_checker_tightened_or_named_in_prose_passes() {
    let sources = [
        "# mypy: disallow-any-generics\n",
        "# mypy: ignore-errors=False\n",
        "# we set mypy: ignore-errors in generated files\n",
        "x = 1  # mypy: ignore-errors\n",
        "s = '''\n# mypy: ignore-errors\n'''\n",
        "# pyright: strict\n",
        "# pyright: strict, reportPrivateUsage=true\n",
        "# pyright: reportOptionalCall=error\n",
        "# pyright: basic checks run in CI\n",
        "# under pyright: basic\n",
        "s = '# pyright: basic'\n",
    ];
    each("a.py", &sources, PASSES);
}

#[test]
fn two_directives_in_one_comment_count_once_each() {
    assert_eq!(
        found("a.py", "f()  # noqa: S602  # nosec B602  # nosec B607  # type: ignore[x]  # ty: ignore[y]\n"),
        ["noqa@1:low", "nosec@1:low", "ty-ignore@1:low", "type-ignore@1:low"]
    );
    assert_eq!(
        found("a.ts", "/* biome-ignore lint/style: a\n   eslint-disable-next-line b */\n"),
        ["biome-ignore@1:low", "eslint-disable@2:low"]
    );
}

#[test]
fn ruffs_own_ignore_is_low_on_a_line_or_a_range_and_medium_for_a_file() {
    let lines = [
        "import a  # ruff: ignore[F401]\n",
        "# ruff: ignore[F401, unused-import,] kept for its side effect\nimport a\n",
        "import a  #ruff :ignore[F401]# why\n",
        "import a  # why # ruff: ignore[F401]\n",
        "# ruff: disable[E501]\nx = 1\n# ruff: enable[E501]\n",
    ];
    each("a.py", &lines, &["ruff-ignore@1:low"]);
    each("a.py", &["def f():\n    # ruff: disable[E501]\n    return 1\n"], &["ruff-ignore@2:low"]);
    let files = [
        "# ruff: file-ignore[F401]\n",
        "# ruff: disable[E501]\nx = 1\n",
        // Another list, or one inside a block, does not end it.
        "# ruff: disable[E501, F401]\n# ruff: enable[E501]\n",
        "# ruff: disable[E501]\ndef f():\n    # ruff: enable[E501]\n    return 1\n",
    ];
    each("a.py", &files, &["ruff-ignore-file@1:medium"]);
    each("a.py", &["# ruff: enable[E501]\n# ruff: disable[E501]\n"], &["ruff-ignore-file@2:medium"]);
    // Beside a `noqa`, each is counted once.
    let mut both = found("a.py", "import a  # noqa: F401  # ruff: ignore[E402]\n");
    both.sort();
    assert_eq!(both, ["noqa@1:low", "ruff-ignore@1:low"]);
}

#[test]
fn what_ruff_refuses_and_what_is_quoted_or_prose_passes() {
    let sources = [
        "import a  # ruff: ignore\n",
        "import a  # ruff: ignore[]\n",
        "import a  # ruff: ignore[F401\n",
        "import a  # ruff: ignore[F401 E402]\n",
        "import a  # ruff: ignore[F401,,E402]\n",
        "import a  # ruff: Ignore[F401]\n",
        "import a  # Ruff: ignore[F401]\n",
        "import a  # ruff: disable[F401]\n",
        "import a  # ruff: file-ignore[F401]\n",
        "def f():\n    # ruff: file-ignore[F401]\n    return 1\n",
        "# ruff: enable[F401]\n",
        "# we use ruff: ignore[F401] for this\n",
        "# add # ruff: ignore[F401] to silence it\n",
        "# not `# ruff: ignore[F401]`\n",
        "s = '''\n# ruff: file-ignore[F401]\n'''\n",
        "import a  # truff: ignore[F401]\n",
    ];
    each("a.py", &sources, PASSES);
}
