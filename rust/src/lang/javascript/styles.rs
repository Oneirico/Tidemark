//! The `styles` capability for JavaScript and TypeScript (see ../styles.rs).
//! A style object is one a reader knows is a style without running the code:
//! a JSX `style` (or `*Style`) attribute's, a binding named `*style`/`*styles`,
//! one typed `CSSProperties` or React Native's `ViewStyle`/`TextStyle`/
//! `ImageStyle`, a function returning that type, and `StyleSheet.create`'s.
use std::collections::BTreeMap;

use tree_sitter::{Node, Tree};

use crate::lang::styles::{Literal, StyleValue, Styles, camel};
use crate::lang::text::{each_node, inside};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Styles> = Some(&Styles { values });

fn values(tree: &Tree, text: &str) -> Vec<StyleValue> {
    // By the literal's first byte: a style nested in another (a `*Style`
    // binding inside a `style` attribute) is reached twice and counted once.
    let mut found: BTreeMap<usize, StyleValue> = BTreeMap::new();
    each_node(tree, |n| {
        for root in roots(n, text) {
            walk(root, None, text, &mut found);
        }
        if let Some(v) = attribute(n, text) {
            found.insert(n.start_byte(), v);
        }
    });
    found.into_values().collect()
}

/// The expressions `node` says are styles.
fn roots<'t>(node: Node<'t>, text: &str) -> Vec<Node<'t>> {
    match node.kind() {
        "jsx_attribute" => style_attribute(node, text),
        "variable_declarator" | "public_field_definition" | "field_definition" => declared(node, text),
        "pair" => {
            let named = node.child_by_field_name("key").is_some_and(|k| is_style_name(key_name(k, text).as_str()));
            if named { node.child_by_field_name("value").into_iter().collect() } else { Vec::new() }
        }
        "arrow_function" | "function_declaration" | "function_expression" | "method_definition" => {
            let typed = node.child_by_field_name("return_type").is_some_and(|t| is_style_type(text_of(&t, text)));
            if typed { returned(node) } else { Vec::new() }
        }
        "satisfies_expression" | "as_expression" => match children(node).as_slice() {
            [value, ty] if is_style_type(text_of(ty, text)) => vec![*value],
            _ => Vec::new(),
        },
        "call_expression" => sheet(node, text),
        _ => Vec::new(),
    }
}

/// `style={…}`, `labelStyle={…}`: the expression it is given.
fn style_attribute<'t>(node: Node<'t>, text: &str) -> Vec<Node<'t>> {
    match children(node).as_slice() {
        [name, value] if is_style_name(text_of(name, text)) && value.kind() == "jsx_expression" => children(*value),
        _ => Vec::new(),
    }
}

/// `const cardStyle = …`, `const panel: CSSProperties = …`, and a class's field so named or typed.
fn declared<'t>(node: Node<'t>, text: &str) -> Vec<Node<'t>> {
    let name = node.child_by_field_name("name").or_else(|| node.child_by_field_name("property"));
    let typed = node.child_by_field_name("type").is_some_and(|t| is_style_type(text_of(&t, text)));
    let named = name.is_some_and(|n| n.kind() != "object_pattern" && is_style_name(text_of(&n, text)));
    if typed || named { node.child_by_field_name("value").into_iter().collect() } else { Vec::new() }
}

/// `StyleSheet.create({…})`'s argument.
fn sheet<'t>(node: Node<'t>, text: &str) -> Vec<Node<'t>> {
    let callee = node.child_by_field_name("function").map(|f| text_of(&f, text)).unwrap_or_default();
    let sheet = callee == "StyleSheet.create" || callee.ends_with(".StyleSheet.create");
    if sheet { node.child_by_field_name("arguments").map(children).unwrap_or_default() } else { Vec::new() }
}

/// `<path stroke="#333">`, `stopColor={"rgb(0,0,0)"}`: an attribute that
/// names a colour, given a plain string. Only these: `href="#fade"` is an
/// anchor, however like a colour it reads.
fn attribute(node: Node, text: &str) -> Option<StyleValue> {
    if node.kind() != "jsx_attribute" {
        return None;
    }
    let [name, value] = children(node).try_into().ok()?;
    let name = text_of(&name, text);
    let value = if value.kind() == "jsx_expression" { children(value).into_iter().next()? } else { value };
    let colour = matches!(name, "fill" | "stroke" | "color") || name.ends_with("Color") || name.ends_with("-color");
    if !colour || value.kind() != "string" {
        return None;
    }
    let row = value.start_position().row;
    Some(StyleValue { property: camel(name), value: Literal::String(plain(value, text)?), row, attribute: true })
}

