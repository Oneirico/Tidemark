//! The `dispatch` capability for Rust (see ../dispatch.rs): `match` arms and
//! `==` on a string or an enum's variant.
//!
//! A variant is a tag only where the compiler does not name every match a new
//! variant must reach: in `==`, and in a `match` with a catch-all arm (`_`,
//! or a name binding the rest). An exhaustive `match` fails to build when a
//! variant is added; the missed branch that fails quietly is what
//! `tag-dispatch` is for. A `match` on a string always has a catch-all.
//!
//! Rust has no map literal: a `&[(&str, T)]` is a table only by convention
//! and `HashMap::from([…])` is a call, so `tables` is `None`, and the
//! registry a table would be credited as is not credited here.
use tree_sitter::Node;

use crate::lang::dispatch::{Dispatch, Entry, plain_string};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Dispatch> =
    Some(&Dispatch { branches: BRANCHES, tables: None, lookups: LOOKUPS, subject, tag, entries, exhaustive: None });

/// One arm's pattern, and each member of an or-pattern: `"a" | "b" | "c"`
/// nests to the left, so each depth is a pattern of its own, up to seven
/// members (the arms past them are rarely the ones that decide a vocabulary).
const BRANCHES: &str = r#"
(binary_expression left: (_) @subject operator: ["==" "!="] right: (_) @tag)
(binary_expression left: (_) @tag operator: ["==" "!="] right: (_) @subject)
(match_expression value: (_) @subject body: (match_block (match_arm pattern: (match_pattern . (_) @tag))))
(match_expression value: (_) @subject body: (match_block (match_arm pattern: (match_pattern
  (or_pattern (_) @tag)))))
(match_expression value: (_) @subject body: (match_block (match_arm pattern: (match_pattern
  (or_pattern (or_pattern (_) @tag))))))
(match_expression value: (_) @subject body: (match_block (match_arm pattern: (match_pattern
  (or_pattern (or_pattern (or_pattern (_) @tag)))))))
(match_expression value: (_) @subject body: (match_block (match_arm pattern: (match_pattern
  (or_pattern (or_pattern (or_pattern (or_pattern (_) @tag))))))))
(match_expression value: (_) @subject body: (match_block (match_arm pattern: (match_pattern
  (or_pattern (or_pattern (or_pattern (or_pattern (or_pattern (_) @tag)))))))))
(match_expression value: (_) @subject body: (match_block (match_arm pattern: (match_pattern
  (or_pattern (or_pattern (or_pattern (or_pattern (or_pattern (or_pattern (_) @tag))))))))))
"#;

const LOOKUPS: &str = r#"
(index_expression (_) (_) @subject)
((call_expression
   function: (field_expression field: (field_identifier) @_m)
   arguments: (arguments . (_) @subject .))
 (#eq? @_m "get"))
"#;

/// Methods that hand back the receiver as another type: `key.as_str()` is `key`.
const VIEWS: &[&str] = &["as_str", "as_ref", "as_deref", "borrow", "deref", "clone", "to_owned", "to_string"];

/// The name `node` reads: `file.lang`, and a getter read as a field
/// (`node.kind()` is `node.kind`), since a Rust type exposes its tag by one.
fn subject(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        "identifier" | "self" => Some(text_of(&node, text).to_owned()),
        "field_expression" => {
            let value = subject(node.child_by_field_name("value")?, text)?;
            let field = node.child_by_field_name("field").filter(|f| f.kind() == "field_identifier")?;
            Some(format!("{value}.{}", text_of(&field, text)))
        }
        "call_expression" => {
            node.child_by_field_name("arguments").filter(|a| a.named_child_count() == 0)?;
            let function = node.child_by_field_name("function").filter(|f| f.kind() == "field_expression")?;
            let receiver = subject(function.child_by_field_name("value")?, text)?;
            let method = text_of(&function.child_by_field_name("field")?, text);
            Some(if VIEWS.contains(&method) { receiver } else { format!("{receiver}.{method}") })
        }
        "reference_expression" => subject(node.child_by_field_name("value")?, text),
        "unary_expression" if node.child(0).is_some_and(|o| o.kind() == "*") => subject(node.named_child(0)?, text),
        "parenthesized_expression" => subject(node.named_child(0)?, text),
        _ => None,
    }
}

fn tag(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        "string_literal" | "raw_string_literal" => plain_string(node, text, "string_content"),
        "scoped_identifier" | "scoped_type_identifier" => variant(node, text),
        "tuple_struct_pattern" | "struct_pattern" => variant(node.child_by_field_name("type")?, text),
        _ => None,
    }
}

/// `Kind::Member`, from the last two segments of a path, where the compiler
/// would not catch a missed member (see the module's note).
fn variant(node: Node, text: &str) -> Option<String> {
    let written = text_of(&node, text);
    let mut segments = written.rsplit("::").map(str::trim);
    let member = segments.next()?;
    let kind = segments.next()?;
    // `Self::A` names a different enum in each impl.
    if kind == "Self" || !kind.starts_with(|c: char| c.is_ascii_uppercase()) || member.is_empty() {
        return None;
    }
    exhaustive(node, text).is_none_or(|e| !e).then(|| format!("{kind}::{member}"))
}

/// Whether the `match` holding `node` has no catch-all arm; `None` outside a `match`.
fn exhaustive(node: Node, text: &str) -> Option<bool> {
    let mut at = node.parent();
    while let Some(n) = at.filter(|n| n.kind() != "match_block") {
        // A comparison is not a match, whatever holds it.
        if matches!(n.kind(), "binary_expression" | "block" | "closure_expression") {
            return None;
        }
        at = n.parent();
    }
    let block = at?;
    let mut cursor = block.walk();
    let catch_all = block.named_children(&mut cursor).filter(|arm| arm.kind() == "match_arm").any(|arm| {
        let Some(pattern) = arm.child_by_field_name("pattern") else { return false };
        // A guard makes even `_` conditional.
        let guarded = pattern.child_by_field_name("condition").is_some();
        let catches = match pattern.named_child(0) {
            None => true,
            // `rest =>` binds what is left; `None =>` is a variant.
            Some(p) => {
                p.kind() == "identifier" && text_of(&p, text).starts_with(|c: char| c.is_lowercase() || c == '_')
            }
        };
        catches && !guarded
    });
    Some(!catch_all)
}

/// No tables (see the module's note).
fn entries(_: Node, _: &str) -> Vec<Entry> {
    Vec::new()
}

#[cfg(test)]
mod tests;
