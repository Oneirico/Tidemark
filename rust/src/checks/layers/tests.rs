use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

fn file(rel: &str, text: &str) -> SourceFile {
    let is_test = rel.contains(".test.") || rel.rsplit('/').next().is_some_and(|n| n.starts_with("test_"));
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack_of(rel).unwrap(), is_test, Scope::Runtime, text.to_owned())
}

fn findings(settings: Value, files: &[(&str, &str)]) -> Vec<Finding> {
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| file(rel, text)).collect();
    let ctx = Ctx { root: Path::new("."), files: &files };
    let Value::Object(settings) = settings else { panic!("settings must be an object") };
    assert_eq!(Layers.validate(&settings), Ok(()));
    Layers
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            Output::Floor { .. } => None,
        })
        .collect()
}

fn at(fs: &[Finding]) -> Vec<String> {
    fs.iter().map(|f| format!("{}@{}", f.file, f.line)).collect()
}

fn rule(files: &[&str], forbid: &[&str]) -> Value {
    json!({ "rules": [{ "name": "no db", "files": files, "forbid": forbid }] })
}

#[test]
fn a_forbidden_import_written_relative_or_bare_is_caught_where_the_rule_applies() {
    let settings = json!({ "rules": [{
        "name": "routes do not touch persistence",
        "files": ["src/routes/**"],
        "forbid": ["^@prisma/client$", "^src/db$"],
        "because": "routes call services",
    }]});
    let fs = findings(
        settings,
        &[
            ("src/routes/a.ts", "import { prisma } from \"../db\";\nimport x from \"../services/x\";\n"),
            ("src/routes/b.ts", "import { PrismaClient } from \"@prisma/client\";\n"),
            ("src/services/x.ts", "import { prisma } from \"../db\";\n"),
            ("app/routes/c.py", "from ..db import session\n"),
        ],
    );
    assert_eq!(at(&fs), vec!["src/routes/a.ts@1", "src/routes/b.ts@1"]);
    let f = &fs[0];
    assert_eq!((f.check.as_str(), f.rule.as_str(), f.severity), ("layers", "forbidden-import", Severity::High));
    assert_eq!(f.key, "routes do not touch persistence|../db");
    assert_eq!(f.message, "imports ../db — routes do not touch persistence (routes call services)");
}

#[test]
fn an_import_in_a_comment_or_string_an_excepted_file_or_a_test_is_not_a_crossing() {
    let settings = json!({ "rules": [{ "files": ["src/**"], "except": ["src/db/**"], "forbid": ["^src/db$"] }] });
    let fs = findings(
        settings,
        &[
            ("src/a.ts", "// import { p } from './db';\nconst s = \"import p from './db'\";\n"),
            ("src/db/index.ts", "import { p } from '../db';\n"),
            ("src/a.test.ts", "import { p } from './db';\n"),
            ("src/dbx.ts", "import { p } from './dbx/x';\n"),
        ],
    );
    assert_eq!(at(&fs), Vec::<String>::new());
}

#[test]
fn an_import_spread_over_lines_is_read_whole_at_its_first_line() {
    // The line scanner saw only `} from "../db"`, and missed it: the tree does not.
    let fs = findings(rule(&["src/**"], &["^src/db$"]), &[("src/r/a.ts", "\nimport {\n  a,\n  b,\n} from '../db';\n")]);
    assert_eq!(at(&fs), vec!["src/r/a.ts@2"]);
    assert_eq!(fs[0].key, "no db|../db");
}

#[test]
fn every_kind_of_import_is_tested_require_and_dynamic_import_too() {
    let text = "const a = require('../db');\nconst b = () => import('../db');\nexport { c } from '../db';\n";
    let fs = findings(rule(&["src/**"], &["^src/db$"]), &[("src/r/a.js", text)]);
    assert_eq!(at(&fs), vec!["src/r/a.js@1", "src/r/a.js@2", "src/r/a.js@3"]);
}

