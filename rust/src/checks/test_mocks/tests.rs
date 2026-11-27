use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn found(files: &[(&str, &str)]) -> Vec<String> {
    keys(&findings(&TestMocks, json!({}), files))
}

#[test]
fn vitest_and_jest_mocking_the_subject_fail() {
    let vi = [
        r#"import { placeOrder } from "../src/orders";"#,
        r#"vi.mock("../src/orders.js");"#,
        r#"it("places", () => { expect(placeOrder(1)).toBe(2); });"#,
    ]
    .join("\n");
    let jest = [
        r#"const orders = require("./orders");"#,
        r#"jest.mock("./orders");"#,
        r#"test("places", () => { expect(orders.placeOrder(1)).toBe(2); });"#,
    ]
    .join("\n");
    let spied = [
        r#"import * as orders from "./orders";"#,
        r#"it("places", () => { vi.spyOn(orders, "placeOrder").mockReturnValue(2); expect(orders.placeOrder(1)).toBe(2); });"#,
    ]
    .join("\n");
    assert_eq!(
        found(&[("test/orders.test.ts", &vi), ("test/orders.spec.js", &jest), ("__tests__/orders.ts", &spied)]),
        [
            "__tests__/orders.ts:subject:orders.placeOrder",
            "test/orders.spec.js:subject:./orders",
            "test/orders.test.ts:subject:../src/orders.js"
        ]
    );
}

#[test]
fn python_patch_magicmock_and_monkeypatch_on_the_subject_fail() {
    let py = [
        "from unittest.mock import patch, MagicMock",
        "from app.orders import place_order, Orders",
        "import app.orders as orders",
        "",
        "@patch(\"app.orders.place_order\")",
        "def test_patched(m):",
        "    assert place_order(1) == 2",
        "",
        "def test_object(monkeypatch):",
        "    monkeypatch.setattr(orders, \"total\", MagicMock(return_value=3))",
        "    assert orders.total([1]) == 3",
        "",
        "def test_string(monkeypatch):",
        "    monkeypatch.setattr(\"app.orders.place_order\", lambda x: 2)",
        "    assert place_order(1) == 2",
        "",
        "def test_class():",
        "    with patch.object(Orders, \"convert\"):",
        "        assert Orders().convert(1) is not None",
    ]
    .join("\n");
    assert_eq!(
        found(&[("tests/test_orders.py", &py)]),
        [
            "tests/test_orders.py:subject:Orders.convert",
            "tests/test_orders.py:subject:app.orders.place_order",
            "tests/test_orders.py:subject:orders.total"
        ]
    );
}

#[test]
fn mocking_an_http_client_or_a_database_to_test_domain_code_passes() {
    let ts = [
        r#"import axios from "axios";"#,
        r#"import { placeOrder } from "../src/orders";"#,
        r#"vi.mock("axios");"#,
        r#"vi.mock("../src/db");"#,
        r#"it("places", async () => { axios.post.mockResolvedValue({ data: 1 }); expect(await placeOrder(1)).toEqual({ id: 1 }); });"#,
    ]
    .join("\n");
    // Patched where it is used: `charge` in the subject is a collaborator, not what is tested.
    let py = [
        "from unittest.mock import patch",
        "from app.orders import place_order",
        "import app.orders as orders",
        "",
        "@patch(\"app.orders.requests.post\")",
        "@patch(\"app.orders.charge\")",
        "def test_places(charge, post, monkeypatch):",
        "    monkeypatch.setattr(orders, \"db\", FakeDb())",
        "    monkeypatch.setenv(\"REGION\", \"eu\")",
        "    assert place_order(1) == {\"id\": 1}",
        "",
        "def test_update(client):",
        "    assert client.patch(\"/orders/1\").status_code == 200",
    ]
    .join("\n");
    assert_eq!(found(&[("test/orders.test.ts", &ts), ("tests/test_orders.py", &py)]), Vec::<String>::new());
}

#[test]
fn a_test_named_after_nothing_it_imports_has_no_subject() {
    let ts = "import { placeOrder } from './orders';\nvi.mock('./orders');\nit('a', () => { expect(placeOrder()).toBe(1); });\n";
    assert_eq!(found(&[("checkout.test.ts", ts)]), Vec::<String>::new());
}

