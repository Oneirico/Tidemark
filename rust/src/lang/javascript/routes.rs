//! The `routes` capability for JavaScript and TypeScript (see ../routes.rs):
//! what Fastify, Express, Koa's router and Hono call a registration.
//!
//! - `x.get("/path", …, handler)`, and `post`, `put`, `patch`, `delete`,
//!   `head`: a path that opens with `/`, and last a function. A
//!   handler named rather than written is a route only on a receiver named
//!   as one (`app`, `router`, `server`, `fastify`): `client.get("/x", opts)`
//!   is a request, not a route;
//! - `x.route("/path").get(handler).post(handler)`, as Express chains them;
//! - `x.route({ method, url, handler })`, as Fastify declares one.
//!
//! A file that loads a mocking library registers someone else's API, and none
//! of its own. In a file that sets a view engine or loads one, a handler named rather than
//! written is taken to render a page, as the ones written there do. Not read: decorators, routes by file name, and a path that is
//! computed.
use tree_sitter::{Node, Tree};

use super::literals::contents;
use super::mcp::{loaded, pair};
use crate::lang::literals::items;
use crate::lang::routes::{Body, Route, Routes, Served, method_of};
use crate::lang::text::each_node;
use crate::lang::text_of;

mod body;

pub(in crate::lang) static CAP: Option<&Routes> = Some(&Routes { served });

/// Packages that generate or serve an OpenAPI description, by a part of
/// their name: `@fastify/swagger`, `swagger-jsdoc`, `@nestjs/swagger`,
/// `@hono/zod-openapi`, `@ts-rest/open-api`, `@scalar/express-api-reference`.
const DESCRIBE: &[&str] = &["swagger", "openapi", "open-api", "redoc", "@scalar/", "tsoa", "express-zod-api"];

/// Packages that check each request against the description.
const ENFORCE: &[&str] = &[
    "express-openapi-validator",
    "openapi-backend",
    "fastify-openapi-glue",
    "express-openapi",
    "openapi-enforcer",
    "exegesis",
    "@hono/zod-openapi",
    "express-zod-api",
    "tsoa",
    "@ts-rest/",
];

/// Packages that stand in for an API in tests and demos.
const MOCK: &[&str] = &["msw", "nock", "miragejs", "fetch-mock", "axios-mock-adapter", "supertest"];

/// Packages that render pages: a file that loads one serves a site.
const VIEWS: &[&str] =
    &["koa-views", "@koa/ejs", "koa-ejs", "@fastify/view", "express-handlebars", "hbs", "pug", "ejs", "nunjucks"];

/// What a receiver is called where routes are registered on it.
const RECEIVERS: &[&str] = &["app", "router", "server", "fastify", "instance", "routes"];

fn served(tree: &Tree, text: &str) -> Served {
    let loaded: Vec<String> = loaded(tree, text).iter().map(|s| s.to_ascii_lowercase()).collect();
    let any = |parts: &[&str]| loaded.iter().any(|s| parts.iter().any(|p| s.contains(p)));
    let mut out = Served { routes: Vec::new(), describes: any(DESCRIBE), enforces: any(ENFORCE) };
    if loaded.iter().any(|s| MOCK.iter().any(|m| s == m || s.strip_prefix(m).is_some_and(|r| r.starts_with('/')))) {
        return out;
    }
    let mut found = Vec::new();
    let mut site = loaded.iter().any(|s| VIEWS.contains(&s.as_str()));
    each_node(tree, |n| {
        if n.kind() == "call_expression" {
            site |= sets_views(n, text);
            found.extend(registered(n, text).into_iter().map(|r| (n.end_byte(), r)));
        }
    });
    for (_, (written, route)) in &mut found {
        route.page |= site && !*written;
    }
    // A chain is met from its last call inwards: where each call ends is the
    // order they are written in.
    found.sort_by_key(|(end, _)| *end);
    out.routes = found.into_iter().map(|(_, (_, r))| r).collect();
    out
}

/// `app.set("view engine", "pug")`: the file serves a site.
fn sets_views(call: Node, text: &str) -> bool {
    let method = call.child_by_field_name("function").and_then(|f| f.child_by_field_name("property"));
    let first = call.child_by_field_name("arguments").and_then(|a| items(&a).into_iter().next());
    method.is_some_and(|m| text_of(&m, text) == "set")
        && first.and_then(|f| string(f, text)).is_some_and(|s| s == "view engine")
}

/// The routes `call` registers, each with whether its handler is written there.
fn registered(call: Node, text: &str) -> Vec<(bool, Route)> {
    let parts = (|| {
        let callee = call.child_by_field_name("function").filter(|f| f.kind() == "member_expression")?;
        let args = items(&call.child_by_field_name("arguments")?);
        Some((callee.child_by_field_name("object")?, callee.child_by_field_name("property")?, args))
    })();
    let Some((object, property, args)) = parts else { return Vec::new() };
    let name = text_of(&property, text);
    if name == "route" {
        return declared(&args, text).unwrap_or_default().into_iter().map(|r| (true, r)).collect();
    }
    let Some(method) = method_of(name) else { return Vec::new() };
    called(method, object, &args, text).into_iter().collect()
}

