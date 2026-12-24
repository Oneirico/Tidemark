use std::path::{Path, PathBuf};

use super::*;
use crate::checks::finding::Scope;

fn findings(files: &[(&str, &str)], settings: serde_json::Value) -> Vec<Finding> {
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            let is_test = rel.starts_with("test/") || rel.starts_with("tests/");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx::new(Path::new("."), &sources);
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(SingleImplementation.validate(&settings), Ok(()));
    SingleImplementation
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

/// `file:line:rule:key`, sorted.
fn keys(files: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = findings(files, serde_json::json!({}))
        .iter()
        .map(|f| format!("{}:{}:{}:{}", f.file, f.line, f.rule, f.key))
        .collect();
    out.sort();
    out
}

const STORE: &str = "export interface Store { get(id: string): string }\n";
const PG: &str =
    "import { Store } from './store';\nexport class PgStore implements Store { get(id: string) { return id; } }\n";

#[test]
fn an_interface_one_class_implements_is_reported_at_the_interface() {
    let found = keys(&[("src/store.ts", STORE), ("src/pg.ts", PG)]);
    assert_eq!(found, ["src/store.ts:1:one-implementation:Store"]);
}

#[test]
fn a_test_double_is_a_second_implementation() {
    let object = "import { Store } from '../src/store';\nconst fake: Store = { get: (id) => id };\n";
    assert!(keys(&[("src/store.ts", STORE), ("src/pg.ts", PG), ("test/store.test.ts", object)]).is_empty());
    let class =
        "import type * as s from '../src/store';\nclass Fake implements s.Store { get(id: string) { return ''; } }\n";
    assert!(keys(&[("src/store.ts", STORE), ("src/pg.ts", PG), ("test/fake.ts", class)]).is_empty());
    let satisfied = "export const memory = { get: (id: string) => id } satisfies Store;\n";
    assert!(keys(&[("src/store.ts", STORE), ("src/pg.ts", PG), ("src/memory.ts", satisfied)]).is_empty());
}

#[test]
fn an_interface_nothing_implements_is_a_shape_and_one_extended_is_in_use() {
    assert!(keys(&[("src/user.ts", "export interface User { id: string }\n")]).is_empty());
    let extended = "interface Named extends Store { name: string }\n";
    assert!(keys(&[("src/store.ts", STORE), ("src/pg.ts", PG), ("src/named.ts", extended)]).is_empty());
}

#[test]
fn factories_returning_an_object_typed_as_the_interface_are_implementations() {
    let keys_ = "export interface Keys { wrap(d: string): string }\n";
    let local = "export function local(): Keys {\n  return { wrap: (d) => d };\n}\n";
    let router = "export const router = (k: Keys): Keys => ({ wrap: (d) => k.wrap(d) });\n";
    let vault = "export function vault(o): Keys {\n  if (!o) { return { wrap: (d) => '' }; }\n  return { wrap: (d) => o.seal(d) };\n}\n";
    let files = [("src/keys.ts", keys_), ("src/local.ts", local), ("src/router.ts", router), ("src/vault.ts", vault)];
    assert!(keys(&files).is_empty());
    let class = ("src/pg.ts", "export class Pg implements Keys { wrap(d: string) { return d; } }\n");
    assert!(keys(&[files[0], files[1], class]).is_empty());
    // One that hands back what it was given makes nothing: the class is still alone.
    let passes = ("src/pass.ts", "export function pass(k: Keys): Keys {\n  return k;\n}\n");
    let nested = (
        "src/nest.ts",
        "export function nest(): Keys {\n  const f = () => { return { wrap: 1 }; };\n  return f();\n}\n",
    );
    assert_eq!(keys(&[files[0], class, passes, nested]), ["src/keys.ts:1:one-implementation:Keys"]);
}

#[test]
fn an_object_alone_is_its_own_type_and_a_class_alone_is_a_seam() {
    let typed = ("src/clock.ts", "export const system: Store = { get: (id) => id };\n");
    let made = ("src/make.ts", "export function createStore(): Store {\n  return { get: (id) => id };\n}\n");
    let satisfied = ("src/memory.ts", "export const memory = { get: (id: string) => id } satisfies Store;\n");
    for one in [typed, made, satisfied] {
        assert!(keys(&[("src/store.ts", STORE), one]).is_empty(), "{}", one.0);
    }
    assert_eq!(keys(&[("src/store.ts", STORE), ("src/pg.ts", PG)]), ["src/store.ts:1:one-implementation:Store"]);
}

#[test]
fn a_data_shape_is_no_seam_and_behaviour_makes_one() {
    let shapes = "export interface Tenant { id: string; name?: string }\nexport interface Section { title: string; items: string[] }\n";
    let users = "class Row implements Tenant { id = '' }\ninterface TenantDetail extends Tenant { plan: string }\nconst work: Section = { title: 'w', items: [] };\n";
    assert!(keys(&[("src/types.ts", shapes), ("src/use.ts", users)]).is_empty());
    let property = "export interface Clock { now: () => number }\nexport interface Ctor { new (a: string): object }\n";
    let classes = "class Wall implements Clock { now = () => 1 }\nclass Made implements Ctor {}\n";
    let found = keys(&[("src/clock.ts", property), ("src/wall.ts", classes)]);
    assert_eq!(found, ["src/clock.ts:1:one-implementation:Clock", "src/clock.ts:2:one-implementation:Ctor"]);
}

#[test]
fn an_abstract_class_with_one_subclass_is_reported_and_with_two_is_not() {
    let base = ("src/shape.ts", "export abstract class Shape { abstract area(): number }\n");
    let circle = ("src/circle.ts", "class Circle extends Shape { area() { return 1; } }\n");
    let square = ("src/square.ts", "class Square extends Shape<number> { area() { return 2; } }\n");
    assert_eq!(keys(&[base, circle]), ["src/shape.ts:1:one-implementation:Shape"]);
    assert!(keys(&[base, circle, square]).is_empty());
}

#[test]
fn an_abstraction_declared_twice_or_only_in_a_test_is_not_counted() {
    let again = ("lib/store.ts", STORE);
    assert!(keys(&[("src/store.ts", STORE), again, ("src/pg.ts", PG)]).is_empty());
    assert!(keys(&[("test/store.ts", STORE), ("src/pg.ts", PG)]).is_empty());
}

#[test]
fn a_python_abc_with_one_subclass_is_reported_and_a_protocol_is_not() {
    let base = "from abc import ABC, abstractmethod\nclass Repo(ABC):\n    @abstractmethod\n    def get(self): ...\n";
    let meta = "import abc\nclass Port(metaclass=abc.ABCMeta):\n    pass\n";
    let one = "from pkg.repo import Repo\nfrom pkg.port import Port\nclass Sql(Repo):\n    pass\nclass Tcp(mod.Port):\n    pass\n";
    let found = keys(&[("pkg/repo.py", base), ("pkg/port.py", meta), ("pkg/sql.py", one)]);
    assert_eq!(found, ["pkg/port.py:2:one-implementation:Port", "pkg/repo.py:2:one-implementation:Repo"]);
    let double = "from pkg.repo import Repo\nclass FakeRepo(Repo):\n    pass\n";
    let with_double = [("pkg/repo.py", base), ("pkg/sql.py", one), ("tests/test_repo.py", double)];
    assert!(keys(&with_double).iter().all(|k| !k.contains("Repo")));
    let protocol = "from typing import Protocol\nclass Reader(Protocol):\n    def read(self): ...\n";
    assert!(keys(&[("pkg/reader.py", protocol), ("pkg/file.py", "class File(Reader):\n    pass\n")]).is_empty());
}

#[test]
fn a_rust_trait_with_one_impl_is_reported_and_a_blanket_or_second_impl_is_not() {
    let trait_ = ("src/store.rs", "pub trait Store {\n    fn get(&self) -> u8;\n}\n");
    let one = ("src/pg.rs", "impl crate::store::Store for Pg {\n    fn get(&self) -> u8 { 1 }\n}\n");
    assert_eq!(keys(&[trait_, one]), ["src/store.rs:1:one-implementation:Store"]);
    let blanket = ("src/all.rs", "impl<T: Copy> Store for T {\n    fn get(&self) -> u8 { 0 }\n}\n");
    assert!(keys(&[trait_, blanket]).is_empty());
    let double = ("src/tests.rs", "struct Fake;\nimpl Store for Fake {\n    fn get(&self) -> u8 { 0 }\n}\n");
    assert!(keys(&[trait_, one, double]).is_empty());
}

#[test]
fn a_julia_abstract_type_with_one_subtype_is_reported() {
    let base = ("src/Shapes.jl", "abstract type Shape end\nstruct Circle <: Shape\n    r::Float64\nend\n");
    assert_eq!(keys(&[base]), ["src/Shapes.jl:1:one-implementation:Shape"]);
    let second = ("src/Square.jl", "mutable struct Square{T} <: Shapes.Shape\n    s::T\nend\n");
    assert!(keys(&[base, second]).is_empty());
}

const LOAD: &str = "import { fetchUser } from './api';\nexport function load(id) {\n  return fetchUser(id);\n}\n";

#[test]
fn a_wrapper_with_one_caller_across_files_is_reported() {
    let page = ("src/page.ts", "import { load } from './load';\nexport const view = (id) => render(load(id));\n");
    assert_eq!(keys(&[("src/load.ts", LOAD), page]), ["src/load.ts:2:one-caller:load"]);
    let arrow = ("src/user.ts", "export const user = (id) => api.fetchUser(id);\n");
    let caller = ("src/main.ts", "import { user } from './user';\nuser(1);\n");
    assert_eq!(keys(&[arrow, caller]), ["src/user.ts:1:one-caller:user"]);
}

#[test]
fn a_wrapper_called_twice_passed_along_or_doing_more_is_not() {
    let twice = ("src/page.ts", "load(1);\nload(2);\n");
    assert!(keys(&[("src/load.ts", LOAD), twice]).is_empty());
    let tested = ("test/load.test.ts", "import { load } from '../src/load';\nload(3);\n");
    assert!(keys(&[("src/load.ts", LOAD), ("src/page.ts", "load(1);\n"), tested]).is_empty());
    let handed = ("src/page.ts", "load(1);\nids.map(load);\n");
    assert!(keys(&[("src/load.ts", LOAD), handed]).is_empty());
    let more = ("src/more.ts", "export function load(id) {\n  log(id);\n  return fetchUser(id);\n}\n");
    assert!(keys(&[more, ("src/page.ts", "load(1);\n")]).is_empty());
    let chain = (
        "src/chain.ts",
        "export function names(xs) {\n  return xs.map(name).join(', ');\n}\nexport const wrapped = (id) => api.get(key(id));\n",
    );
    assert!(keys(&[chain, ("src/page.ts", "names(a);\nwrapped(1);\n")]).is_empty());
    let named = ("src/gh.ts", "export const mint = (call, id) => call(\"POST\", `/apps/${id}/tokens`);\n");
    assert!(keys(&[named, ("src/page.ts", "mint(f, 1);\n")]).is_empty());
    let unused = ("src/load.ts", LOAD);
    assert!(keys(&[unused]).is_empty());
}

#[test]
fn a_question_about_the_modules_own_value_is_no_wrapper() {
    let held = "const KINDS = ['a', 'b'];\nexport const isKind = (k) => KINDS.includes(k);\nconst isAsset = (p) => /\\.js$/.test(p);\n";
    let callers = "isKind(1);\nisAsset('x');\n";
    assert!(keys(&[("src/kinds.ts", held), ("src/page.ts", callers)]).is_empty());
    // A receiver the module does not bind is still a pass-through.
    let foreign = ("src/user.ts", "import * as api from './api';\nexport const user = (id) => api.fetchUser(id);\n");
    assert_eq!(keys(&[foreign, ("src/main.ts", "user(1);\n")]), ["src/user.ts:2:one-caller:user"]);
}

#[test]
fn a_default_a_reshaped_argument_a_directive_or_a_guard_is_work() {
    let page = ("src/page.ts", "list(1);\nreads(1, 2);\nguard(3);\n");
    let default = ("src/list.ts", "export function list(w, api = client()) {\n  return api.list(w);\n}\n");
    let reshaped = ("src/reads.ts", "export const reads = (subject, page) => allowance({ subject, page });\n");
    let guard = ("src/guard.ts", "export const guard = (v: unknown): v is Kind => known(v);\n");
    assert!(keys(&[default, reshaped, guard, page]).is_empty());
    let server = "\"use server\";\nexport async function finish(rows) {\n  return done(rows);\n}\n";
    let strict = "'use strict';\nexport async function finish(rows) {\n  return done(rows);\n}\n";
    let caller = ("src/runner.ts", "finish(rows);\n");
    assert!(keys(&[("src/actions.ts", server), caller]).is_empty());
    assert_eq!(keys(&[("src/actions.ts", strict), caller]), ["src/actions.ts:2:one-caller:finish"]);
}

#[test]
fn methods_nested_functions_decorators_and_attributes_are_not_wrappers() {
    let method = ("src/repo.ts", "class Repo {\n  get(id) { return this.db.get(id); }\n}\nnew Repo().get(1);\n");
    assert!(keys(&[method]).is_empty());
    let py = "import functools\n@functools.cache\ndef cached(x):\n    return compute(x)\ndef outer():\n    def inner():\n        return go()\n    return inner()\ncached(1)\n";
    assert_eq!(keys(&[("pkg/m.py", py)]), Vec::<String>::new());
    let rs = "#[inline]\nfn fast(a: u8) -> u8 {\n    slow(a)\n}\nfn plain(a: u8) -> u8 {\n    return x::slow(a);\n}\nfn main() {\n    fast(1);\n    plain(2);\n}\n";
    assert_eq!(keys(&[("src/main.rs", rs)]), ["src/main.rs:5:one-caller:plain"]);
    let jl = "function wrap(a)\n    Base.go(a)\nend\nshort(a) = go(a)\nwrap(1)\nshort(2)\n";
    assert_eq!(keys(&[("src/W.jl", jl)]), ["src/W.jl:1:one-caller:wrap", "src/W.jl:4:one-caller:short"]);
}

#[test]
fn a_language_without_the_capability_is_skipped() {
    assert!(crate::lang::BASH.caps.seams.is_none());
    let sh = "wrap() {\n  run \"$@\"\n}\nwrap 1\n";
    assert!(keys(&[("bin/a.sh", sh)]).is_empty());
}

#[test]
fn findings_are_report_only_until_the_count_passes_the_ceiling() {
    let files = [("src/store.ts", STORE), ("src/pg.ts", PG)];
    assert!(findings(&files, serde_json::json!({})).iter().all(|f| f.advisory));
    assert!(findings(&files, serde_json::json!({"ceiling": 1})).iter().all(|f| f.advisory));
    let over = findings(&files, serde_json::json!({"ceiling": 0}));
    assert!(!over.is_empty() && over.iter().all(|f| !f.advisory));
}

#[test]
fn an_advisory_finding_is_never_new() {
    let mut f = Finding::new(ID, "one-caller", Severity::Low, "a.ts", 1, "load", "m");
    f.baseline = Some(crate::checks::finding::BaselineState::New);
    assert!(f.is_new());
    f.advisory = true;
    assert!(!f.is_new());
}

#[test]
fn settings_are_checked() {
    assert!(SingleImplementation.validate(serde_json::json!({"ceiling": -1}).as_object().unwrap()).is_err());
    assert!(SingleImplementation.validate(serde_json::json!({"ceiling": "3"}).as_object().unwrap()).is_err());
    assert!(SingleImplementation.validate(serde_json::json!({"limit": 3}).as_object().unwrap()).is_err());
}

#[test]
fn a_wrapper_a_components_markup_calls_too_has_more_than_one_caller() {
    let page = |markup: &str| {
        format!("<script>\nconst shown = (id) => find(id);\nconst first = [shown(a), 1];\n</script>\n{markup}")
    };
    for markup in ["<p>{shown(b)}</p>", "<p on:click={shown} />"] {
        assert!(keys(&[("src/A.svelte", &page(markup))]).is_empty(), "{markup}");
    }
    let one = ["src/A.svelte:2:one-caller:shown"];
    for markup in ["<p>{first}</p>", "<p>{unshown} {shown_at} {$shown}</p>"] {
        assert_eq!(keys(&[("src/A.svelte", &page(markup))]), one, "{markup}");
    }
}
