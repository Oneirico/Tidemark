//! `source-pins` (#41). A test that reads ONE production file as text and
//! asserts the text CONTAINS something guards the spelling, not the
//! behaviour: `assert.match(src, /await assertAllowed\(req\);/)` still passes
//! when the line becomes `if (req.id === "never") await assertAllowed(req);`.
//! The first adopter's hand audit planted 23 such bugs; 17 survived.
//!
//! What counts, and what does not (ADR-0002 §2.1):
//!   - the file is named by a literal path — in the read itself, in a local
//!     helper's call (`src("services/x.ts")`), or through a name derived from
//!     either (`const tail = src.slice(…)`), or a list a loop walks;
//!   - the assertion is positive. A ban (`doesNotMatch`, `not in`,
//!     `!occursin`) fails when the forbidden thing appears — the property it
//!     claims — so it is a guardrail, not a pin. So is a read inside a walk
//!     over a directory (there is no literal path) — the walk called
//!     directly or through a helper, local or imported — and text handed to a
//!     parser (an AST walk reads structure, not spelling);
//!   - the path resolves to a runtime file of the run, not a test or a
//!     fixture: a fixture read as text is input to the code under test.
//!
//! One measured finding per test file and target: the pins are the measure,
//! so a new pin on an already-pinned file is growth.
use std::collections::{BTreeMap, HashMap, HashSet};

use tree_sitter::{Node, Tree};

use super::context::{Ctx, SourceFile};
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::functions::{ANONYMOUS, functions_of};
use crate::lang::gates::{Gates, Reads, Value, descendants, dirname, join, names_in};
use crate::lang::{captures, text_of};

#[cfg(test)]
mod tests;
mod walks;

pub struct SourcePins;

impl Check for SourcePins {
    fn id(&self) -> &'static str {
        "source-pins"
    }
    fn title(&self) -> &'static str {
        "Tests call the code, not read it"
    }
    fn description(&self) -> &'static str {
        "A test that asserts one production file's text contains something — a pin on its spelling, not its behaviour."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::READS])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting")),
            None => Ok(()),
        }
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn run(&self, ctx: &Ctx, _settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let by_rel: HashMap<&str, &SourceFile> = ctx.files.iter().map(|f| (f.rel.as_str(), f)).collect();
        let tests: Vec<&SourceFile> = ctx.files.iter().filter(|f| f.is_test).collect();
        ctx.each(&tests, |file| pinned(file, &by_rel)).into_iter().flatten().map(Output::Finding).collect()
    }
}

/// One test file's findings: one per runtime file its text assertions read.
fn pinned(file: &SourceFile, by_rel: &HashMap<&str, &SourceFile>) -> Vec<Finding> {
    let mut by_target: BTreeMap<&str, (u32, u64)> = BTreeMap::new();
    for pin in pins_in(file, by_rel) {
        let Some(target) = resolve(&pin.literal, &file.rel, by_rel) else { continue };
        if by_rel.get(target).is_some_and(|t| t.is_test) {
            continue;
        }
        let entry = by_target.entry(target).or_insert((pin.line, 0));
        entry.1 = entry.1.saturating_add(1);
    }
    by_target.into_iter().map(|(target, (line, pins))| finding(file, target, line, pins)).collect()
}

fn finding(file: &SourceFile, target: &str, line: u32, pins: u64) -> Finding {
    let message = format!(
        "{pins} assertion(s) on the text of {target} — a conditional or discarded call still contains it; call the code instead"
    );
    let mut f = Finding::new("source-pins", "pin", Severity::Medium, &file.rel, line, target, &message);
    f.measure = Some(pins);
    f
}

/// One assertion on the text of the file a literal names.
pub(crate) struct Pin {
    pub literal: String,
    /// 1-based.
    pub line: u32,
}