/// `x.get("/path", …, handler)` and `x.route("/path").get(…, handler)`.
fn called(method: &str, object: Node, args: &[Node], text: &str) -> Option<(bool, Route)> {
    let (path, rest, chained) = match chain(object, text) {
        Some(path) => (path, args, true),
        None => (string(*args.first()?, text)?, args.get(1..)?, false),
    };
    let (handler, between) = rest.split_last()?;
    let written = is_function(handler);
    let named = matches!(handler.kind(), "identifier" | "member_expression" | "call_expression" | "array");
    // Named, it is a route only where the receiver says so.
    let registers = written || (named && (chained || receiver(object, text)));
    if !registers || !path.starts_with('/') || object.kind() == "this" {
        return None;
    }
    let mut route = Route {
        method: method.to_owned(),
        path,
        row: handler.parent().map_or(0, |a| a.start_position().row),
        body: Body::Unread,
        checked: between.iter().any(|a| checks(*a, text)),
        page: false,
    };
    if written {
        body::read(*handler, text, &mut route);
    }
    Some((written, route))
}

/// The path of the `x.route("/path")` a chain of methods hangs on.
fn chain(object: Node, text: &str) -> Option<String> {
    let callee = object.child_by_field_name("function").filter(|_| object.kind() == "call_expression")?;
    let name = callee.child_by_field_name("property").map(|p| text_of(&p, text))?;
    if name == "route" {
        return string(*items(&object.child_by_field_name("arguments")?).first()?, text);
    }
    // `all` and `options` hang on the same chain without being one of its routes.
    let link = method_of(name).is_some() || matches!(name, "all" | "options");
    link.then(|| chain(callee.child_by_field_name("object")?, text)).flatten()
}

/// `x.route({ method: "POST", url: "/path", schema, handler })`.
fn declared(args: &[Node], text: &str) -> Option<Vec<Route>> {
    let object = args.first().filter(|a| a.kind() == "object" && args.len() == 1)?;
    let path = string(pair(*object, "url", text).or_else(|| pair(*object, "path", text))?, text)?;
    let handler = pair(*object, "handler", text).or_else(|| {
        let named = |m: &Node| m.child_by_field_name("name").is_some_and(|n| text_of(&n, text) == "handler");
        items(object).into_iter().find(|m| m.kind() == "method_definition" && named(m))
    })?;
    let method = pair(*object, "method", text)?;
    let methods: Vec<String> = match method.kind() {
        "array" => items(&method).into_iter().filter_map(|m| string(m, text)).collect(),
        _ => string(method, text).into_iter().collect(),
    };
    let mut route = Route {
        method: String::new(),
        path,
        row: object.start_position().row,
        body: Body::Unread,
        checked: checks(*object, text),
        page: false,
    };
    if is_function(&handler) || handler.kind() == "method_definition" {
        body::read(handler, text, &mut route);
    }
    let known = methods.iter().filter_map(|m| method_of(&m.to_ascii_lowercase()));
    Some(known.map(|m| Route { method: m.to_owned(), ..route.clone() }).collect())
}

/// Whether `object` is named as what routes are registered on: `app`,
/// `this.router`, `apiRouter`, or a registration on one, as Koa's router
/// chains them (`router.get(…).post(…)`).
fn receiver(object: Node, text: &str) -> bool {
    let leaf = match object.kind() {
        "member_expression" => object.child_by_field_name("property"),
        "identifier" => Some(object),
        "call_expression" => {
            let callee = object.child_by_field_name("function").filter(|f| f.kind() == "member_expression");
            let method = callee.and_then(|c| c.child_by_field_name("property")).map(|p| text_of(&p, text));
            let on = callee.and_then(|c| c.child_by_field_name("object"));
            return method.and_then(method_of).is_some() && on.is_some_and(|o| receiver(o, text));
        }
        _ => None,
    };
    let name = leaf.map(|l| text_of(&l, text).to_ascii_lowercase()).unwrap_or_default();
    RECEIVERS.iter().any(|r| name.ends_with(r))
}

/// Whether an argument before the handler checks the body: an options object
/// with a `schema` that has a `body` (one named elsewhere is taken to have
/// it) or a hook that validates, or a middleware that does.
fn checks(arg: Node, text: &str) -> bool {
    if arg.kind() != "object" {
        return body::validating(text_of(&arg, text));
    }
    if let Some(schema) = pair(arg, "schema", text) {
        return schema.kind() != "object" || pair(schema, "body", text).is_some();
    }
    items(&arg).into_iter().filter(|p| p.kind() == "pair").any(|p| {
        let key = p.child_by_field_name("key").map(|k| text_of(&k, text)).unwrap_or_default();
        let hook = !matches!(key, "handler" | "url" | "path" | "method");
        hook && p.child_by_field_name("value").is_some_and(|v| body::validating(text_of(&v, text)))
    })
}

fn is_function(node: &Node) -> bool {
    matches!(node.kind(), "arrow_function" | "function_expression" | "function")
}

/// A string's contents; none for anything computed.
fn string(node: Node, text: &str) -> Option<String> {
    matches!(node.kind(), "string" | "template_string").then(|| contents(node, text)).flatten()
}
