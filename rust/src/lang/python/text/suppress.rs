//! `with contextlib.suppress(Exception):`, which is `except Exception: pass` in
//! another spelling (#167). Read a file at a time: whether a name is contextlib's
//! depends on what the file binds it to, and one walk answers that for all.
use std::collections::HashMap;

use tree_sitter::{Node, Tree};

use super::catches_all;
use crate::lang::text::{Fault, Handler, Level, each_node, key_of, statements};
use crate::lang::text_of;

/// What a name stands for in the scope that binds it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    /// `import contextlib`, under any name.
    Contextlib,
    /// `from contextlib import suppress`, under any name.
    Suppress,
    /// Anything else: a `def suppress`, a parameter, another package's.
    Other,
}

struct Scope<'t> {
    end: usize,
    parent: Option<usize>,
    class: bool,
    names: HashMap<&'t str, Bound>,
}

#[derive(Default)]
struct File<'t> {
    scopes: Vec<Scope<'t>>,
    /// The scope the walk is in, and the end of the last `except` it entered.
    at: usize,
    fallback: usize,
    /// Each `suppress(…)` of everything, as its `with` statement, its call and
    /// its scope: resolved last, since a name may be bound further down.
    calls: Vec<(Node<'t>, Node<'t>, usize)>,
}

pub(super) fn suppressed(tree: &Tree, text: &str) -> Vec<Handler> {
    if !text.contains("contextlib") {
        return Vec::new();
    }
    let mut file = File::default();
    file.scopes.push(Scope { end: usize::MAX, parent: None, class: false, names: HashMap::new() });
    each_node(tree, |n| file.visit(&n, text));
    let ours = file.calls.iter().filter(|(_, call, scope)| file.is_suppress(call, *scope, text));
    ours.filter_map(|(with, call, _)| handler(with, call, text)).collect()
}

/// What `except Exception: pass` is: swallowed, high. A comment on the header
/// or on the first line under it gives the reason, as one on the `pass` does.
fn handler(with: &Node, call: &Node, text: &str) -> Option<Handler> {
    let first = statements(&with.child_by_field_name("body")?).first()?.start_byte();
    let said = key_of(text_of(call, text));
    Some(Handler {
        fault: Fault::Swallowed,
        level: Level::High,
        message: format!("a broad `suppress` discards every exception its block raises (`{said}`)"),
        key: said,
        row: call.start_position().row,
        why: (with.start_byte(), first),
    })
}

impl<'t> File<'t> {
    fn visit(&mut self, node: &Node<'t>, text: &'t str) {
        while let Some(scope) = self.scopes.get(self.at).filter(|s| s.end <= node.start_byte()) {
            self.at = scope.parent.unwrap_or_default();
        }
        match node.kind() {
            "function_definition" | "class_definition" => self.enter(node, text),
            "except_clause" => self.fallback = self.fallback.max(node.end_byte()),
            "import_statement" | "import_from_statement" => self.import(node, text),
            "with_statement" => self.with(node, text),
            _ => self.bind_all(target(node), text),
        }
    }

    fn enter(&mut self, node: &Node<'t>, text: &'t str) {
        self.bind_all(node.child_by_field_name("name"), text);
        let class = node.kind() == "class_definition";
        self.scopes.push(Scope { end: node.end_byte(), parent: Some(self.at), class, names: HashMap::new() });
        self.at = self.scopes.len().saturating_sub(1);
        self.bind_all(node.child_by_field_name("parameters"), text);
    }

    /// The last binding of a name is what it stands for, but one in an `except`
    /// is a fallback for an import that failed.
    fn bind(&mut self, name: &'t str, to: Bound, at: usize) {
        let Some(scope) = self.scopes.get_mut(self.at) else { return };
        if at >= self.fallback || !scope.names.contains_key(name) {
            scope.names.insert(name, to);
        }
    }