#[test]
fn a_test_whose_only_assertions_are_on_mocks_is_low() {
    let ts = [
        r#"import { notify } from "./notify";"#,
        r#"it("calls", () => { const send = vi.fn(); notify(send); expect(send).toHaveBeenCalledWith("hi"); });"#,
        r#"it("also checks the result", () => { const send = vi.fn(); expect(notify(send)).toBe(true); expect(send).toHaveBeenCalled(); });"#,
        r#"it("counts", () => { const send = vi.fn(); notify(send); expect(send.mock.calls.length).toBe(1); });"#,
    ]
    .join("\n");
    let py = [
        "from unittest.mock import MagicMock",
        "def test_wiring():",
        "    m = MagicMock()",
        "    notify(m)",
        "    m.send.assert_called_once_with(\"hi\")",
        "    assert m.send.call_count == 1",
        "",
        "def test_result():",
        "    m = MagicMock()",
        "    assert notify(m) is True",
        "    m.send.assert_called_once()",
    ]
    .join("\n");
    let all = findings(&TestMocks, json!({}), &[("notify.test.ts", &ts), ("test_notify.py", &py)]);
    assert_eq!(
        keys(&all),
        [
            "notify.test.ts:only-mocks:calls",
            "notify.test.ts:only-mocks:counts",
            "test_notify.py:only-mocks:test_wiring"
        ]
    );
    assert!(all.iter().all(|f| f.severity == Severity::Low));
}

#[test]
fn a_file_over_its_mocks_per_test_is_reported_once() {
    let py = [
        "from unittest.mock import patch, MagicMock",
        "@patch(\"app.a.x\")",
        "@patch(\"app.a.y\")",
        "def test_one(x, y):",
        "    a, b = MagicMock(), MagicMock()",
        "    assert run(a, b) == 1",
        "",
        "def test_two():",
        "    assert run(1, 2) == 3",
    ]
    .join("\n");
    // Four mocks for two tests: within the default of three a test, over a limit of one.
    assert_eq!(found(&[("test_run.py", &py)]), Vec::<String>::new());
    let tight = findings(&TestMocks, json!({ "maxPerTest": 1 }), &[("test_run.py", &py)]);
    assert_eq!(keys(&tight), ["test_run.py:density:density"]);
    assert_eq!(tight.first().map(|f| f.line), Some(2));
}

#[test]
fn a_language_without_mocks_is_skipped() {
    // Rust's and Julia's tests do not mock by call; Bash has no tests at all.
    let rs = "#[test]\nfn t() { let m = mock(); m.assert_called(); }\n";
    let jl = "using Test\n@testset \"a\" begin\n  @test f() == 1\nend\n";
    assert!(crate::lang::pack_of("a.rs").and_then(|p| p.caps.testing).is_some_and(|t| t.mocks.is_none()));
    assert_eq!(found(&[("tests/a_test.rs", rs), ("test/a_test.jl", jl)]), Vec::<String>::new());
}

#[test]
fn settings_are_checked() {
    let bad = |v: serde_json::Value| TestMocks.validate(v.as_object().unwrap_or(&serde_json::Map::new())).is_err();
    assert!(bad(json!({ "maxPerTest": 0 })));
    assert!(bad(json!({ "maxPerTst": 2 })));
    assert!(bad(json!({ "assertions": ["("] })));
    assert!(!bad(json!({ "maxPerTest": 2, "assertions": ["expectSnapshot"] })));
}

#[test]
fn a_configured_helper_is_an_assertion_on_the_result() {
    let ts = "it('a', () => { const f = vi.fn(); expectSnapshot(run(f)); expect(f).toHaveBeenCalled(); });\n";
    assert_eq!(found(&[("a.test.ts", ts)]), ["a.test.ts:only-mocks:a"]);
    let with = findings(&TestMocks, json!({ "assertions": ["expectSnapshot"] }), &[("a.test.ts", ts)]);
    assert_eq!(keys(&with), Vec::<String>::new());
}

#[test]
fn a_test_files_stem_drops_its_test_marks() {
    for (path, want) in [
        ("src/orders.test.ts", "orders"),
        ("tests/test_orders.py", "orders"),
        ("orders_test.py", "orders"),
        ("__tests__/orders.tsx", "orders"),
        ("orders_tests.py", "orders"),
    ] {
        assert_eq!(stem(path), want, "{path}");
    }
}

// #134: what the pilots reported, each beside the violation it is nearest.

#[test]
fn stubbing_a_setting_or_the_clock_while_testing_other_logic_passes() {
    // The cap is stubbed for `place`; another test calls the real cap. The
    // clock is the module's `time`, not the `p.time` the test calls.
    let py = [
        "from app import orders",
        "",
        "def test_over_the_cap(monkeypatch):",
        "    monkeypatch.setattr(orders, \"cap\", lambda: 1)",
        "    monkeypatch.setattr(orders, \"now\", lambda: 0)",
        "    assert orders.place([1, 2]) is None",
        "",
        "def test_the_cap():",
        "    assert orders.cap() == 5",
    ]
    .join("\n");
    let clock = [
        "from types import SimpleNamespace",
        "from app import timing",
        "",
        "def test_phases(monkeypatch):",
        "    monkeypatch.setattr(timing, \"time\", SimpleNamespace(perf_counter=lambda: 0))",
        "    p = timing.Phases()",
        "    with p.time(\"rows\"):",
        "        pass",
        "    assert p.total() == 0",
    ]
    .join("\n");
    assert_eq!(found(&[("tests/test_orders.py", &py), ("tests/test_timing.py", &clock)]), Vec::<String>::new());
    // The same stub, and the test asserts on the stub: it tests nothing.
    let own = "from app import orders\n\ndef test_cap(monkeypatch):\n    monkeypatch.setattr(orders, \"cap\", lambda: 1)\n    assert orders.cap() == 1\n";
    assert_eq!(found(&[("tests/test_orders.py", own)]), ["tests/test_orders.py:subject:orders.cap"]);
}

