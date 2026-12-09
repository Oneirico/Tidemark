use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn found(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    keys(&findings(&DeferredImports, settings, files))
}

#[test]
fn an_import_in_a_function_a_method_or_a_nested_function_is_counted() {
    let py = [
        "import os",
        "",
        "def handler(request):",
        "    from .billing import charge",
        "    import json, app.db as db",
        "    return charge(request)",
        "",
        "class Service:",
        "    async def run(self):",
        "        from . import routes, models",
        "        def inner():",
        "            import app.db",
        "        try:",
        "            import yaml",
        "        except ImportError:",
        "            yaml = None",
    ]
    .join("\n");
    let all = findings(&DeferredImports, json!({}), &[("app/server.py", &py)]);
    assert_eq!(
        keys(&all),
        [
            "app/server.py:deferred-import:.billing",
            "app/server.py:deferred-import:.models",
            "app/server.py:deferred-import:.routes",
            "app/server.py:deferred-import:app.db",
            "app/server.py:deferred-import:app.db",
            "app/server.py:deferred-import:json",
            "app/server.py:deferred-import:yaml",
        ]
    );
    // Keyed by module, never by line: the line is for navigation only.
    let billing = all.iter().find(|f| f.key == ".billing").unwrap();
    assert_eq!((billing.line, billing.severity), (4, Severity::Low));
    assert!(billing.message.starts_with(".billing is imported inside a function"));
}

#[test]
fn module_level_imports_pass_even_indented_under_try_if_or_class() {
    let py = [
        "import os",
        "try:",
        "    import ujson as json",
        "except ImportError:",
        "    import json",
        "if os.name == 'nt':",
        "    import winreg",
        "class Config:",
        "    import enum",
        "def f():",
        "    return os.getcwd()",
    ]
    .join("\n");
    assert!(found(json!({}), &[("app/config.py", &py)]).is_empty());
}

#[test]
fn type_checking_blocks_and_main_guards_pass_but_their_else_does_not() {
    let py = [
        "from typing import TYPE_CHECKING",
        "if TYPE_CHECKING:",
        "    from .models import User",
        "def f():",
        "    if typing.TYPE_CHECKING:",
        "        from .a import A",
        "    else:",
        "        from .b import B",
        "    if not TYPE_CHECKING:",
        "        from .c import C",
        "if __name__ == '__main__':",
        "    def main():",
        "        import argparse",
        "    main()",
        "def g():",
        "    if \"__main__\" == __name__:",
        "        import sys",
    ]
    .join("\n");
    assert_eq!(
        found(json!({}), &[("app/cli.py", &py)]),
        ["app/cli.py:deferred-import:.b", "app/cli.py:deferred-import:.c"]
    );
}

#[test]
fn test_files_are_not_read() {
    let py = "def test_lazy():\n    import app.server\n    assert app.server\n";
    assert!(found(json!({}), &[("tests/test_server.py", py)]).is_empty());
    assert_eq!(found(json!({}), &[("app/lazy.py", py)]), ["app/lazy.py:deferred-import:app.server"]);
}

#[test]
fn a_language_without_the_capability_is_skipped() {
    // A bundler's code-splitting `import()` is lazy by design: not counted.
    let ts = "export const Page = lazy(() => import('./page'));\nfunction f() { return require('./g'); }\n";
    assert!(found(json!({}), &[("src/routes.ts", ts)]).is_empty());
}

#[test]
fn an_allowed_module_and_its_submodules_pass_and_nothing_else_does() {
    let py = "def plot():\n    import torch.nn\n    import torchvision\n    from . import heavy\n    import matplotlib.pyplot as plt\n";
    let allow = json!({ "allow": [
        { "module": "torch", "because": "a GPU stack is optional" },
        { "module": ".heavy", "because": "loads a model at import" },
        { "module": "matplotlib", "because": "plots only on request" },
    ]});
    assert_eq!(found(allow, &[("app/plot.py", py)]), ["app/plot.py:deferred-import:torchvision"]);
}

#[test]
fn allow_needs_a_module_and_a_reason_and_refuses_what_it_does_not_know() {
    let check = |v: Value| DeferredImports.validate(v.as_object().unwrap());
    assert_eq!(check(json!({ "allow": [{ "module": "torch", "because": "optional" }] })), Ok(()));
    assert_eq!(check(json!({})), Ok(()));
    assert_eq!(check(json!({ "allow": [{ "module": "torch" }] })), Err("allow[0].because: is required".into()));
    assert_eq!(
        check(json!({ "allow": [{ "module": " ", "because": "" }] })),
        Err("allow[0].module: must not be empty\nallow[0].because: must not be empty".into())
    );
    assert_eq!(
        check(json!({ "allow": [{ "module": "a", "because": "b", "why": "c" }] })),
        Err("allow[0].why: unknown setting".into())
    );
    assert_eq!(check(json!({ "allow": ["torch"] })), Err("allow[0]: must be an object".into()));
    assert_eq!(check(json!({ "allow": {} })), Err("allow: must be an array".into()));
    assert_eq!(check(json!({ "alow": [] })), Err("alow: unknown setting".into()));
    assert_eq!(
        check(json!({ "allow": [{ "module": 1, "because": "b" }] })),
        Err("allow[0].module: must be a string".into())
    );
}