    /// Every name `target` binds: a name, a pattern of them, or parameters. Not
    /// a default, an annotation, an attribute or an index, which bind none.
    fn bind_all(&mut self, target: Option<Node<'t>>, text: &'t str) {
        let mut left: Vec<Node> = target.into_iter().collect();
        while let Some(node) = left.pop() {
            match node.kind() {
                "identifier" => self.bind(text_of(&node, text), Bound::Other, node.start_byte()),
                "default_parameter" | "typed_default_parameter" => left.extend(node.child_by_field_name("name")),
                "typed_parameter" => left.extend(node.named_child(0)),
                "parameters"
                | "as_pattern_target"
                | "pattern_list"
                | "tuple_pattern"
                | "list_pattern"
                | "list_splat_pattern"
                | "dictionary_splat_pattern" => left.extend(statements(&node)),
                _ => {}
            }
        }
    }

    fn import(&mut self, node: &Node<'t>, text: &'t str) {
        let module = node.child_by_field_name("module_name").map(|m| text_of(&m, text));
        let mut cursor = node.walk();
        for name in node.children_by_field_name("name", &mut cursor) {
            let alias = name.child_by_field_name("alias");
            let named = text_of(&name.child_by_field_name("name").unwrap_or(name), text);
            let to = match (module, named) {
                (None, "contextlib") => Bound::Contextlib,
                (Some("contextlib"), "suppress") => Bound::Suppress,
                _ => Bound::Other,
            };
            // `import a.b` binds `a`.
            let bound = alias.map_or(named.split('.').next().unwrap_or(named), |a| text_of(&a, text));
            self.bind(bound, to, node.start_byte());
        }
        if module == Some("contextlib") && statements(node).iter().any(|c| c.kind() == "wildcard_import") {
            self.bind("suppress", Bound::Suppress, node.start_byte());
        }
    }

    fn with(&mut self, node: &Node<'t>, text: &str) {
        let clause = statements(node).into_iter().find(|c| c.kind() == "with_clause");
        for item in clause.iter().flat_map(statements) {
            let value = item.child_by_field_name("value");
            // `suppress(…) as s`: the call is what comes before the `as`.
            let value = value.and_then(|v| if v.kind() == "as_pattern" { v.named_child(0) } else { Some(v) });
            let Some(call) = value.filter(|v| v.kind() == "call") else { continue };
            let args = call.child_by_field_name("arguments");
            if args.is_some_and(|a| statements(&a).iter().any(|a| catches(a, text))) {
                self.calls.push((*node, call, self.at));
            }
        }
    }

    fn is_suppress(&self, call: &Node, scope: usize, text: &str) -> bool {
        let Some(callee) = call.child_by_field_name("function") else { return false };
        if callee.kind() == "identifier" {
            return self.find(text_of(&callee, text), scope) == Some(Bound::Suppress);
        }
        let field = |name: &str| callee.child_by_field_name(name).map(|n| text_of(&n, text));
        field("attribute") == Some("suppress")
            && field("object").is_some_and(|o| self.find(o, scope) == Some(Bound::Contextlib))
    }

    /// What `name` is bound to, seen from `scope`. A class's names are its own
    /// body's: a method does not see them.
    fn find(&self, name: &str, scope: usize) -> Option<Bound> {
        let mut from = Some(scope);
        while let Some(at) = from {
            let here = self.scopes.get(at)?;
            let seen = here.names.get(name).filter(|_| at == scope || !here.class);
            if seen.is_some() {
                return seen.copied();
            }
            from = here.parent;
        }
        None
    }
}

/// What a node that is no definition or import binds: `x = …`, `for x in`,
/// `(x := …)`, `with … as x`.
fn target<'t>(node: &Node<'t>) -> Option<Node<'t>> {
    match node.kind() {
        "assignment" | "for_statement" => node.child_by_field_name("left"),
        "named_expression" => node.child_by_field_name("name"),
        "as_pattern_target" => Some(*node),
        _ => None,
    }
}

/// An argument that names every exception; `*(A, Exception)` names its tuple's.
fn catches(argument: &Node, text: &str) -> bool {
    let unpacked = argument.named_child(0).filter(|_| argument.kind() == "list_splat");
    catches_all(&unpacked.unwrap_or(*argument), text)
}