#[test]
fn a_function_called_before_it_is_mocked_or_after_it_is_put_back_is_the_real_one() {
    let py = [
        "from app import orders",
        "",
        "def test_versions(monkeypatch):",
        "    assert orders.versions(None) == (None, None)",
        "    monkeypatch.setattr(orders, \"versions\", lambda r: (1, 2))",
        "    assert orders.explain(\"r\") == {\"ok\": True}",
        "",
        "def test_dispatch(monkeypatch):",
        "    monkeypatch.setattr(\"app.orders.place\", lambda *a: {})",
        "    assert tools.call(\"place\") == {}",
        "    monkeypatch.undo()",
        "    assert orders.place(1) == 2",
    ]
    .join("\n");
    assert_eq!(found(&[("tests/test_orders.py", &py)]), Vec::<String>::new());
    let kept = py.replace("    monkeypatch.undo()\n", "");
    assert_eq!(found(&[("tests/test_orders.py", &kept)]), ["tests/test_orders.py:subject:app.orders.place"]);
}

#[test]
fn a_spy_that_calls_through_to_the_real_function_passes() {
    let py = [
        "from unittest.mock import patch",
        "from app import orders",
        "",
        "def test_kept(monkeypatch):",
        "    seen = []",
        "    real = orders.place",
        "    monkeypatch.setattr(orders, \"place\", lambda x: seen.append(x) or real(x))",
        "    assert orders.place(1) == 2 and seen == [1]",
        "",
        "def test_kept_in_a_wrapper(monkeypatch):",
        "    real_total, real_place = orders.total, orders.place",
        "    def spying(x):",
        "        return real_place(x)",
        "    monkeypatch.setattr(orders, \"place\", spying)",
        "    assert orders.place(1) == 2",
        "",
        "def test_wrapped():",
        "    with patch.object(orders, \"place\", wraps=orders.place) as m:",
        "        assert orders.place(1) == 2",
        "        m.assert_called_once()",
    ]
    .join("\n");
    let ts = [
        r#"import * as orders from "./orders";"#,
        r#"it("watches", () => { const spy = vi.spyOn(orders, "place"); expect(orders.place(1)).toBe(2); expect(spy).toHaveBeenCalled(); });"#,
        r#"it("watches too", () => { jest.spyOn(orders, "total"); expect(orders.total([1])).toBe(1); });"#,
    ]
    .join("\n");
    assert_eq!(found(&[("tests/test_orders.py", &py), ("test/orders.test.ts", &ts)]), Vec::<String>::new());
    // A spy told to stand in, chained or later, replaces what it watched.
    let stands_in = [
        r#"import * as orders from "./orders";"#,
        r#"it("a", () => { const spy = vi.spyOn(orders, "place"); spy.mockReturnValue(2); expect(orders.place(1)).toBe(2); });"#,
        r#"it("b", () => { jest.spyOn(orders, "total").mockImplementation(() => 1); expect(orders.total([1])).toBe(1); });"#,
    ]
    .join("\n");
    assert_eq!(
        found(&[("test/orders.test.ts", &stands_in)]),
        ["test/orders.test.ts:subject:orders.place", "test/orders.test.ts:subject:orders.total"]
    );
}

#[test]
fn a_fixtures_mock_reaches_the_tests_that_use_it() {
    let py = [
        "import pytest",
        "from app import orders",
        "",
        "@pytest.fixture",
        "def lookup(monkeypatch):",
        "    monkeypatch.setattr(orders, \"lookup\", lambda name: name)",
        "",
        "def test_declines(lookup):",
        "    assert orders.decline(\"Ops\") is True",
        "",
        "def test_the_real_lookup():",
        "    assert orders.lookup(\"Ops\") is None",
    ]
    .join("\n");
    assert_eq!(found(&[("tests/test_orders.py", &py)]), Vec::<String>::new());
    let used = py.replace("def test_the_real_lookup():", "def test_the_real_lookup(lookup):");
    assert_eq!(found(&[("tests/test_orders.py", &used)]), ["tests/test_orders.py:subject:orders.lookup"]);
}
