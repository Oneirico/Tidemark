//! What one route may not be, judged from its method, its path and what its
//! handler does with the body. The word lists are short on purpose: a word
//! that is as often a noun (`build`, `report`, `export`, `search`) is on
//! none, and a rule adopters waive more than one time in ten is wrong and
//! goes (ADR-0001 §5).
use super::paths::{Segment, segments, words};
use crate::checks::finding::Severity;
use crate::lang::routes::{Body, Route};

/// Verbs the method already says, when a part of the path opens with one.
const READS: &[&str] = &["get", "fetch", "retrieve"];
const WRITES: &[&str] = &["create", "insert", "add", "update", "modify", "delete", "remove", "destroy"];

/// A noun that opens like a verb: `/add-ons`, `/get-started`.
const NOUNS: &[(&str, &str)] = &[("add", "on"), ("add", "ons"), ("add", "in"), ("add", "ins"), ("get", "started")];

/// Verbs that change something, whatever follows them. A GET under one is
/// `unsafe-get`. Not here: what a link in an e-mail or a page a payment
/// returns to is called (`verify`, `confirm`, `activate`, `unsubscribe`,
/// `cancel`, `reset`).
const CHANGES: &[&str] = &[
    "approve",
    "reject",
    "send",
    "resend",
    "submit",
    "publish",
    "unpublish",
    "enable",
    "disable",
    "start",
    "stop",
    "restart",
    "retry",
    "rerun",
    "execute",
    "revoke",
    "assign",
    "unassign",
    "restore",
    "deactivate",
    "terminate",
    "suspend",
];

/// What a GET reads about such a change (#234): `/publish-preview`,
/// `/restore-status`. Not after `WRITES`: `/update-status` changes the status.
const ABOUT: &[&str] = &["preview", "previews", "status", "state", "history", "date", "time"];

/// Other actions, and the adverbs that say one is repeated: an `action` after
/// an identifier.
const ACTIONS: &[&str] = &[
    "accept",
    "decline",
    "deny",
    "cancel",
    "redo",
    "undo",
    "activate",
    "unarchive",
    "confirm",
    "verify",
    "validate",
    "generate",
    "regenerate",
    "calculate",
    "compute",
    "apply",
    "dismiss",
    "resolve",
    "reopen",
    "refresh",
    "reset",
    "revert",
    "abort",
    "renew",
    "redeem",
    "acknowledge",
    "escalate",
    "promote",
    "demote",
    "attach",
    "detach",
    "connect",
    "disconnect",
    "unlink",
    "subscribe",
    "unsubscribe",
    "recover",
    "finish",
];
const ADVERBS: &[&str] = &["again", "now"];

/// One thing found on a route: `(rule, severity, what in the path, message)`.
pub struct Found {
    pub rule: &'static str,
    pub severity: Severity,
    /// The part of the path it is about; empty when it is the whole route.
    pub part: String,
    pub message: String,
}

fn found(rule: &'static str, severity: Severity, part: &str, message: String) -> Found {
    Found { rule, severity, part: part.to_owned(), message }
}

/// Everything wrong with `route`. `allow` holds the words the repository
/// takes in a path by design; `enforced` says every request is checked
/// against a description elsewhere.
pub fn judge(route: &Route, allow: &[String], enforced: bool) -> Vec<Found> {
    let name = format!("`{} {}`", route.method, route.path);
    let parts = segments(&route.path);
    let reads = matches!(route.method.as_str(), "GET" | "HEAD");
    let mut out = Vec::new();
    let mut after_param = false;
    for part in &parts {
        match part {
            Segment::Fixed(fixed) => out.extend(worded(&name, fixed, reads, after_param, allow)),
            Segment::Param(_) => after_param = true,
            Segment::Other => {}
        }
    }
    if route.method == "POST" && matches!(parts.last(), Some(Segment::Param(p)) if identifies(p)) {
        let message = format!(
            "{name} posts to one item, and a POST creates in a collection: what it does to the item is not said. Change it with PATCH or PUT, remove it with DELETE, or post to the collection of what this makes."
        );
        out.push(found("post-to-item", Severity::Low, "", message));
    }
    if route.path.len() > 1 && route.path.ends_with('/') {
        let message = format!(
            "{name} ends with a slash: to a client and to some routers that is another path than the one without. Drop it."
        );
        out.push(found("trailing-slash", Severity::Low, "", message));
    }
    out.extend(bodied(&name, route, reads, enforced));
    out
}

