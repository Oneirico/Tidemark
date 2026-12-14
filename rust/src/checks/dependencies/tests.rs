use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{Dependencies, ID};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

pub(super) struct Repo(pub PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `(rule, file, key)` of every finding of a run over `files`, with `settings`.
pub(super) fn run(files: &[(&str, &str)], settings: &str) -> Vec<(String, String, String)> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-deps-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "exclude": ["fixtures/**"], "checks": {{ "{ID}": {settings} }} }}"#);
    for (rel, text) in files.iter().chain(&[(".tidemark/config.json", config.as_str())]) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| (f.rule, f.file, f.key)).collect()
}

/// The `undeclared` findings' `file key`.
fn undeclared(files: &[(&str, &str)]) -> Vec<String> {
    let all = run(files, "{}");
    all.into_iter().filter(|(rule, _, _)| rule == "undeclared").map(|(_, file, key)| format!("{file} {key}")).collect()
}

const PACKAGE_JSON: &str = r#"{ "name": "app", "dependencies": { "react": "1", "lodash": "4", "@scope/kit": "1" },
  "devDependencies": { "vitest": "1", "@types/express": "4", "typescript": "5" } }"#;

#[test]
fn javascript_an_import_no_package_json_declares_fails() {
    let got = undeclared(&[
        ("package.json", PACKAGE_JSON),
        (
            "src/a.ts",
            "import pad from \"left-padd\";\nimport pad2 from 'left-padd/x';\nimport { k } from '@scope/kits';\n",
        ),
    ]);
    assert_eq!(got, ["src/a.ts left-padd|package.json", "src/a.ts @scope/kits|package.json"]);
}

