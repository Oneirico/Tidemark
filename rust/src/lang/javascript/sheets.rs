//! The CSS in a file's template strings (see ../styles.rs, `sheets`): one
//! tagged with what a style library exports, a JSX `<style>` element's, and
//! the `<style>` elements in a string of HTML. A tag is known by its import,
//! never by its name alone: any function can be called `css`.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::{Node, Tree};

use crate::lang::literals::items;
use crate::lang::modules::unquoted;
use crate::lang::stylesheet::embedded::{Embedded, Reach, Written};
use crate::lang::text::{each_node, inside};
use crate::lang::text_of;

/// Packages, or scopes of them, whose tags take CSS.
const LIBRARIES: &[&str] = &[
    "styled-components",
    "@emotion",
    "react-emotion",
    "@linaria",
    "linaria",
    "@compiled",
    "@mui",
    "@pigment-css",
    "@storybook/theming",
    "@xstyled",
    "astroturf",
    "goober",
    "next-yak",
    "solid-styled-components",
    "storybook/theming",
    "styled-jsx",
    "twin.macro",
];

/// Those that write a web component's own styles: what one defines is read in it.
const COMPONENTS: &[&str] = &["lit", "lit-element", "@lit", "@microsoft/fast-element"];

/// What they export that takes CSS; a default export does whatever it is called.
/// Lit's `html` does not: what it takes is read as any string of HTML is.
const TAGS: &[&str] = &["css", "styled", "keyframes", "createGlobalStyle", "injectGlobal", "default"];

static MAY_HOLD: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let all: Vec<String> = LIBRARIES.iter().chain(COMPONENTS).map(|l| regex::escape(l)).collect();
    Regex::new(&format!(r#"(?i)<style\b|["'](?:{})["'/]"#, all.join("|"))).ok()
});

pub(super) fn may_hold(text: &str) -> bool {
    text.contains('`') && MAY_HOLD.as_ref().is_some_and(|m| m.is_match(text))
}

pub(super) fn sheets(tree: &Tree, text: &str) -> Vec<Embedded> {
    // An import may stand below what uses it, so the names come first.
    let mut tags = BTreeMap::new();
    each_node(tree, |n| bind(n, text, &mut tags));
    let mut out = Vec::new();
    // A string read as a tag's, or an element's, is not read again as HTML.
    let mut taken = BTreeSet::new();
    // Where the library's template being read ends, and its reach: a string in
    // a `${…}` of it is CSS too, whatever helper it is given to.
    let mut around = (0, Reach::Package);
    each_node(tree, |n| match n.kind() {
        "call_expression" => {
            if let Some((template, reach)) = tagged(n, text, &tags) {
                taken.insert(template.id());
                around = (around.0.max(template.end_byte()), reach);
                out.extend(written(template, text).map(|w| w.library(reach)));
            }
        }
        "jsx_element" if is_style(n, text) => {
            for template in items(&n).into_iter().filter(|c| c.kind() == "jsx_expression").flat_map(|c| items(&c)) {
                if template.kind() == "template_string" && taken.insert(template.id()) {
                    out.extend(written(template, text).map(|w| w.element()));
                }
            }
        }
        "template_string" if taken.contains(&n.id()) => {}
        "template_string" if n.start_byte() < around.0 => out.extend(written(n, text).map(|w| w.library(around.1))),
        "template_string" => {
            out.extend(written(n, text).and_then(|w| w.page()));
        }
        _ => {}
    });
    out
}

/// Adds the names `node` gives a style library's tags.
fn bind<'t>(node: Node, text: &'t str, tags: &mut BTreeMap<&'t str, Reach>) {
    let bound = match node.kind() {
        "import_statement" => {
            let source = node.child_by_field_name("source").and_then(|s| reach_of(s, text));
            source.map(|reach| (reach, items(&node).into_iter().flat_map(imported).collect()))
        }
        "variable_declarator" => required(node, text),
        _ => None,
    };
    let Some((reach, names)) = bound else { return };
    let names = names.into_iter().filter(|(export, _)| export.is_none_or(|e| TAGS.contains(&text_of(&e, text))));
    tags.extend(names.map(|(_, local)| (text_of(&local, text), reach)));
}