fn allowed(first: &str, part: &str, allow: &[String]) -> bool {
    allow.iter().any(|a| a.eq_ignore_ascii_case(first) || a.eq_ignore_ascii_case(part))
}

/// Whether the words open with the reading a GET already is; `/list` alone is a noun.
fn names_a_read(first: &str, words: usize) -> bool {
    READS.contains(&first) || (first == "list" && words > 1)
}

/// Whether the words are an action that is none of `CHANGES`.
fn is_action(first: &str, last: &str) -> bool {
    ACTIONS.contains(&first) || ADVERBS.contains(&last)
}

/// Whether a GET under these words reads about a change and makes none.
fn about_a_change(first: &str, last: &str) -> bool {
    CHANGES.contains(&first) && ABOUT.contains(&last)
}

/// What the words of one fixed part say.
fn worded(name: &str, part: &str, reads: bool, after_param: bool, allow: &[String]) -> Option<Found> {
    let words = words(part);
    let (first, last) = (words.first()?.as_str(), words.last()?.as_str());
    if allowed(first, part, allow) || (reads && about_a_change(first, last)) {
        return None;
    }
    let second = words.get(1).map_or("", String::as_str);
    let noun = NOUNS.contains(&(first, second));
    let writes = WRITES.contains(&first) && !noun;
    let changes = writes || CHANGES.contains(&first);
    let said = writes || (!noun && names_a_read(first, words.len()));
    let acts = changes || is_action(first, last);
    if reads && changes {
        let message = format!(
            "{name}: `{part}` names a change, and a GET must be safe to repeat, prefetch and crawl (RFC 9110 §9.2.1). Register it under the method that makes the change: POST, PUT, PATCH or DELETE."
        );
        return Some(found("unsafe-get", Severity::Medium, part, message));
    }
    if said {
        let message = format!(
            "{name}: `{part}` opens with `{first}`, which the method is there to say. Name the resource and let the method act on it: `GET /items`, `POST /items`, `PATCH /items/:id`, `DELETE /items/:id`."
        );
        return Some(found("crud-verb", Severity::Medium, part, message));
    }
    if after_param && acts {
        let message = format!(
            "{name}: `{part}` is an action in the path of a resource. Name what it makes (`POST …/approvals`, `POST …/builds` for another build) or set the state it leads to (`PATCH` with the new status). Where the API takes actions as paths by design, list the word in `allow`."
        );
        return Some(found("action", Severity::Low, part, message));
    }
    None
}

/// Whether a parameter names one item: `id`, `itemId`, `user_id`, `uuid`, `slug`.
fn identifies(param: &str) -> bool {
    let lower = param.to_ascii_lowercase();
    lower.ends_with("id") || lower == "slug"
}

fn bodied(name: &str, route: &Route, reads: bool, enforced: bool) -> Option<Found> {
    if reads && route.body != Body::Unread {
        let message = format!(
            "{name} reads the request body, which has no defined meaning on a GET (RFC 9110 §9.3.1): clients and proxies may drop it. Take the input from the query, or make the route a POST."
        );
        return Some(found("get-with-body", Severity::Medium, "", message));
    }
    let checked = route.checked || enforced;
    if !reads && route.body == Body::Passed && !checked {
        let message = format!(
            "{name} hands the request body on as it arrived: nothing in the registration or the handler checks it against a schema, so any shape a client sends goes in. Declare the body's schema on the route, or validate it before it is used."
        );
        return Some(found("unchecked-body", Severity::Medium, "", message));
    }
    None
}
