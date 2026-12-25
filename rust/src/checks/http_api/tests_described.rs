//! `undescribed` and `mixed-case`: what is said of the repository's routes
//! together.
use serde_json::json;

use super::tests::found;

const ROUTES: &str = "app.get(\"/items\", async () => list());\n\
     app.post(\"/items\", async () => make());\n\
     app.get(\"/items/:id\", async () => one());\n";

const UNDESCRIBED: &str = "undescribed:undescribed:src/a.ts:1";

#[test]
fn routes_with_no_description_are_reported_once() {
    let more = "router.delete(\"/items/:id\", async () => drop());\n";
    let got = found(&[("src/b.ts", more), ("src/a.ts", ROUTES), ("docs/api.md", "# API\n")], json!({}));
    assert_eq!(got, [UNDESCRIBED]);
}

#[test]
fn a_description_under_any_of_its_names_passes() {
    for name in
        ["openapi.yaml", "api/openapi.json", "docs/swagger.yml", "spec/items.openapi.yaml", "swagger-output.json"]
    {
        assert_eq!(found(&[("src/a.ts", ROUTES), (name, "")], json!({})), [] as [&str; 0], "{name}");
    }
    // A name that only looks like one, and a document about one.
    for name in ["openapi.md", "src/swagger.ts", "api.yaml"] {
        assert_eq!(found(&[("src/a.ts", ROUTES), (name, "")], json!({})), [UNDESCRIBED], "{name}");
    }
    let named = json!({ "descriptions": ["api.yaml", "spec/**/*.tsp"] });
    assert_eq!(found(&[("src/a.ts", ROUTES), ("api.yaml", "")], named.clone()), [] as [&str; 0]);
    assert_eq!(found(&[("src/a.ts", ROUTES), ("spec/v1/main.tsp", "")], named), [] as [&str; 0]);
}

#[test]
fn a_package_that_generates_or_serves_the_description_passes() {
    for package in ["@fastify/swagger", "swagger-jsdoc", "swagger-ui-express", "@hono/zod-openapi", "tsoa"] {
        let setup = format!("import describe from \"{package}\";\napp.register(describe);\n");
        assert_eq!(found(&[("src/a.ts", ROUTES), ("src/app.ts", &setup)], json!({})), [] as [&str; 0], "{package}");
    }
    let required = "const swagger = require(\"@fastify/swagger\");\n";
    assert_eq!(found(&[("src/a.ts", ROUTES), ("src/app.js", required)], json!({})), [] as [&str; 0]);
    // A package that only sounds like one.
    let other = "import cors from \"@fastify/cors\";\nimport api from \"./api\";\n";
    assert_eq!(found(&[("src/a.ts", ROUTES), ("src/app.ts", other)], json!({})), [UNDESCRIBED]);
}

#[test]
fn a_probe_and_a_site_have_no_api_to_describe() {
    let probe = "app.get(\"/health\", async () => ok());\napp.get(\"/ready\", async () => ok());\n";
    assert_eq!(found(&[("src/a.ts", probe)], json!({})), [] as [&str; 0]);
    assert_eq!(found(&[("src/a.ts", probe)], json!({ "minRoutes": 2 })), [UNDESCRIBED]);
    let site = "app.get(\"/\", (req, res) => res.render(\"home\"));\n\
         app.get(\"/about\", (req, res) => res.render(\"about\"));\n\
         app.get(\"/posts\", (req, res) => res.render(\"posts\"));\n\
         app.get(\"/old\", (req, res) => res.redirect(\"/\"));\n";
    assert_eq!(found(&[("src/a.ts", site)], json!({})), [] as [&str; 0]);
    let tests = [("test/a.test.ts", ROUTES)];
    assert_eq!(found(&tests, json!({})), [] as [&str; 0]);
    assert_eq!(found(&[("src/a.ts", ROUTES)], json!({ "ignore": ["undescribed"] })), [] as [&str; 0]);
}

#[test]
fn the_parts_outside_the_case_most_are_in_are_found() {
    let routes = "app.get(\"/test-reviews\", async () => a());\n\
         app.get(\"/build-logs/:id\", async () => b());\n\
         app.get(\"/buildLogs/:id/lines\", async () => c());\n\
         app.get(\"/audit_trail\", async () => d());\n\
         app.get(\"/items\", async () => e());\n\
         app.get(\"/openapi_v1.json\", async () => f());\n";
    let got = found(&[("src/a.ts", routes), ("openapi.yaml", "")], json!({}));
    assert_eq!(
        got,
        [
            "mixed-case:GET /buildLogs/:id/lines|buildLogs:src/a.ts:3",
            "mixed-case:GET /audit_trail|audit_trail:src/a.ts:4",
        ]
    );
}

#[test]
fn one_case_whichever_it_is_passes() {
    for routes in [
        "app.get(\"/test-reviews\", async () => a());\napp.get(\"/build-logs/:buildId\", async () => b());\n",
        "app.get(\"/testReviews\", async () => a());\napp.get(\"/buildLogs/:build_id\", async () => b());\n",
        "app.get(\"/test_reviews\", async () => a());\napp.get(\"/build_logs/:buildId\", async () => b());\n",
    ] {
        assert_eq!(found(&[("src/a.ts", routes), ("openapi.yaml", "")], json!({})), [] as [&str; 0]);
    }
}
