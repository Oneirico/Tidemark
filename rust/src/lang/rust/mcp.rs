//! The `mcp` capability for Rust (see ../mcp.rs): the official SDK, `rmcp`,
//! as its versions 0.1 to 3 register a tool, a prompt and a resource.
//!
//! - `#[tool(description = …)]` and `#[prompt(…)]` on a function, else its doc
//!   comment, whose lines `rmcp` trims and joins;
//! - `Tool::new(name, d, schema)`, `Tool::new_with_raw(name, Some(d), schema)`,
//!   `Prompt::new(name, Some(d), args)`, `Prompt::from_raw(…)`;
//! - `Resource::new(uri, name).with_description(d)` and `ResourceTemplate`'s,
//!   with the `Raw…` types of the versions before 2;
//! - a literal of those types (`Tool { description: Some(d), … }`), and
//!   `resource.description = Some(d)` on a local built from one;
//! - `impl ToolBase for T`: what `fn description` answers.
//!
//! Only through a path that leads to `rmcp` (mcp/names.rs): another crate's
//! `#[tool]` is its own. A description is read when it is a literal of this
//! file, or a constant or `concat!` of them (mcp/values.rs); a parameter's is
//! not read, as the other packs read none.
use tree_sitter::{Node, Tree};

use super::text::in_test;
use crate::lang::literals::items;
use crate::lang::mcp::{Described, Mcp};
use crate::lang::text::each_node;
use crate::lang::text_of;

mod docs;
mod names;
mod values;

use names::Names;
use values::{Consts, Said, Source, called, field};

pub(in crate::lang) static CAP: Option<&Mcp> = Some(&Mcp { described });

/// The types a server lists, and the kind each is.
const TYPES: &[(&str, &str)] = &[
    ("Tool", "tool"),
    ("Prompt", "prompt"),
    ("Resource", "resource"),
    ("RawResource", "resource"),
    ("ResourceTemplate", "resource"),
    ("RawResourceTemplate", "resource"),
];

/// The constructors that take the description, as their second argument.
const DESCRIBING: &[(&str, &str)] =
    &[("Tool", "new"), ("Tool", "new_with_raw"), ("Prompt", "new"), ("Prompt", "from_raw")];

/// How deep a macro inside a macro's arguments is read.
const NESTED: usize = 4;

/// What a description may be read through.
struct File<'t> {
    names: Names,
    consts: Consts<'t>,
}

fn described(tree: &Tree, text: &str) -> Vec<Described> {
    // Spares every other Rust file the walk.
    if !text.contains("rmcp") {
        return Vec::new();
    }
    let names = Names::of(tree, text);
    if !names.any() {
        return Vec::new();
    }
    let file = File { consts: Consts::of(tree, text, &names), names };
    let mut out = Vec::new();
    file.scan(tree, Source { text, row: 0 }, 0, &mut out);
    out
}