/// Every literal under a style expression, `property` being the key it is the
/// value of. A value that is a name, a member or a call is a token, and has
/// none: `padding: space(2)` passes, and so does what `space` is given.
fn walk(node: Node, property: Option<&str>, text: &str, found: &mut BTreeMap<usize, StyleValue>) {
    if let Some(p) = property
        && let Some(value) = literal(node, text)
    {
        let row = node.start_position().row;
        found.insert(node.start_byte(), StyleValue { property: p.to_owned(), value, row, attribute: false });
        return;
    }
    for (inner, key) in inside_style(node, property, text) {
        walk(inner, key.as_deref(), text, found);
    }
}

/// A number or a plain string, as written.
fn literal(node: Node, text: &str) -> Option<Literal> {
    match node.kind() {
        "number" => Some(Literal::Number(text_of(&node, text).to_owned())),
        "unary_expression" if is_negative_number(node, text) => Some(Literal::Number(text_of(&node, text).to_owned())),
        "string" | "template_string" => plain(node, text).map(Literal::String),
        _ => None,
    }
}

/// The expressions under `node` that are still the style, each with the key
/// it is the value of: an object's values under their keys; a ternary's
/// branches, an array's items and a function's returns under `property`.
fn inside_style<'t>(node: Node<'t>, property: Option<&str>, text: &str) -> Vec<(Node<'t>, Option<String>)> {
    let keep = |nodes: Vec<Node<'t>>| nodes.into_iter().map(|n| (n, property.map(str::to_owned))).collect();
    match node.kind() {
        "object" => children(node)
            .into_iter()
            .filter(|c| c.kind() == "pair")
            .filter_map(|pair| {
                let key = pair.child_by_field_name("key")?;
                Some((pair.child_by_field_name("value")?, Some(camel(&key_name(key, text)))))
            })
            .collect(),
        "ternary_expression" => keep(fields(node, &["consequence", "alternative"])),
        "binary_expression" if is_logical(node, text) => keep(fields(node, &["left", "right"])),
        "array" | "parenthesized_expression" | "satisfies_expression" | "as_expression" | "non_null_expression" => {
            keep(children(node))
        }
        "arrow_function" | "function_expression" => keep(returned(node)),
        // `mergeStyles({…}, extra)`: the objects it is given are styles too.
        "call_expression" if property.is_none() => {
            keep(node.child_by_field_name("arguments").map(children).unwrap_or_default())
        }
        _ => Vec::new(),
    }
}

fn fields<'t>(node: Node<'t>, names: &[&str]) -> Vec<Node<'t>> {
    names.iter().filter_map(|f| node.child_by_field_name(f)).collect()
}

/// What a function returns: its expression body, or each `return`'s value in
/// its block, not entering a nested function.
fn returned(node: Node) -> Vec<Node> {
    let Some(body) = node.child_by_field_name("body") else { return Vec::new() };
    if body.kind() != "statement_block" {
        return vec![body];
    }
    let mut out = Vec::new();
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        for child in children(n) {
            match child.kind() {
                "return_statement" => out.extend(children(child)),
                "arrow_function" | "function_expression" | "function_declaration" | "class_declaration" => {}
                _ => stack.push(child),
            }
        }
    }
    out
}

fn children(node: Node) -> Vec<Node> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).filter(|c| !c.is_extra()).collect()
}

/// `style`, `styles`, `rowStyle`, `cardStyles`: a name that says it holds styles.
fn is_style_name(name: &str) -> bool {
    let name = name.trim_end_matches('s');
    name == "style" || name.ends_with("Style") || name.ends_with("_style")
}

/// `CSSProperties`, `React.CSSProperties`, `Record<string, CSSProperties>`,
/// `StyleProp<ViewStyle>`.
fn is_style_type(annotation: &str) -> bool {
    ["CSSProperties", "ViewStyle", "TextStyle", "ImageStyle"].iter().any(|t| annotation.contains(t))
}

/// A key as written: `padding`, `"padding-top"`, `[KEY]` (a computed key reads as its text).
fn key_name(key: Node, text: &str) -> String {
    match key.kind() {
        "string" => plain(key, text).unwrap_or_default(),
        _ => text_of(&key, text).to_owned(),
    }
}

/// A string's contents when it has no interpolation.
fn plain(node: Node, text: &str) -> Option<String> {
    if children(node).iter().any(|c| c.kind() == "template_substitution") {
        return None;
    }
    let (from, to) = inside(&node, 1, 1)?;
    text.get(from..to).map(str::to_owned)
}

fn is_negative_number(node: Node, text: &str) -> bool {
    let operator = node.child_by_field_name("operator").map(|o| text_of(&o, text));
    let argument = node.child_by_field_name("argument");
    matches!(operator, Some("-" | "+")) && argument.is_some_and(|a| a.kind() == "number")
}

/// `dense && {…}`, `custom ?? 8`: either side may be the style.
fn is_logical(node: Node, text: &str) -> bool {
    let operator = node.child_by_field_name("operator").map(|o| text_of(&o, text));
    matches!(operator, Some("&&" | "||" | "??"))
}
