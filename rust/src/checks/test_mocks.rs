//! `test-mocks` (#84). A test that mocks what it tests passes whatever the
//! code does; one whose only assertions are about its mocks checks the
//! wiring, not the result. Developers mock infrastructure — a database, a web
//! service — and avoid mocking domain code (Spadini et al.), so the target
//! matters more than the count:
//!
//!   subject     a mock of the module the test is named after, or of a name
//!               the test takes from it and calls — medium;
//!   only-mocks  a test whose every assertion is about a mock
//!               (`toHaveBeenCalledWith`, `assert_called_once_with`) — low;
//!   density     more mocks in a file than `maxPerTest` a test — low, and
//!               ratcheted like every finding: a file that is over stays in the
//!               baseline, a new one fails.
//!
//! The subject is read from the file's name and imports: `orders.test.ts`
//! and `test_orders.py` test the module they import whose path ends in
//! `orders`. A test named after nothing it imports has no subject, and is
//! judged on its assertions and its count alone. A mock's target is resolved
//! as the `modules` capability resolves an import, so `vi.mock("../orders")`
//! and `import … from "../orders.js"` name the same module.
//!
//! A member of the subject is mocked as the subject only where the test the
//! mock is in force for calls it, through the same object (#134): stubbing
//! `orders.now` while the test calls `orders.place` stubs the clock, and a spy
//! that calls through to the real `orders.place` watches it (`reach`).
use std::collections::HashSet;

use regex::Regex;
use tree_sitter::{Node, Tree};

use super::context::{Ctx, SourceFile};
use super::fields::{integer, list};
use super::finding::{Finding, Severity};
use super::test_assertions::{self, Asserted, asserted};
use super::{Check, Output};
use crate::lang::functions::{ANONYMOUS, functions_of};
use crate::lang::modules::Modules;
use crate::lang::testing::{Mocks, tests_of};
use crate::lang::{Span, captures, text_of};
use reach::{Call, Layout, Mocked, Reach, calls_through, head, last, reach};

pub struct TestMocks;

const ID: &str = "test-mocks";
/// How many mocks a test may average before its file is reported.
const PER_TEST: (&str, u64) = ("maxPerTest", 3);

impl Check for TestMocks {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Tests exercise the code, not its mocks"
    }
    fn description(&self) -> &'static str {
        "Tests that mock their own subject, assert only on mocks, or mock more than a few times a test."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::MOCKS, super::Need::MODULES])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        for (key, value) in settings {
            if key == PER_TEST.0 {
                if !value.as_u64().is_some_and(|n| n >= 1) {
                    return Err(format!("{key}: must be an integer of at least 1"));
                }
            } else if key == test_assertions::SETTING {
                let one = std::iter::once((key.clone(), value.clone()));
                test_assertions::TestAssertions.validate(&one.collect())?;
            } else {
                return Err(format!("{key}: unknown setting"));
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            (PER_TEST.0): integer(1, &format!("Mocks a test file may average per test (default {}).", PER_TEST.1)),
            (test_assertions::SETTING): list("Regular expressions naming helpers that assert on a test's behalf, as test-assertions takes them."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let configured = test_assertions::configured(settings);
        let limit = settings.get(PER_TEST.0).and_then(serde_json::Value::as_u64).unwrap_or(PER_TEST.1);
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| f.is_test) {
            let caps = &file.pack.caps;
            let (Some(testing), Some(modules)) = (caps.testing, caps.modules) else { continue };
            let (Some(mocks), Some(tree)) = (testing.mocks, &file.parsed().tree) else { continue };
            let Ok(callee) = Regex::new(mocks.callee) else { continue };
            let tests: Vec<Span> = tests_of(file.pack, tree, &file.text).iter().map(|t| Span::of(&t.node)).collect();
            let read = Read { file, tree, mocks, modules, string: caps.gates.map(|g| g.string) };
            let helpers: Vec<(String, Span)> = functions_of(file.pack, tree, &file.text)
                .into_iter()
                .filter(|f| f.name != ANONYMOUS && !tests.iter().any(|t| t.start_byte == f.span.start_byte))
                .map(|f| (f.name, f.span))
                .collect();
            let layout = Layout { tests: &tests, helpers: &helpers, text: &file.text };
            let sites = read.sites(&callee, &layout);
            let mut found = read.subject_mocked(&sites);
            if let Some(asserts) = testing.asserts {
                found.extend(read.only_mocks(asserted(file, tree, asserts, &configured, &HashSet::new())));
            }
            found.extend(read.density(&sites, tests.len(), limit));
            out.extend(found.into_iter().map(Output::Finding));
        }
        out
    }
}

/// What a mock call replaces.
enum Target {
    /// A stand-in made from nothing: `vi.fn()`, `MagicMock()`.
    Made,
    /// A module, or a module's member, named by a string.
    Named(String),
    /// A member of an object: `vi.spyOn(orders, "place")`, `patch.object(Orders, "place")`.
    Member { object: String, name: String },
}