/// What is exported, when it has a name, and what it is called here.
type Binding<'t> = (Option<Node<'t>>, Node<'t>);

/// `styled`, `* as emotion` and `{ css, keyframes as frames }` of an import's clause.
fn imported<'t>(clause: Node<'t>) -> Vec<Binding<'t>> {
    let named = |specifier: Node<'t>| {
        let export = specifier.child_by_field_name("name")?;
        Some((Some(export), specifier.child_by_field_name("alias").unwrap_or(export)))
    };
    let of = |part: Node<'t>| match part.kind() {
        "identifier" => vec![(None, part)],
        "namespace_import" => items(&part).into_iter().map(|n| (None, n)).collect(),
        "named_imports" => items(&part).into_iter().filter_map(named).collect(),
        _ => Vec::new(),
    };
    if clause.kind() == "import_clause" { items(&clause).into_iter().flat_map(of).collect() } else { Vec::new() }
}

/// `const styled = require("…").default`, `const { css: c } = require("…")`.
fn required<'t>(node: Node<'t>, text: &str) -> Option<(Reach, Vec<Binding<'t>>)> {
    let value = node.child_by_field_name("value")?;
    let call = if value.kind() == "member_expression" { value.child_by_field_name("object")? } else { value };
    let function = call.child_by_field_name("function").filter(|f| text_of(f, text) == "require");
    let argument = function.and_then(|_| items(&call.child_by_field_name("arguments")?).into_iter().next())?;
    let name = node.child_by_field_name("name")?;
    let property = |p: Node<'t>| match p.kind() {
        "shorthand_property_identifier_pattern" => Some((Some(p), p)),
        "pair_pattern" => Some((p.child_by_field_name("key"), p.child_by_field_name("value")?)),
        _ => None,
    };
    let names = match name.kind() {
        "object_pattern" => items(&name).into_iter().filter_map(property).collect(),
        _ => vec![(None, name)],
    };
    Some((reach_of(argument, text)?, names))
}

/// How far what the library `source` names defines can be read; none for any other package.
fn reach_of(source: Node, text: &str) -> Option<Reach> {
    let source = unquoted(&source, text);
    let is = |library: &&str| source.strip_prefix(library).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if COMPONENTS.iter().any(is) {
        return Some(Reach::File);
    }
    LIBRARIES.iter().any(is).then_some(Reach::Package)
}

/// The template a library's tag is given, however the tag is built:
/// `` css`…` ``, `` styled.a`…` ``, `` styled(Link).attrs({…})`…` ``.
fn tagged<'t>(call: Node<'t>, text: &str, tags: &BTreeMap<&str, Reach>) -> Option<(Node<'t>, Reach)> {
    let template = call.child_by_field_name("arguments").filter(|a| a.kind() == "template_string")?;
    let mut tag = call.child_by_field_name("function")?;
    while let Some(of) = match tag.kind() {
        "call_expression" => tag.child_by_field_name("function"),
        "member_expression" | "subscript_expression" => tag.child_by_field_name("object"),
        _ => None,
    } {
        tag = of;
    }
    tags.get(text_of(&tag, text)).map(|reach| (template, *reach))
}

/// `<style>`, the element: `<Style>` is a component of the file's own.
fn is_style(element: Node, text: &str) -> bool {
    let tag = element.child_by_field_name("open_tag").and_then(|t| t.child_by_field_name("name"));
    tag.is_some_and(|name| text_of(&name, text) == "style")
}

fn written(template: Node, text: &str) -> Option<Written> {
    let (from, to) = inside(&template, 1, 1)?;
    let holes = items(&template).into_iter().filter(|c| c.kind() == "template_substitution");
    let holes: Vec<Range<usize>> = holes.map(|h| h.byte_range()).collect();
    Some(Written::new(text, from..to, template.start_position().row, &holes))
}