const CODE_EXTENSIONS: &[&str] =
    &[".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".py", ".jl", ".sh", ".rs", ".go"];

// Text handed to one of these is read for its structure: an AST walk is a
// guardrail (ADR-0002 §2.1), not a pin on spelling.
const PARSERS: &[&str] = &[
    "createSourceFile",
    "parse",
    "parseModule",
    "parseScript",
    "parseExpression",
    "parseall",
    "tokenize",
    "compile",
    "ParseFile",
    "ParseExpr",
];

/// A literal that names one source file: not a glob, which names many.
fn is_path(s: &str) -> bool {
    !s.contains('*') && CODE_EXTENSIONS.iter().any(|e| s.ends_with(e))
}

/// A literal as a repository path: relative to the test, else the closest
/// file that ends with it. `None` when no file of the run is it: a file the
/// repository excludes, or one the test writes before it reads.
pub(crate) fn resolve<'a>(literal: &str, test: &str, by_rel: &HashMap<&'a str, &SourceFile>) -> Option<&'a str> {
    if literal.starts_with('.')
        && let Some((rel, _)) = by_rel.get_key_value(join(dirname(test), literal).as_str())
    {
        return Some(rel);
    }
    let mut bare = literal;
    while let Some(rest) = bare.strip_prefix("./").or_else(|| bare.strip_prefix("../")) {
        bare = rest;
    }
    let tail = format!("/{bare}");
    let shared = |rel: &str| rel.bytes().zip(test.bytes()).take_while(|(a, b)| a == b).count();
    let mut found: Vec<&'a str> = by_rel.keys().copied().filter(|rel| format!("/{rel}").ends_with(&tail)).collect();
    // The longest shared prefix wins; ties go to the first path, for a stable answer.
    found.sort_unstable();
    found.into_iter().rev().max_by_key(|rel| shared(rel))
}

/// What one test file's reading is made of.
struct Reader<'a> {
    gates: &'a Gates,
    reads: &'a Reads,
    text: &'a str,
    /// Local functions that read the path they are given.
    readers: HashSet<String>,
    /// Functions that walk a tree, the file's own or imported.
    walkers: HashSet<String>,
}

impl Reader<'_> {
    /// Whether `node` reads a file: a read, or a local reader, called outside a parser.
    fn reads(&self, node: Node) -> bool {
        descendants(node).into_iter().any(|n| {
            let Some(c) = (self.gates.callee)(n, self.text) else { return false };
            ((self.reads.read)(&c) || (!c.qualified && self.readers.contains(c.name))) && !self.parsed(n, node)
        })
    }

    /// Whether a parser call holds `call`, below `within`.
    fn parsed(&self, call: Node, within: Node) -> bool {
        let mut at = call.parent();
        while let Some(n) = at.filter(|n| n.id() != within.id()) {
            if (self.gates.callee)(n, self.text).is_some_and(|c| PARSERS.contains(&c.name)) {
                return true;
            }
            at = n.parent();
        }
        (self.gates.callee)(within, self.text).is_some_and(|c| PARSERS.contains(&c.name))
    }

    /// Whether `node` walks a directory tree.
    fn walks(&self, node: Node) -> bool {
        walks::walks(self.gates, node, self.text, &self.walkers)
    }

    /// The literal paths `node` reads: none when it walks a tree, whose
    /// literals exclude files rather than name the one read.
    fn read_paths(&self, node: Node, names: &HashMap<String, Vec<String>>) -> Vec<String> {
        if !self.reads(node) || self.walks(node) {
            return Vec::new();
        }
        self.held(node, names)
    }

    fn paths(&self, node: Node) -> Vec<String> {
        descendants(node).into_iter().filter_map(|n| (self.gates.string)(n, self.text)).filter(|s| is_path(s)).collect()
    }

    /// The literal paths `node` holds, directly or through the names given.
    fn held(&self, node: Node, names: &HashMap<String, Vec<String>>) -> Vec<String> {
        let mut out = self.paths(node);
        out.extend(self.through(node, names));
        out
    }

    /// The literals the names `node` mentions hold.
    fn through(&self, node: Node, names: &HashMap<String, Vec<String>>) -> Vec<String> {
        names_in(self.gates, node, self.text)
            .into_iter()
            .flat_map(|n| names.get(n).into_iter().flatten().cloned())
            .collect()
    }

    /// The literals a value's text derives from: `src`, `src.slice(…)`, `a + src`.
    fn derives(&self, node: Node, tainted: &HashMap<String, Vec<String>>, depth: usize) -> Vec<String> {
        let Some(depth) = depth.checked_sub(1) else { return Vec::new() };
        match (self.gates.value)(node, self.text) {
            Value::Name(n) => tainted.get(n).cloned().unwrap_or_default(),
            Value::Same(x) | Value::Derived(x) => self.derives(x, tainted, depth),
            Value::Join(a, b) => {
                let mut out = self.derives(a, tainted, depth);
                out.extend(self.derives(b, tainted, depth));
                out
            }
            _ => Vec::new(),
        }
    }

    fn calls(&self, node: Node) -> bool {
        descendants(node).into_iter().any(|n| (self.gates.callee)(n, self.text).is_some())
    }
}