struct Site {
    line: u32,
    target: Target,
    callee: String,
    /// The mock call's bytes, and where it is in force.
    call: (usize, usize),
    reach: Reach,
    /// Where its arguments after the target begin, and the arguments, whitespace removed.
    rest: usize,
    args: String,
}

/// One file's calls: its mocks, and everything else it calls.
struct Sites {
    mocks: Vec<Site>,
    calls: Vec<Call>,
}

/// What the test file is named after, as it imports it.
#[derive(Default)]
struct Subject {
    /// The module, resolved as `modules` resolves an import.
    modules: HashSet<String>,
    /// Local names bound to the module, or to a name taken from it.
    holders: HashSet<String>,
    /// The names taken from it.
    names: HashSet<String>,
}

struct Read<'a, 't> {
    file: &'a SourceFile,
    tree: &'t Tree,
    mocks: &'static Mocks,
    modules: &'static Modules,
    /// Reads a string target. A language without one (Go) names no target:
    /// its mocks are values the test makes, never patches by name.
    string: Option<fn(Node, &str) -> Option<String>>,
}

impl Read<'_, '_> {
    fn sites(&self, callee: &Regex, layout: &Layout) -> Sites {
        let text = &self.file.text;
        let mut out = Sites { mocks: Vec::new(), calls: Vec::new() };
        let mut found = Vec::new();
        for m in captures(self.file.pack, &self.file.rel, self.tree, text, self.mocks.calls) {
            let (Some(head), Some(args)) = (m.get("callee"), m.get("args")) else { continue };
            let name: String = text_of(&head, text).split_whitespace().collect();
            if !callee.is_match(&name) {
                out.calls.push(Call { start: head.start_byte(), callee: name });
                continue;
            }
            let line = u32::try_from(head.start_position().row.saturating_add(1)).unwrap_or(u32::MAX);
            found.push((line, name, args));
        }
        // A mock's reach ends where the test puts it back: every call is needed first.
        let Ok(restores) = Regex::new(self.mocks.restores) else { return out };
        for (line, name, args) in found {
            let call = args.parent().unwrap_or(args);
            let (target, rest) = self.target(&args);
            out.mocks.push(Site {
                line,
                target,
                callee: name,
                call: (call.start_byte(), call.end_byte()),
                reach: reach(call, &out.calls, &restores, layout),
                rest,
                args: text_of(&args, text).split_whitespace().collect(),
            });
        }
        out
    }

    /// A string first argument names its target; an object followed by a
    /// string names a member; anything else makes a stand-in. With it, where
    /// the arguments after the target begin.
    fn target(&self, args: &Node) -> (Target, usize) {
        let mut cursor = args.walk();
        let positional: Vec<Node> = args
            .named_children(&mut cursor)
            .filter(|n| !matches!(n.kind(), "comment" | "keyword_argument" | "list_splat" | "dictionary_splat"))
            .collect();
        let text = &self.file.text;
        let string = |n: Option<&Node>| n.zip(self.string).and_then(|(n, read)| read(*n, text));
        let after = |n: Option<&Node>| n.map_or(args.end_byte(), Node::end_byte);
        if let Some(named) = string(positional.first()) {
            return (Target::Named(named), after(positional.first()));
        }
        match (positional.first(), string(positional.get(1))) {
            (Some(object), Some(name)) => {
                let object = text_of(object, text).split_whitespace().collect();
                (Target::Member { object, name }, after(positional.get(1)))
            }
            _ => (Target::Made, args.end_byte()),
        }
    }

    /// A module as a repository path where it is one, else as written.
    fn resolve(&self, target: &str) -> String {
        (self.modules.relative)(target, &self.file.rel)
            .or_else(|| (self.modules.rooted)(target))
            .unwrap_or_else(|| target.to_owned())
    }

    fn subject(&self) -> Subject {
        let mut out = Subject::default();
        let stem = stem(&self.file.rel);
        if stem.is_empty() {
            return out;
        }
        let text = &self.file.text;
        for m in captures(self.file.pack, &self.file.rel, self.tree, text, self.mocks.bindings) {
            let Some(module) = m.get("module").map(|n| text_of(&n, text).to_owned()) else { continue };
            let name = m.get("name").map(|n| text_of(&n, text).to_owned());
            let bound = m.get("bound").map(|n| text_of(&n, text).to_owned());
            let resolved = self.resolve(&module);
            if last_segment(&resolved) == stem {
                out.modules.insert(resolved);
                out.holders.insert(bound.or_else(|| name.clone()).unwrap_or(module));
                out.names.extend(name);
            } else if let (Some(sep), Some(name)) = (self.mocks.member, name.filter(|n| n == stem)) {
                // `from app import orders`: the module is a member of its package.
                let joined =
                    if module.ends_with(sep) { format!("{module}{name}") } else { format!("{module}{sep}{name}") };
                out.modules.insert(self.resolve(&joined));
                out.holders.insert(bound.unwrap_or(name));
            }
        }
        out
    }