#[test]
fn match_chooses_what_a_pattern_is_tested_against() {
    let files = [("src/a.ts", "import x from './node';\nimport fs from 'node:fs';\n")];
    let spec = json!({ "rules": [{ "files": ["src/**"], "forbid": ["^\\.|node"], "match": "specifier" }] });
    assert_eq!(at(&findings(spec, &files)), vec!["src/a.ts@1", "src/a.ts@2"]);
    let path = json!({ "rules": [{ "files": ["src/**"], "forbid": ["^src/"], "match": "path" }] });
    assert_eq!(at(&findings(path, &files)), vec!["src/a.ts@1"]);
    // Both: the target as written or, for a relative one, its resolved path.
    let both = json!({ "rules": [{ "name": "r", "files": ["src/**"], "forbid": ["^src/node$", "^node:"] }] });
    assert_eq!(at(&findings(both, &files)), vec!["src/a.ts@1", "src/a.ts@2"]);
}

#[test]
fn python_relative_and_absolute_imports_are_both_tested() {
    let settings = json!({ "rules": [{ "files": ["app/routes/**"], "forbid": ["^app/db$", "^sqlalchemy(\\.|$)"] }] });
    let fs = findings(
        settings,
        &[
            ("app/routes/c.py", "from ..db import session\nimport sqlalchemy.orm\nfrom ..dbx import y\n"),
            ("app/routes/d.py", "def f():\n    from ..db import s\n# from ..db import t\n"),
        ],
    );
    assert_eq!(at(&fs), vec!["app/routes/c.py@1", "app/routes/c.py@2", "app/routes/d.py@2"]);
}

#[test]
fn julia_modules_and_included_files_are_imports() {
    let settings = json!({ "rules": [{ "files": ["src/api/**"], "forbid": ["^Persistence$", "^src/db$"] }] });
    let text = "using Persistence\nusing PersistenceUtils\ninclude(\"../db.jl\")\n# using Persistence\n";
    let fs = findings(settings, &[("src/api/a.jl", text)]);
    assert_eq!(at(&fs), vec!["src/api/a.jl@1", "src/api/a.jl@3"]);
}

#[test]
fn bash_sourced_files_are_imports() {
    let fs = findings(
        rule(&["bin/**"], &["^bin/db$"]),
        &[("bin/a.sh", "source ./db.sh\necho source ./db.sh\n# . ./db.sh\n. ./dbx.sh\n")],
    );
    assert_eq!(at(&fs), vec!["bin/a.sh@1"]);
}

#[test]
fn without_rules_nothing_is_found() {
    assert!(findings(json!({}), &[("src/a.ts", "import x from './db';\n")]).is_empty());
}

#[test]
fn settings_are_refused_by_name() {
    let refused = |v: Value| {
        let Value::Object(s) = v else { panic!() };
        Layers.validate(&s).unwrap_err()
    };
    assert_eq!(refused(json!({ "rule": [] })), "rule: unknown setting");
    assert_eq!(refused(json!({ "rules": {} })), "rules: must be an array");
    assert_eq!(
        refused(json!({ "rules": [{ "files": ["a/**"], "forbid": ["x"], "match": "nope" }] })),
        "rules[0].match: must be one of \"both\", \"specifier\", \"path\""
    );
    assert_eq!(
        refused(json!({ "rules": [{ "files": [], "forbid": "x", "becuase": "" }] })),
        "rules[0].becuase: unknown setting\nrules[0].forbid: must be an array of strings\nrules[0].files: must not be empty"
    );
    assert_eq!(refused(json!({ "rules": [{ "forbid": ["x"] }] })), "rules[0].files: is required");
}

#[test]
fn a_pattern_with_look_around_is_refused_not_ignored() {
    // ADR-0003 §4: the `regex` crate runs in linear time and has no
    // look-around; a rule that cannot run must say so, not pass.
    let Value::Object(s) = json!({ "rules": [{ "files": ["src/**"], "forbid": ["^(?!node:|\\.)"] }] }) else {
        panic!()
    };
    let e = Layers.validate(&s).unwrap_err();
    assert!(e.starts_with("rules[0].forbid[0]: not a pattern Tidemark can run"), "{e}");
}