impl File<'_> {
    fn scan(&self, tree: &Tree, source: Source, depth: usize, out: &mut Vec<Described>) {
        each_node(tree, |n| {
            if n.kind() == "macro_invocation" {
                self.list(n, source, depth, out);
                return;
            }
            let found = match n.kind() {
                "function_item" => self.attributed(n, source),
                "call_expression" => self.constructed(n, source).or_else(|| self.chained(n, source)),
                "struct_expression" => self.literal(n, source),
                "assignment_expression" => self.assigned(n, source),
                "impl_item" => self.implemented(n, source),
                _ => None,
            };
            out.extend(found.filter(|_| !in_test(&n, source.text)));
        });
    }

    /// `vec![Tool::new(…), …]`, or a macro of the server's own around one: the
    /// grammar leaves a macro's arguments as tokens, so they are parsed again
    /// as an array. Tokens that make none are the macro's own language.
    fn list(&self, node: Node, source: Source, depth: usize, out: &mut Vec<Described>) {
        if depth >= NESTED {
            return;
        }
        let Some(tokens) = items(&node).into_iter().find(|c| c.kind() == "token_tree") else { return };
        let written = text_of(&tokens, source.text);
        // Nothing is registered without a path or a literal's braces, and a string.
        if !written.contains('"') || !(written.contains("::") || written.contains('{')) {
            return;
        }
        let inner = written.get(1..written.len().saturating_sub(1)).unwrap_or_default();
        let list = format!("[{inner}];");
        let row = source.row.saturating_add(tokens.start_position().row);
        if let Some(tree) = values::parse(&list).filter(|t| !t.root_node().has_error()) {
            let mut found = Vec::new();
            self.scan(&tree, Source { text: &list, row }, depth.saturating_add(1), &mut found);
            if !found.is_empty() && !in_test(&node, source.text) {
                out.append(&mut found);
            }
        }
    }

    /// A function under `#[tool(…)]` or `#[prompt(…)]`.
    fn attributed(&self, function: Node, source: Source) -> Option<Described> {
        let above = docs::attributes(function);
        let (attribute, kind) = above.iter().find_map(|a| {
            let path = a.named_child(0)?;
            self.names.item(text_of(&path, source.text)).filter(|i| matches!(*i, "tool" | "prompt")).map(|i| (*a, i))
        })?;
        let own = text_of(&function.child_by_field_name("name")?, source.text);
        let own = own.strip_prefix("r#").unwrap_or(own).to_owned();
        // `tool(name = "x", description = …)` is also a call: read as one.
        let call = format!("{};", text_of(&attribute, source.text));
        let tree = values::parse(&call)?;
        let args = Source { text: &call, row: source.row.saturating_add(attribute.start_position().row) };
        let given = |key| argument(&tree, key, &call);
        let name = given("name").and_then(|n| self.consts.said(n, args)).map_or(own, |n| n.text);
        let (said, starred) = match given("description") {
            Some(value) => (self.consts.said(value, args)?, false),
            None => (docs::comment(function, source, &self.consts)?, docs::starred(function, source.text)),
        };
        Some(Described { kind, name, description: said.text, row: said.row, starred })
    }

    /// `Tool::new("x", "…", schema)` and kin.
    fn constructed(&self, call: Node, source: Source) -> Option<Described> {
        let (item, method) = self.constructor(call, source.text)?;
        DESCRIBING.contains(&(item, method)).then_some(())?;
        let args = items(&call.child_by_field_name("arguments")?);
        let said = self.consts.said(*args.get(1)?, source)?;
        Some(registered(item, self.name_of(call, source), said))
    }

    /// `Resource::new(uri, "x").with_title(…).with_description("…")`.
    fn chained(&self, call: Node, source: Source) -> Option<Described> {
        let (built, method) = called(call, source.text)?;
        (method == "with_description").then_some(())?;
        let (item, name) = self.built(built, source, 0)?;
        let value = items(&call.child_by_field_name("arguments")?).into_iter().next()?;
        Some(registered(item, name, self.consts.said(value, source)?))
    }

    /// `Tool { name: …, description: Some(…), … }`.
    fn literal(&self, node: Node, source: Source) -> Option<Described> {
        let item = self.type_of(node.child_by_field_name("name")?, source.text)?;
        let said = self.consts.said(field(node, "description", source.text)?, source)?;
        Some(registered(item, self.name_of(node, source), said))
    }

    /// `resource.description = Some("…")`.
    fn assigned(&self, node: Node, source: Source) -> Option<Described> {
        let left = node.child_by_field_name("left").filter(|l| l.kind() == "field_expression")?;
        (text_of(&left.child_by_field_name("field")?, source.text) == "description").then_some(())?;
        let (item, name) = self.built(left.child_by_field_name("value")?, source, 0)?;
        Some(registered(item, name, self.consts.said(node.child_by_field_name("right")?, source)?))
    }

    /// `impl ToolBase for X { fn description() -> … { Some("…".into()) } }`.
    fn implemented(&self, node: Node, source: Source) -> Option<Described> {
        let of = node.child_by_field_name("trait")?;
        self.names.item(text_of(&of, source.text)).filter(|i| *i == "ToolBase")?;
        let body = items(&node.child_by_field_name("body")?);
        let answer = |name: &str| {
            let function = body.iter().find(|f| {
                f.child_by_field_name("name")
                    .is_some_and(|n| f.kind() == "function_item" && text_of(&n, source.text) == name)
            })?;
            self.consts.said(items(&function.child_by_field_name("body")?).pop()?, source)
        };
        let said = answer("description")?;
        Some(registered("Tool", answer("name").map(|n| n.text), said))
    }

    /// What `node` builds of the SDK's, and its name: a constructor, whatever
    /// is called on it since, a literal, or a local holding one.
    fn built(&self, node: Node, source: Source, depth: usize) -> Option<(&'static str, Option<String>)> {
        match node.kind() {
            _ if depth > 32 => None,
            "struct_expression" => {
                Some((self.type_of(node.child_by_field_name("name")?, source.text)?, self.name_of(node, source)))
            }
            "call_expression" => match called(node, source.text) {
                Some((value, _)) => self.built(value, source, depth.saturating_add(1)),
                None => Some((self.constructor(node, source.text)?.0, self.name_of(node, source))),
            },
            "identifier" => self.built(values::local(node, source.text)?, source, depth.saturating_add(1)),
            _ => None,
        }
    }

    /// The type and the function of `Tool::new(…)`, when the type is the SDK's.
    fn constructor<'s>(&self, call: Node, text: &'s str) -> Option<(&'static str, &'s str)> {
        let function = call.child_by_field_name("function").filter(|f| f.kind() == "scoped_identifier")?;
        let item = self.type_of(function.child_by_field_name("path")?, text)?;
        Some((item, text_of(&function.child_by_field_name("name")?, text)))
    }

    fn type_of(&self, path: Node, text: &str) -> Option<&'static str> {
        self.names.item(text_of(&path, text)).filter(|i| kind_of(i).is_some())
    }

    /// The name given to a constructor or in a literal; a resource's comes
    /// after its URI.
    fn name_of(&self, node: Node, source: Source) -> Option<String> {
        let value = if node.kind() == "struct_expression" {
            field(node, "name", source.text)?
        } else {
            let resource = self.constructor(node, source.text)?.0.contains("Resource");
            *items(&node.child_by_field_name("arguments")?).get(usize::from(resource))?
        };
        self.consts.said(value, source).map(|s| s.text)
    }
}

fn kind_of(item: &str) -> Option<&'static str> {
    TYPES.iter().find(|(t, _)| *t == item).map(|(_, k)| *k)
}

fn registered(item: &str, name: Option<String>, said: Said) -> Described {
    let kind = kind_of(item).unwrap_or("tool");
    Described { kind, name: name.unwrap_or_default(), description: said.text, row: said.row, starred: false }
}

/// The value of `key = …` among the arguments of the call `tree` holds.
fn argument<'t>(tree: &'t Tree, key: &str, text: &str) -> Option<Node<'t>> {
    let statement = tree.root_node().named_child(0)?;
    let call = items(&statement).into_iter().next().filter(|c| c.kind() == "call_expression")?;
    items(&call.child_by_field_name("arguments")?)
        .into_iter()
        .filter(|a| a.kind() == "assignment_expression")
        .find(|a| a.child_by_field_name("left").is_some_and(|l| text_of(&l, text) == key))?
        .child_by_field_name("right")
}
