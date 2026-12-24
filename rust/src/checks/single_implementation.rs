//! `single-implementation` (#93). Abstraction ahead of need: an interface,
//! abstract class or trait that one type implements, and a free function
//! whose body only calls another and that one place calls. Counted across
//! every file, as `test-only-code` counts imports: an implementation or a
//! call in a test counts, so a seam whose second implementation is a test
//! double is a seam in use. Names are matched bare, so two things of one name
//! make both look used: the check errs toward silence.
//!
//! Report-only (ADR-0001 §5: a seam for tests is legitimate, and the count is
//! medium-confidence): its findings are shown and baselined but never gate,
//! unless the repository sets a `ceiling` and holds more than that many.
use std::collections::{BTreeMap, HashSet};

use tree_sitter::Node;

use super::context::{Ctx, SourceFile};
use super::fields::ceiling;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::functions::{ANONYMOUS, functions_of};
use crate::lang::gates::descendants;
use crate::lang::seams::{Implements, Seams};
use crate::lang::{Span, text_of};

mod implicit;
#[cfg(test)]
mod tests;

pub struct SingleImplementation;

const ID: &str = "single-implementation";

impl Check for SingleImplementation {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Abstractions have more than one user"
    }
    fn description(&self) -> &'static str {
        "Interfaces, abstract classes and traits with one implementation, and thin wrappers with one caller."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::SEAMS])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        for (key, value) in settings {
            match key.as_str() {
                "ceiling" => {
                    value.as_u64().ok_or_else(|| "ceiling: must be an integer of at least 0".to_owned())?;
                }
                _ => return Err(format!("{key}: unknown setting")),
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "ceiling": ceiling(),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let files: Vec<Parsed> = ctx
            .files
            .iter()
            .filter_map(|file| {
                let seams = file.pack.caps.seams?;
                let root = file.parsed().tree.as_ref()?.root_node();
                Some(Parsed { file, seams, nodes: descendants(root) })
            })
            .collect();
        let mut found = single_implementations(&files);
        found.extend(one_caller_wrappers(&files));
        let ceiling = settings.get("ceiling").and_then(serde_json::Value::as_u64);
        let gates = ceiling.is_some_and(|c| u64::try_from(found.len()).unwrap_or(u64::MAX) > c);
        found
            .into_iter()
            .map(|mut f| {
                f.advisory = !gates;
                Output::Finding(f)
            })
            .collect()
    }
}

/// A file with the capability, and every node of its tree.
struct Parsed<'a> {
    file: &'a SourceFile,
    seams: &'static Seams,
    nodes: Vec<Node<'a>>,
}

fn line_of(node: &Node) -> u32 {
    u32::try_from(node.start_position().row).unwrap_or(u32::MAX).saturating_add(1)
}

type Declared<'a> = BTreeMap<&'a str, Vec<(&'a str, u32, bool)>>;

/// Where each abstraction is declared (file, line, in a test), and what implements each.
fn tally<'a>(files: &'a [Parsed]) -> (Declared<'a>, BTreeMap<String, Vec<Implements>>) {
    let mut declared: Declared = BTreeMap::new();
    let mut implemented: BTreeMap<String, Vec<Implements>> = BTreeMap::new();
    for p in files {
        let text = &p.file.text;
        for node in &p.nodes {
            if let Some(name) = (p.seams.abstraction)(*node, text) {
                declared.entry(text_of(&name, text)).or_default().push((&p.file.rel, line_of(node), p.file.is_test));
            }
            for i in (p.seams.implements)(*node, text) {
                implemented.entry(i.seam.clone()).or_default().push(i);
            }
        }
    }
    implicit::add(files, &declared, &mut implemented);
    (declared, implemented)
}

/// Each abstraction declared once, in a runtime file, that one thing implements.
fn single_implementations(files: &[Parsed]) -> Vec<Finding> {
    let (declared, implemented) = tally(files);
    let mut out = Vec::new();
    for (name, at) in declared {
        let [(rel, line, false)] = at.as_slice() else { continue };
        let Some([only]) = implemented.get(name).map(Vec::as_slice).filter(|i| i.iter().all(|i| !i.open)) else {
            continue;
        };
        if only.object {
            continue;
        }
        let message = format!(
            "`{name}` has one implementation (`{}`) and no test double — inline it until a second one is needed",
            only.by
        );
        out.push(Finding::new(ID, "one-implementation", Severity::Low, rel, *line, name, &message));
    }
    out
}