#[test]
fn javascript_builtins_declared_aliases_members_and_dev_dependencies_pass() {
    let tsconfig = "{\n  // comments, as tsc allows\n  \"compilerOptions\": { \"baseUrl\": \"src\", \"paths\": { \"@app/*\": [\"src/app/*\"], }, },\n}\n";
    let got = undeclared(&[
        ("package.json", PACKAGE_JSON),
        ("tsconfig.json", tsconfig),
        ("src/util/x.ts", "export const x = 1;\n"),
        (
            "src/a.ts",
            "import fs from 'node:fs';\nimport path from 'path';\nimport p from 'fs/promises';\nimport React from 'react';\n\
             import fp from 'lodash/fp';\nimport { k } from '@scope/kit/sub';\nimport type { Request } from 'express';\n\
             import a from '@app/a';\nimport b from '@/b';\nimport u from 'util/x';\nimport r from './r';\nimport v from 'virtual:x';\n\
             import { ui } from '@acme/ui';\ntry { require('optional-native'); } catch {}\n",
        ),
        ("packages/ui/package.json", r#"{ "name": "@acme/ui", "dependencies": { "clsx": "2" } }"#),
        ("packages/ui/src/i.ts", "import clsx from 'clsx';\nimport ts from 'typescript';\n"),
        ("test/a.test.ts", "import { it } from 'vitest';\n"),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn the_key_names_the_nearest_manifest_and_a_file_with_none_is_not_judged() {
    let got = undeclared(&[
        ("packages/ui/package.json", r#"{ "name": "@acme/ui" }"#),
        ("packages/ui/src/i.ts", "import made from 'made-up-name';\n"),
        ("loose/s.js", "const x = require('made-up-name');\n"),
    ]);
    assert_eq!(got, ["packages/ui/src/i.ts made-up-name|packages/ui/package.json"]);
}

const PYPROJECT: &str = "[project]\nname = \"mypkg\"\ndependencies = [\n  \"Requests[socks]>=2\",\n  \"PyYAML\",\n  \"google-cloud-storage\",\n  \"nats-py\",\n  \"livekit-agents[silero]\",\n]\n";

#[test]
fn python_an_import_no_manifest_declares_fails() {
    let got = undeclared(&[
        ("pyproject.toml", PYPROJECT),
        ("mypkg/a.py", "import reqests\nfrom huggingface_hub import hf_hub_download\n"),
    ]);
    assert_eq!(got, ["mypkg/a.py reqests|pyproject.toml", "mypkg/a.py huggingface_hub|pyproject.toml"]);
}

#[test]
fn python_standard_library_own_modules_aliases_and_dev_dependencies_pass() {
    let got = undeclared(&[
        ("pyproject.toml", PYPROJECT),
        ("requirements-dev.txt", "# tools\npytest==8\n"),
        ("mypkg/__init__.py", ""),
        ("mypkg/sub.py", ""),
        (
            "mypkg/a.py",
            "import os, sys\nfrom __future__ import annotations\nfrom . import sub\nimport requests\nimport yaml\n\
             from google.cloud import storage\nimport mypkg.sub\ntry:\n    import ujson as json\nexcept ImportError:\n    import json\n",
        ),
        ("tests/test_a.py", "import pytest\nfrom mypkg import sub\n"),
        (
            "mypkg/b.py",
            "import nats\nfrom livekit.plugins import silero\nimport service_pb2, service_pb2_grpc\nimport badam\n",
        ),
        ("setup.py", "setup(extras_require={\"badam\": [\"badam>=1.2\"]})\n"),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

const CARGO: &str = "[package]\nname = \"app\"\n\n[dependencies]\nserde_json = \"1\"\ncore-lib = { path = \"../core\" }\n\n[dev-dependencies]\nproptest = \"1\"\n";

#[test]
fn rust_a_crate_no_cargo_toml_declares_fails() {
    let got = undeclared(&[
        ("app/Cargo.toml", CARGO),
        ("app/src/lib.rs", "use serde_jsno::Value;\npub fn f() -> u32 { rand::random() }\n"),
    ]);
    assert_eq!(got, ["app/src/lib.rs serde_jsno|app/Cargo.toml", "app/src/lib.rs rand|app/Cargo.toml"]);
}

#[test]
fn rust_std_own_modules_members_and_dev_dependencies_pass() {
    let lib = "use std::fs;\nuse crate::lang::modules;\nuse serde_json::Value;\nmod util;\nmod lang;\n\
               pub fn f() -> Value { util::g(); modules::h(); core_lib::x(); app::y(); serde_json::json!({}) }\n\
               macro_rules! m { () => { $crate::util::g() } }\n#[cfg(test)]\nmod tests { use proptest::prelude::*; }\n";
    let got = undeclared(&[
        ("app/Cargo.toml", CARGO),
        ("app/src/lib.rs", lib),
        ("app/src/util.rs", "pub fn g() {}\n"),
        ("app/src/lang/modules.rs", "pub fn h() {}\n"),
        ("app/tests/t.rs", "use app::y;\nuse proptest::prelude::*;\n"),
        ("core/Cargo.toml", "[package]\nname = \"core-lib\"\n"),
        ("core/src/lib.rs", "pub fn x() {}\n"),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

const PROJECT: &str = "name = \"Pkg1\"\nuuid = \"0\"\n\n[deps]\nDataFrames = \"a\"\n\n[extras]\nAqua = \"b\"\n";

#[test]
fn julia_a_package_no_project_toml_declares_fails() {
    let got = undeclared(&[
        ("Project.toml", PROJECT),
        ("src/Pkg1.jl", "module Pkg1\nusing Flux\nimport Zygote: gradient\nend\n"),
    ]);
    assert_eq!(got, ["src/Pkg1.jl Flux|Project.toml", "src/Pkg1.jl Zygote|Project.toml"]);
}

#[test]
fn julia_standard_library_own_modules_and_test_extras_pass() {
    let got = undeclared(&[
        ("Project.toml", PROJECT),
        (
            "src/Pkg1.jl",
            "module Pkg1\nusing LinearAlgebra, DataFrames\nusing Base.Iterators\ninclude(\"inner.jl\")\nusing .Inner\nend\n",
        ),
        ("src/inner.jl", "module Inner\nend\nusing Inner\n"),
        ("test/runtests.jl", "using Test, Aqua, Pkg1\n"),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

const GO_MOD: &str = "module example.com/app\n\ngo 1.22\n\nrequire (\n\tgithub.com/spf13/cobra v1.8.0\n\tgolang.org/x/sync v0.7.0\n\tgithub.com/lib/pq v1.10.9 // indirect\n)\n";

#[test]
fn go_a_module_no_go_mod_requires_fails_and_an_indirect_one_is_not_required() {
    let got = undeclared(&[
        ("go.mod", GO_MOD),
        ("cmd/app/main.go", "package main\n\nimport (\n\t\"github.com/spf13/cobar\"\n\tpq \"github.com/lib/pq\"\n)\n"),
    ]);
    assert_eq!(got, ["cmd/app/main.go github.com/spf13/cobar|go.mod", "cmd/app/main.go github.com/lib/pq|go.mod"]);
}

#[test]
fn go_the_standard_library_subpackages_and_the_modules_own_packages_pass() {
    let main = "package main\n\nimport (\n\t\"fmt\"\n\t\"net/http\"\n\t\"C\"\n\t\"github.com/spf13/cobra/doc\"\n\
                \t\"golang.org/x/sync/errgroup\"\n\t\"example.com/app/internal/db\"\n\t\"example.com/svc/api\"\n)\n";
    let got = undeclared(&[
        ("go.mod", GO_MOD),
        ("cmd/app/main.go", main),
        ("internal/db/db.go", "package db\n"),
        ("svc/go.mod", "module example.com/svc\n"),
        ("svc/api/api.go", "package api\n\nimport \"example.com/app/internal/db\"\n"),
    ]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn bash_sources_files_not_packages() {
    let got = undeclared(&[("package.json", "{}"), ("bin/x.sh", "source ./lib.sh\n. helpers.sh\n")]);
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn ignore_lists_what_a_host_provides() {
    let files =
        [("package.json", PACKAGE_JSON), ("src/a.ts", "import * as vscode from 'vscode';\nimport x from 'nope';\n")];
    let got: Vec<String> = run(&files, r#"{ "ignore": ["vscode"] }"#)
        .into_iter()
        .filter(|(rule, _, _)| rule == "undeclared")
        .map(|(_, _, key)| key)
        .collect();
    assert_eq!(got, ["nope|package.json"]);
}

#[test]
fn each_direct_dependency_is_reported_from_manifests_the_run_reads() {
    let got: Vec<(String, String)> = run(
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"a\"\n[dependencies]\nregex = \"1\"\n[dev-dependencies]\nregex = \"1\"\n",
            ),
            ("fixtures/package.json", r#"{ "dependencies": { "left-pad": "1" } }"#),
            ("src/lib.rs", "use regex::Regex;\n"),
        ],
        "{}",
    )
    .into_iter()
    .filter(|(rule, _, _)| rule == "new-dependency")
    .map(|(_, file, key)| (file, key))
    .collect();
    assert_eq!(got, [("Cargo.toml".to_owned(), "regex".to_owned())], "once, and not the excluded fixture's");
}

#[test]
fn new_dependencies_are_advisory_and_settings_are_checked() {
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-deps-advisory-{}", std::process::id())));
    std::fs::create_dir_all(&repo.0).unwrap();
    std::fs::write(repo.0.join("package.json"), PACKAGE_JSON).unwrap();
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let found = run_checks(&repo.0, &options).unwrap().findings;
    assert_eq!(found.len(), 6, "{found:?}");
    assert!(found.iter().all(|f| f.rule == "new-dependency" && f.advisory && !f.is_new()));
    assert!(Dependencies.validate(&serde_json::from_str(r#"{ "ignores": [] }"#).unwrap()).is_err());
    assert!(Dependencies.validate(&serde_json::from_str(r#"{ "ignore": "x" }"#).unwrap()).is_err());
    assert!(Dependencies.validate(&serde_json::from_str(r#"{ "ignore": ["x"] }"#).unwrap()).is_ok());
}
