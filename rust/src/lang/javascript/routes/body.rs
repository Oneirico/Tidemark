//! What a handler written in a registration does with the request body:
//! `req.body` (Express, Fastify), `ctx.request.body` (Koa), `c.req.json()`
//! (Hono), a `{ body }` taken from the request in the parameters, or a local
//! one of those was put in.
use tree_sitter::Node;

use crate::lang::gates::descendants;
use crate::lang::literals::items;
use crate::lang::routes::{Body, Route};
use crate::lang::text_of;

/// Calls that answer with a page or send the browser elsewhere.
const PAGE: &[&str] = &["render", "sendFile", "sendfile", "redirect", "view", "html"];

/// Calls that read the body off a request (Hono, the Fetch API's `Request`).
const READERS: &[&str] = &["json", "parseBody", "formData"];

/// What a call is on when it only reports or echoes what it is given.
const QUIET: &[&str] = &["console", "logger", "log", "json", "res", "reply", "response", "debug"];

/// What wraps a value without changing it.
const WRAPPERS: &[&str] = &[
    "as_expression",
    "satisfies_expression",
    "non_null_expression",
    "parenthesized_expression",
    "await_expression",
    "type_assertion",
];

/// Whether `source` (a middleware, a hook, a callee) names a validation.
pub(super) fn validating(source: &str) -> bool {
    let lower = source.to_ascii_lowercase();
    ["valid", "schema", "sanitiz", "celebrate", "parse", "assert", "zod", "decode", "coerce"]
        .iter()
        .any(|w| lower.contains(w))
}

struct Request<'s> {
    /// The first parameter's name, where it is one.
    name: Option<&'s str>,
    /// Locals that hold the body.
    aliases: Vec<&'s str>,
}

/// Fills in `route`'s `body`, `checked` and `page` from its `handler`.
pub(super) fn read(handler: Node, text: &str, route: &mut Route) {
    let Some(block) = handler.child_by_field_name("body") else { return };
    let mut request = request_of(handler, text);
    let nodes = descendants(block);
    for n in nodes.iter().filter(|n| n.kind() == "variable_declarator") {
        let local = held(*n, text, &request);
        request.aliases.extend(local);
    }
    for n in &nodes {
        if n.kind() == "call_expression" {
            let method = callee_property(*n, text);
            route.page |= method.is_some_and(|m| PAGE.contains(&m));
            // Hono's `c.req.valid("json")` is the body a validator let through.
            route.checked |= method == Some("valid");
        }
        if !is_body(*n, text, &request) {
            continue;
        }
        match seen(*n, text) {
            Some(Seen::Checked) => route.checked = true,
            Some(Seen::Is(body)) => route.body = route.body.max(body),
            None => {}
        }
    }
}

/// The local a declaration puts the body in: `const data = req.body`.
fn held<'s>(declarator: Node, text: &'s str, request: &Request) -> Option<&'s str> {
    let name = declarator.child_by_field_name("name").filter(|n| n.kind() == "identifier")?;
    let value = unwrapped(declarator.child_by_field_name("value")?);
    is_body(value, text, request).then(|| text_of(&name, text))
}

enum Seen {
    Checked,
    Is(Body),
}

/// The request as the handler's parameters name it.
fn request_of<'s>(handler: Node, text: &'s str) -> Request<'s> {
    let first = handler
        .child_by_field_name("parameter")
        .or_else(|| handler.child_by_field_name("parameters").and_then(|p| items(&p).into_iter().next()));
    let pattern = first.map(|f| f.child_by_field_name("pattern").unwrap_or(f));
    let mut request = Request { name: None, aliases: Vec::new() };
    match pattern {
        Some(p) if p.kind() == "identifier" => request.name = Some(text_of(&p, text)),
        Some(p) if p.kind() == "object_pattern" => {
            for item in items(&p) {
                let key = item.child_by_field_name("key").unwrap_or(item);
                let value = item.child_by_field_name("value").unwrap_or(item);
                if text_of(&key, text) == "body" && value.kind().contains("identifier") {
                    request.aliases.push(text_of(&value, text));
                }
            }
        }
        _ => {}
    }
    request
}