/// A free function whose body is one call to another, in a runtime file.
struct Wrapper<'a> {
    at: usize,
    name: String,
    /// 1-based.
    line: u32,
    /// The bytes of the whole definition, name included.
    own: (usize, usize),
    calls: &'a str,
}

/// A mention of a name outside an import: its file, its byte, whether it is called.
type Mention = (usize, usize, bool);

fn mentions<'a>(files: &'a [Parsed], names: &HashSet<&str>) -> BTreeMap<&'a str, Vec<Mention>> {
    let mut out: BTreeMap<&str, Vec<Mention>> = BTreeMap::new();
    for (at, p) in files.iter().enumerate() {
        let text = &p.file.text;
        let callees: HashSet<usize> =
            p.nodes.iter().filter_map(|n| (p.seams.callee)(*n, text)).map(|n| n.id()).collect();
        for leaf in p.nodes.iter().filter(|n| n.child_count() == 0) {
            let word = text_of(leaf, text);
            if names.contains(word) && !in_import(leaf, p.seams) {
                out.entry(word).or_default().push((at, leaf.start_byte(), callees.contains(&leaf.id())));
            }
        }
    }
    out
}

/// Each wrapper that exactly one call, anywhere, reaches — its only use.
fn one_caller_wrappers(files: &[Parsed]) -> Vec<Finding> {
    let wrappers: Vec<Wrapper> = files.iter().enumerate().flat_map(|(at, p)| wrappers_in(at, p)).collect();
    let mentions = mentions(files, &wrappers.iter().map(|w| w.name.as_str()).collect());
    let mut out = Vec::new();
    for w in &wrappers {
        let own = |&&(at, byte, _): &&Mention| at == w.at && (w.own.0..w.own.1).contains(&byte);
        let uses: Vec<&Mention> = mentions.get(w.name.as_str()).into_iter().flatten().filter(|m| !own(m)).collect();
        let (&[&(caller, _, true)], Some(p)) = (uses.as_slice(), files.get(w.at)) else { continue };
        // A component's markup calls it too: a use no tree here shows.
        if files.iter().any(|p| p.file.markup_uses(&w.name)) {
            continue;
        }
        let by = files.get(caller).map_or("", |c| c.file.rel.as_str());
        let message = format!(
            "`{}` only calls `{}`, and one call site ({by}) calls it — call `{}` there",
            w.name, w.calls, w.calls
        );
        out.push(Finding::new(ID, "one-caller", Severity::Low, &p.file.rel, w.line, &w.name, &message));
    }
    out
}

fn in_import(node: &Node, seams: &Seams) -> bool {
    let mut at = node.parent();
    while let Some(n) = at {
        if (seams.import)(n) {
            return true;
        }
        at = n.parent();
    }
    false
}

fn wrappers_in<'a>(at: usize, p: &Parsed<'a>) -> Vec<Wrapper<'a>> {
    let (file, text) = (p.file, p.file.text.as_str());
    let Some(tree) = file.parsed().tree.as_ref().filter(|_| !file.is_test) else { return Vec::new() };
    let root = tree.root_node();
    let mut out = Vec::new();
    for f in functions_of(file.pack, tree, text) {
        let node = root.descendant_for_byte_range(f.span.start_byte, f.span.end_byte);
        let Some(whole) = node.and_then(|n| (p.seams.plain)(n, text)).filter(|_| f.name != ANONYMOUS) else { continue };
        let Some(call) = only_call(&root, &f.body, p) else { continue };
        let Some(callee) = (p.seams.callee)(call, text) else { continue };
        if forwards(&call, &callee, (f.span.start_byte, f.body.start_byte), &f.name, p)
            && text_of(&callee, text) != f.name
        {
            let callee = text_of(&callee, text);
            let own = (whole.start_byte(), whole.end_byte());
            out.push(Wrapper { at, name: f.name, line: line_of(&whole), own, calls: callee });
        }
    }
    out
}