    fn subject_mocked(&self, sites: &Sites) -> Vec<Finding> {
        let subject = self.subject();
        if subject.modules.is_empty() {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for site in &sites.mocks {
            let key = match &site.target {
                Target::Made => continue,
                Target::Named(target) => {
                    let hit = match self.mocks.member.and_then(|sep| target.rsplit_once(sep)) {
                        Some((module, name)) => {
                            subject.modules.contains(&self.resolve(module))
                                && self.replaces_what_it_calls(&subject, sites, site, name, None)
                        }
                        None => self.mocks.member.is_none() && subject.modules.contains(&self.resolve(target)),
                    };
                    if !hit {
                        continue;
                    }
                    target.clone()
                }
                Target::Member { object, name } => {
                    let first = head(object);
                    if !(subject.holders.contains(object) || subject.holders.contains(first))
                        || !self.replaces_what_it_calls(&subject, sites, site, name, Some(object))
                    {
                        continue;
                    }
                    format!("{object}.{name}")
                }
            };
            if seen.insert(key.clone()) {
                let message = format!(
                    "mocks {key}, part of what this file tests — the test exercises the mock, and passes whatever the code does"
                );
                out.push(Finding::new(ID, "subject", Severity::Medium, &self.file.rel, site.line, &key, &message));
            }
        }
        out
    }

    /// Whether the test `site` is in force for calls the `name` it mocks, on
    /// the object it mocked it on, and the mock stands in for it. A name
    /// taken from the subject is called bare; a class taken from it may be
    /// called on an instance; a module's member is called on the module.
    fn replaces_what_it_calls(
        &self,
        subject: &Subject,
        sites: &Sites,
        site: &Site,
        name: &str,
        object: Option<&str>,
    ) -> bool {
        let taken = subject.names.contains(name);
        let class = object.is_some_and(|o| subject.names.contains(o));
        let on = |callee: &str| match object {
            Some(o) => class || head(callee) == head(o),
            None => subject.holders.contains(head(callee)),
        };
        let called = sites
            .calls
            .iter()
            .filter(|c| site.reach.meets(c.start))
            .any(|c| last(&c.callee) == name && if c.callee == name { taken } else { on(&c.callee) });
        let text = &self.file.text;
        let rest = text.get(site.rest..site.call.1).unwrap_or("");
        let mocked = Mocked { callee: &site.callee, call: site.call, rest, args: &site.args, name };
        called && !calls_through(self.mocks, &mocked, text, &site.reach, &sites.calls)
    }

    fn only_mocks(&self, tests: Vec<Asserted>) -> Vec<Finding> {
        let Ok(on_mock) = Regex::new(self.mocks.on_mock) else { return Vec::new() };
        let mut out = Vec::new();
        for Asserted { test, said, .. } in tests {
            if said.is_empty() || !said.iter().all(|s| on_mock.is_match(s)) {
                continue;
            }
            let name = test.name.unwrap_or_else(|| "<unnamed>".to_owned());
            let line = u32::try_from(test.node.start_position().row.saturating_add(1)).unwrap_or(u32::MAX);
            let what: String = said.first().map(|s| s.chars().take(60).collect()).unwrap_or_default();
            let message =
                format!("\"{name}\" asserts only on mocks ({what}) — it checks a call was made, not what the code did");
            out.push(Finding::new(ID, "only-mocks", Severity::Low, &self.file.rel, line, &name, &message));
        }
        out
    }

    fn density(&self, sites: &Sites, tests: usize, limit: u64) -> Vec<Finding> {
        let tests = u64::try_from(tests).unwrap_or(u64::MAX);
        let mocks = u64::try_from(sites.mocks.len()).unwrap_or(u64::MAX);
        if tests == 0 || mocks <= limit.saturating_mul(tests) {
            return Vec::new();
        }
        let line = sites.mocks.first().map_or(1, |s| s.line);
        let message =
            format!("{mocks} mocks for {tests} tests, more than {limit} a test — what is left of the code under test?");
        vec![Finding::new(ID, "density", Severity::Low, &self.file.rel, line, "density", &message)]
    }
}

/// What a test file is named after: `orders` from `orders.test.ts`,
/// `test_orders.py`, `orders_test.py` and `__tests__/orders.ts`.
fn stem(rel: &str) -> &str {
    let base = rel.rsplit('/').next().unwrap_or(rel);
    let bare = base.split('.').next().unwrap_or(base);
    let bare = bare.strip_prefix("test_").unwrap_or(bare);
    bare.strip_suffix("_tests").or_else(|| bare.strip_suffix("_test")).unwrap_or(bare)
}

fn last_segment(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

mod reach;

#[cfg(test)]
mod tests;
