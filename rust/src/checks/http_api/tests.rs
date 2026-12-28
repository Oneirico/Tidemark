//! The rules of one route's method and path: each with a planted violation
//! and the nearest route that is right.
use serde_json::{Value, json};

use super::*;
use crate::checks::escape_hatches::testkit::repo;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

/// `rule:key:file:line` of each finding over `files`, the tree being them.
pub fn found(files: &[(&str, &str)], settings: Value) -> Vec<String> {
    let repo = repo(files);
    let sources: Vec<SourceFile> = files
        .iter()
        .filter_map(|(rel, text)| {
            let is_test = rel.contains(".test.") || rel.starts_with("test/");
            let (abs, pack) = (repo.0.join(rel), pack_of(rel)?);
            Some(SourceFile::new(abs, (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned()))
        })
        .collect();
    let mut tree: Vec<String> = files.iter().map(|(rel, _)| (*rel).to_owned()).collect();
    tree.sort();
    let settings = settings.as_object().cloned().unwrap_or_default();
    HttpApi.validate(&settings).unwrap();
    let ctx = Ctx { tree: &tree, ..Ctx::new(&repo.0, &sources) };
    let findings = HttpApi.run(&ctx, &settings).into_iter().filter_map(|o| match o {
        Output::Finding(f) => Some(f),
        _ => None,
    });
    findings.map(|f| format!("{}:{}:{}:{}", f.rule, f.key, f.file, f.line)).collect()
}

/// The findings of `routes`, one registration a line, in a described API.
pub fn of(routes: &str) -> Vec<String> {
    found(&[("src/api.ts", routes), ("openapi.yaml", "openapi: 3.1.0\n")], json!({}))
}

#[test]
fn a_verb_the_method_says_is_found_wherever_it_opens_a_part() {
    let got = of("app.get(\"/get-users\", async () => list());\n\
         app.post(\"/users/create\", async () => make());\n\
         app.delete(\"/api/delete-item/:id\", async () => drop());\n\
         app.post(\"/api/list-items\", async () => list());\n\
         app.put(\"/cart/add-item\", async () => add());\n");
    assert_eq!(
        got,
        [
            "crud-verb:GET /get-users|get-users:src/api.ts:1",
            "crud-verb:POST /users/create|create:src/api.ts:2",
            "crud-verb:DELETE /api/delete-item/:id|delete-item:src/api.ts:3",
            "crud-verb:POST /api/list-items|list-items:src/api.ts:4",
            "crud-verb:PUT /cart/add-item|add-item:src/api.ts:5",
        ]
    );
}

#[test]
fn a_noun_that_reads_like_a_verb_passes() {
    let got = of("app.get(\"/updates\", async () => news());\n\
         app.get(\"/add-ons\", async () => extras());\n\
         app.get(\"/get-started\", async () => guide());\n\
         app.get(\"/lists\", async () => lists());\n\
         app.get(\"/list\", async () => lists());\n\
         app.post(\"/builds\", async () => build());\n\
         app.post(\"/creators\", async () => creator());\n\
         app.get(\"/items/:id/removals\", async () => removals());\n");
    assert_eq!(got, [] as [&str; 0]);
}

#[test]
fn a_get_that_names_a_change_is_unsafe() {
    let got = of("app.get(\"/users/:id/delete\", async () => drop());\n\
         app.get(\"/api/approveOrder\", async () => approve());\n\
         app.head(\"/jobs/:id/restart\", async () => again());\n");
    assert_eq!(
        got,
        [
            "unsafe-get:GET /users/:id/delete|delete:src/api.ts:1",
            "unsafe-get:GET /api/approveOrder|approveOrder:src/api.ts:2",
            "unsafe-get:HEAD /jobs/:id/restart|restart:src/api.ts:3",
        ]
    );
}

#[test]
fn a_get_a_link_or_a_page_leads_to_passes() {
    // An e-mail's link and the page a payment returns to are GETs by nature.
    let got = of("app.get(\"/verify/:token\", async () => verify());\n\
         app.get(\"/checkout/cancel\", async () => back());\n\
         app.get(\"/unsubscribe\", async () => leave());\n\
         app.get(\"/starters\", async () => food());\n");
    assert_eq!(got, [] as [&str; 0]);
}

// A pilot's cases (#234), beside the changes they resemble.
#[test]
fn a_get_that_reads_about_a_change_passes_and_a_noun_that_is_changed_does_not_excuse_one() {
    let got = of("app.get(\"/items/:id/publish-preview\", async () => show());\n\
         app.get(\"/items/:id/restore-status\", async () => show());\n\
         app.get(\"/jobs/:id/start-time\", async () => show());\n");
    assert_eq!(got, [] as [&str; 0]);

    let got = of("app.get(\"/orders/:id/update-status\", async () => set());\n\
         app.get(\"/orders/:id/publish-order\", async () => publish());\n\
         app.post(\"/items/:id/publish-preview\", async () => make());\n");
    assert_eq!(
        got,
        [
            "unsafe-get:GET /orders/:id/update-status|update-status:src/api.ts:1",
            "unsafe-get:GET /orders/:id/publish-order|publish-order:src/api.ts:2",
            "action:POST /items/:id/publish-preview|publish-preview:src/api.ts:3",
        ]
    );
}

#[test]
fn an_action_after_an_identifier_is_found() {
    let got = of("app.post(\"/api/items/:id/build/again\", async () => rebuild());\n\
         app.post(\"/api/items/:id/test-review/approve\", async () => approve());\n\
         app.post(\"/orders/{orderId}/cancel\", async () => cancel());\n\
         app.patch(\"/users/:id/reset-password\", async () => reset());\n");
    assert_eq!(
        got,
        [
            "action:POST /api/items/:id/build/again|again:src/api.ts:1",
            "action:POST /api/items/:id/test-review/approve|approve:src/api.ts:2",
            "action:POST /orders/{orderId}/cancel|cancel:src/api.ts:3",
            "action:PATCH /users/:id/reset-password|reset-password:src/api.ts:4",
        ]
    );
}

#[test]
fn an_action_with_no_resource_before_it_and_a_noun_after_one_pass() {
    let got = of("app.post(\"/auth/refresh\", async () => refresh());\n\
         app.post(\"/password/reset\", async () => reset());\n\
         app.post(\"/items/:id/approvals\", async () => approve());\n\
         app.post(\"/items/:id/builds\", async () => build());\n\
         app.post(\"/items/:id/test-review\", async () => review());\n\
         app.post(\"/search\", async () => search());\n");
    assert_eq!(got, [] as [&str; 0]);
}

#[test]
fn a_word_the_repository_allows_passes() {
    let routes = "app.post(\"/items/:id/approve\", async () => approve());\n\
         app.post(\"/items/:id/reject\", async () => reject());\n\
         app.post(\"/getToken\", async () => token());\n";
    let files = [("src/api.ts", routes), ("openapi.yaml", "")];
    let got = found(&files, json!({ "allow": ["approve", "getToken"] }));
    assert_eq!(got, ["action:POST /items/:id/reject|reject:src/api.ts:2"]);
    let got = found(&files, json!({ "ignore": ["action"] }));
    assert_eq!(got, ["crud-verb:POST /getToken|getToken:src/api.ts:3"]);
}

#[test]
fn a_post_to_one_item_is_found() {
    let got = of("app.post(\"/api/items/:id\", async () => change());\n\
         router.post(\"/:itemId\", async () => change());\n\
         app.post(\"/users/:user_id\", async () => change());\n");
    assert_eq!(
        got,
        [
            "post-to-item:POST /api/items/:id:src/api.ts:1",
            "post-to-item:POST /:itemId:src/api.ts:2",
            "post-to-item:POST /users/:user_id:src/api.ts:3",
        ]
    );
}

#[test]
fn a_post_to_a_collection_or_to_what_is_no_item_passes() {
    let got = of("app.post(\"/api/items\", async () => make());\n\
         app.post(\"/items/:id/comments\", async () => comment());\n\
         app.post(\"/webhooks/:provider\", async () => hook());\n\
         app.post(\"/rpc/:method\", async () => call());\n\
         app.post(\"/files/*\", async () => put());\n\
         app.patch(\"/api/items/:id\", async () => change());\n\
         app.put(\"/api/items/:id\", async () => change());\n\
         app.delete(\"/api/items/:id\", async () => drop());\n");
    assert_eq!(got, [] as [&str; 0]);
}

#[test]
fn a_trailing_slash_is_found_and_the_root_passes() {
    let got = of("app.get(\"/items/\", async () => list());\n\
         router.get(\"/\", async () => list());\n\
         app.get(\"/items\", async () => list());\n");
    assert_eq!(got, ["trailing-slash:GET /items/:src/api.ts:1"]);
}

#[test]
fn a_finding_is_keyed_by_the_route_not_by_where_it_is() {
    let route = "app.post(\"/users/create\", async () => make());\n";
    let moved = format!("// a comment\n\n{route}");
    let key = |got: Vec<String>| got.first().unwrap().rsplitn(2, ':').last().unwrap().to_owned();
    assert_eq!(key(of(route)), key(of(&moved)));
    assert_ne!(of(route), of(&moved));
}

#[test]
fn settings_that_are_not_known_are_refused() {
    let check = |v: Value| HttpApi.validate(v.as_object().unwrap());
    assert!(
        check(json!({ "ignore": ["action"], "allow": ["approve"], "descriptions": ["a.yaml"], "minRoutes": 5 }))
            .is_ok()
    );
    assert!(check(json!({ "ignore": ["verbs"] })).unwrap_err().contains("verbs is not a rule"));
    assert!(check(json!({ "minRoutes": 0 })).unwrap_err().contains("at least 1"));
    assert!(check(json!({ "alow": [] })).unwrap_err().contains("unknown setting"));
    assert!(check(json!({ "allow": "approve" })).unwrap_err().contains("array of strings"));
}