/// Whether `call` passes on only what the function was given: every name
/// after its callee is one its signature (`head`, the bytes before the body)
/// names. A literal argument (`call("POST", "/tokens")`) names an operation,
/// which is a reason for the function to exist; so does a receiver that is a
/// literal or a value the module binds (`/^a/.test(s)`, `KINDS.includes(k)`):
/// the function names a question about the module's own value, and is often
/// the only door to it. A call in the signature (`api = client()`) is work,
/// and an argument built of what it was given (`f({ a, b })`) reshapes it.
fn forwards(call: &Node, callee: &Node, head: (usize, usize), name: &str, p: &Parsed) -> bool {
    let text = &p.file.text;
    let leaves = |from: usize, to: usize| {
        p.nodes
            .iter()
            .filter(move |n| n.child_count() == 0 && n.is_named() && n.start_byte() >= from && n.end_byte() <= to)
    };
    let given: HashSet<&str> = leaves(head.0, head.1).map(|n| text_of(n, text)).collect();
    // Julia's signature is itself a call (`function load(id)`): not work.
    let computed = p.nodes.iter().any(|n| {
        let within = n.start_byte() >= head.0 && n.end_byte() <= head.1;
        within && (p.seams.callee)(*n, text).is_some_and(|c| text_of(&c, text) != name)
    });
    let receiver = leaves(call.start_byte(), callee.start_byte()).filter(|n| !given.contains(text_of(n, text)));
    let held = receiver.into_iter().any(|n| !n.kind().contains("identifier") || binds(p, text_of(n, text)));
    let built = descendants(*call).into_iter().any(|n| n.start_byte() >= callee.end_byte() && compound(&n));
    !computed && !held && !built && leaves(callee.end_byte(), call.end_byte()).all(|n| given.contains(text_of(n, text)))
}

/// Whether the file binds `name` itself: a name its tree declares (the
/// `name` or `left` of a declaration or assignment) outside an import.
fn binds(p: &Parsed, name: &str) -> bool {
    p.nodes.iter().any(|n| {
        let declared = ["name", "left"]
            .iter()
            .any(|f| n.child_by_field_name(f).is_some_and(|c| text_of(&c, &p.file.text) == name));
        declared && !in_import(n, p.seams)
    })
}

/// A value built in place: an object, array, list, dictionary, tuple, struct
/// or composite literal.
fn compound(node: &Node) -> bool {
    let kind = node.kind();
    let built = ["object", "array", "dictionary", "tuple", "struct", "vector", "composite"];
    kind == "list" || built.iter().any(|k| kind.contains(k))
}

/// The call a body consists of, if it is one statement that is one call with
/// no call inside it: `{ return g(a); }`, `=> db.get(a)`, `g(a)` — through
/// anything with one child.
fn only_call<'t>(root: &Node<'t>, body: &Span, p: &Parsed) -> Option<Node<'t>> {
    let code = |n: &Node| !n.kind().contains("comment");
    let only = |n: &Node<'t>, within: bool| {
        let mut cursor = n.walk();
        let inside = |c: &Node| !within || (c.start_byte() >= body.start_byte && c.end_byte() <= body.end_byte);
        let kids: Vec<Node<'t>> = n.named_children(&mut cursor).filter(|c| code(c) && inside(c)).collect();
        if let [one] = kids.as_slice() { Some(*one) } else { None }
    };
    let found = root.descendant_for_byte_range(body.start_byte, body.end_byte)?;
    // A body with no node of its own (Julia's `function … end`): its one statement.
    let whole = found.start_byte() >= body.start_byte && found.end_byte() <= body.end_byte;
    let mut node = if whole { found } else { only(&found, true)? };
    loop {
        if (p.seams.callee)(node, &p.file.text).is_some() {
            // A chain (`xs.iter().map(f).collect()`) or a call in an argument is
            // work of its own, not a pass-through.
            let inner = descendants(node).into_iter().skip(1).any(|n| (p.seams.callee)(n, &p.file.text).is_some());
            return (!inner).then_some(node);
        }
        node = only(&node, false)?;
    }
}