/// `node` without what wraps it: `(await x) as T` is `x`.
fn unwrapped(node: Node) -> Node {
    let mut at = node;
    while WRAPPERS.contains(&at.kind()) {
        let Some(inner) = items(&at).into_iter().next() else { break };
        at = inner;
    }
    at
}

fn callee_property<'s>(call: Node, text: &'s str) -> Option<&'s str> {
    let callee = call.child_by_field_name("function").filter(|f| f.kind() == "member_expression")?;
    callee.child_by_field_name("property").map(|p| text_of(&p, text))
}

/// Whether `node` is the request body: `req.body`, `ctx.request.body`,
/// `c.req.json()`, or a local that holds one.
fn is_body(node: Node, text: &str, request: &Request) -> bool {
    let on_request = |object: Node| match object.kind() {
        "identifier" => request.name == Some(text_of(&object, text)),
        "member_expression" => {
            let holder = object.child_by_field_name("object").filter(|o| o.kind() == "identifier");
            let part = object.child_by_field_name("property").map(|p| text_of(&p, text));
            holder.is_some_and(|h| request.name == Some(text_of(&h, text))) && matches!(part, Some("request" | "req"))
        }
        _ => false,
    };
    match node.kind() {
        "identifier" => {
            let declared = node.parent().is_some_and(|p| {
                p.kind() == "variable_declarator" && p.child_by_field_name("name").is_some_and(|n| n.id() == node.id())
            });
            !declared && request.aliases.contains(&text_of(&node, text))
        }
        "member_expression" => {
            let property = node.child_by_field_name("property").map(|p| text_of(&p, text));
            property == Some("body") && node.child_by_field_name("object").is_some_and(on_request)
        }
        "call_expression" => {
            let callee = node.child_by_field_name("function").filter(|f| f.kind() == "member_expression");
            // With an argument it answers: Hono's `c.json(data)` is the response.
            let bare = node.child_by_field_name("arguments").is_some_and(|a| items(&a).is_empty());
            bare && callee_property(node, text).is_some_and(|m| READERS.contains(&m))
                && callee.and_then(|c| c.child_by_field_name("object")).is_some_and(on_request)
        }
        _ => false,
    }
}

/// What is done with the body at `node`; none where it is written, called
/// (Koa's `ctx.body = …` and Hono's `c.body(…)` are the response) or only
/// put in a local, whose uses are judged instead.
fn seen(node: Node, text: &str) -> Option<Seen> {
    let mut at = node;
    let mut parent = at.parent()?;
    while WRAPPERS.contains(&parent.kind()) {
        at = parent;
        parent = at.parent()?;
    }
    let is = |field: &str| parent.child_by_field_name(field).is_some_and(|c| c.id() == at.id());
    Some(match parent.kind() {
        "arguments" => {
            let owner = parent.parent()?;
            let Some(callee) = owner.child_by_field_name("function").filter(|_| owner.kind() == "call_expression")
            else {
                return Some(Seen::Is(Body::Passed));
            };
            let source = text_of(&callee, text);
            let root = source.split(['.', '(', '?']).next().unwrap_or_default();
            if QUIET.contains(&root.to_ascii_lowercase().as_str()) {
                Seen::Is(Body::Read)
            } else if validating(source)
                || items(&parent).iter().any(|a| a.id() != at.id() && validating(text_of(a, text)))
            {
                // The callee, or what the body is given beside: `decode(ItemSchema, req.body)`.
                Seen::Checked
            } else {
                Seen::Is(Body::Passed)
            }
        }
        "spread_element" => Seen::Is(Body::Passed),
        "assignment_expression" if is("left") => return None,
        "call_expression" if is("function") => return None,
        "variable_declarator" if parent.child_by_field_name("name").is_some_and(|n| n.kind() == "identifier") => {
            return None;
        }
        _ => Seen::Is(Body::Read),
    })
}