/// Local functions that read a file: those taking the path (readers — and
/// any that call a reader) and those reading fixed files (named for them).
fn local_readers(reader: &mut Reader, tree: &Tree, file: &SourceFile) -> HashMap<String, Vec<String>> {
    let fns: Vec<(String, Node)> = functions_of(file.pack, tree, &file.text)
        .into_iter()
        .filter(|f| f.name != ANONYMOUS && !f.name.to_lowercase().starts_with("test"))
        .filter_map(|f| Some((f.name, tree.root_node().descendant_for_byte_range(f.span.start_byte, f.span.end_byte)?)))
        .collect();
    let mut fixed = HashMap::new();
    // A reader found late can make an earlier function one: a few passes settle it.
    for _ in 0..3 {
        let before = reader.readers.len().saturating_add(fixed.len());
        for (name, node) in &fns {
            if reader.readers.contains(name) || fixed.contains_key(name) || !reader.reads(*node) {
                continue;
            }
            let paths = reader.paths(*node);
            if paths.is_empty() {
                reader.readers.insert(name.clone());
            } else {
                fixed.insert(name.clone(), paths);
            }
        }
        if reader.readers.len().saturating_add(fixed.len()) == before {
            break;
        }
    }
    fixed
}

enum Event<'t> {
    Assign { name: String, value: Node<'t> },
    Loop { name: String, over: Node<'t> },
    Assert(Node<'t>),
}

/// Assignments, loops and assertions, in the order the file runs them.
fn events<'t>(file: &SourceFile, gates: &Gates, reads: &Reads, tree: &'t Tree) -> Vec<(usize, Event<'t>)> {
    let text = &file.text;
    let mut out = Vec::new();
    for m in captures(file.pack, &file.rel, tree, text, gates.assignments) {
        if let (Some(name), Some(value)) = (m.get("name"), m.get("value")) {
            out.push((value.start_byte(), Event::Assign { name: text_of(&name, text).to_owned(), value }));
        }
    }
    for m in captures(file.pack, &file.rel, tree, text, reads.loops) {
        if let (Some(name), Some(over)) = (m.get("name"), m.get("over")) {
            out.push((over.start_byte(), Event::Loop { name: text_of(&name, text).to_owned(), over }));
        }
    }
    for node in descendants(tree.root_node()) {
        if (reads.assertion)(node, text) {
            out.push((node.start_byte(), Event::Assert(node)));
        }
    }
    out.sort_by_key(|(at, _)| *at);
    out
}

/// The pins in one test file; `by_rel`, the run's files, for the helpers it imports.
pub(crate) fn pins_in(file: &SourceFile, by_rel: &HashMap<&str, &SourceFile>) -> Vec<Pin> {
    let Some(gates) = file.pack.caps.gates else { return Vec::new() };
    let Some(reads) = gates.reads else { return Vec::new() };
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let walkers = walks::walkers(file, by_rel);
    let mut reader = Reader { gates, reads, text: &file.text, readers: HashSet::new(), walkers };
    // Names holding text read from literal paths; a fixed reader is one.
    let mut tainted = local_readers(&mut reader, tree, file);
    // Names holding literal paths: a list, or what a loop walks.
    let mut paths: HashMap<String, Vec<String>> = HashMap::new();
    let functions: HashSet<usize> =
        functions_of(file.pack, tree, &file.text).iter().map(|f| f.span.start_byte).collect();
    let mut out = Vec::new();
    for (_, event) in events(file, gates, reads, tree) {
        match event {
            Event::Loop { name, over } => {
                let list = reader.held(over, &paths);
                if list.is_empty() {
                    paths.remove(&name);
                } else {
                    paths.insert(name, list);
                }
            }
            Event::Assign { value, .. } if functions.contains(&value.start_byte()) => {}
            Event::Assign { name, value } => {
                let read = reader.read_paths(value, &paths);
                let from = if read.is_empty() { reader.derives(value, &tainted, 64) } else { read };
                // Reassigned: whatever the name held before is gone.
                tainted.remove(&name);
                paths.remove(&name);
                if !from.is_empty() {
                    tainted.insert(name, from);
                } else if !reader.calls(value) {
                    let list = reader.paths(value);
                    if !list.is_empty() {
                        paths.insert(name, list);
                    }
                }
            }
            Event::Assert(node) if (reads.negated)(node, &file.text) => {}
            Event::Assert(node) => {
                let mut literals = reader.read_paths(node, &paths);
                literals.extend(reader.through(node, &tainted));
                literals.sort();
                literals.dedup();
                let line = u32::try_from(node.start_position().row.saturating_add(1)).unwrap_or(u32::MAX);
                out.extend(literals.into_iter().map(|literal| Pin { literal, line }));
            }
        }
    }
    out
}
