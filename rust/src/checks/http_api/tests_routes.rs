//! What is a route and what is not, and what a handler does with the body.
use serde_json::json;

use super::tests::{found, of};

#[test]
fn every_way_of_registering_a_route_is_read() {
    let got = of("app.post<{ Params: { id: string } }>(\"/users/create\", async (req) => make());\n\
         router.route(\"/users/remove\").options(cors).all(jwt).post(auth, remove).put(replace);\n\
         fastify.route({ method: [\"POST\", \"PUT\"], url: \"/users/update\", handler: async (request) => change() });\n\
         server.route({\n  method: \"GET\",\n  path: \"/users/fetch\",\n  async handler(request, reply) { return all(); },\n});\n\
         router.post(\"/users/destroy\", auth, controller.destroy);\n\
         this.router.delete(`/users/delete`, [auth], drop);\n\
         router.get(\"/users/get\", all).post(\"/users/add\", make);\n");
    assert_eq!(
        got,
        [
            "crud-verb:POST /users/create|create:src/api.ts:1",
            "crud-verb:POST /users/remove|remove:src/api.ts:2",
            "crud-verb:PUT /users/remove|remove:src/api.ts:2",
            "crud-verb:POST /users/update|update:src/api.ts:3",
            "crud-verb:PUT /users/update|update:src/api.ts:3",
            "crud-verb:GET /users/fetch|fetch:src/api.ts:4",
            "crud-verb:POST /users/destroy|destroy:src/api.ts:9",
            "crud-verb:DELETE /users/delete|delete:src/api.ts:10",
            "crud-verb:GET /users/get|get:src/api.ts:11",
            "crud-verb:POST /users/add|add:src/api.ts:11",
        ]
    );
}

#[test]
fn a_request_that_looks_like_a_registration_passes() {
    // A client's call, a cache's loader with no path, a computed path, a
    // method of the class itself, and a `route` that is not Fastify's.
    let got = of("const users = await axios.get(\"/users/fetch\", config);\n\
         await client.post(\"/users/create\", body);\n\
         api.delete(\"/users/delete\", options);\n\
         cache.get(\"users:create\", async () => load());\n\
         app.get(`${base}/users/create`, async () => make());\n\
         this.get(\"/users/create\", () => make());\n\
         page.route(\"/users/create\", (r) => r.abort());\n\
         map.delete(\"/users/delete\");\n\
         client.get(\"/users/get\", opts).post(\"/users/add\", done);\n");
    assert_eq!(got, [] as [&str; 0]);
}

#[test]
fn a_mock_of_an_api_a_test_and_a_page_pass() {
    let mock = "import { http } from \"msw\";\nexport const handlers = [http.post(\"/users/create\", () => ok())];\n";
    let test = "app.post(\"/users/create\", async () => make());\n";
    let pages = "app.get(\"/posts/:id/delete\", (req, res) => res.render(\"confirm\"));\n\
         app.post(\"/posts/:id/delete\", (req, res) => { drop(req.params.id); res.redirect(\"/posts\"); });\n";
    // A site's form posts, their handlers named: the file sets a view engine.
    let site = "app.set(\"view engine\", \"pug\");\napp.post(\"/account/delete\", auth, account.postDelete);\n";
    let files = [
        ("src/mocks.ts", mock),
        ("test/api.test.ts", test),
        ("src/pages.ts", pages),
        ("src/site.js", site),
        ("openapi.json", "{}"),
    ];
    assert_eq!(found(&files, json!({})), [] as [&str; 0]);
    let views = "const views = require(\"koa-views\");\nrouter.post(\"/account/delete\", account.postDelete);\n";
    assert_eq!(found(&[("src/site.js", views), ("openapi.json", "{}")], json!({})), [] as [&str; 0]);
    // The same registration where no view engine is set is an API's.
    let api = "app.set(\"trust proxy\", 1);\napp.post(\"/account/delete\", auth, account.postDelete);\n";
    assert_eq!(found(&[("src/api.js", api), ("openapi.json", "{}")], json!({})).len(), 1);
}

#[test]
fn a_body_handed_on_unchecked_is_found_in_every_form() {
    let got = of("app.post(\"/api/items\", async (req) => store(deps, req.params.id, req.body));\n\
         app.put(\"/api/items/:id\", { preHandler: requirePerson }, async (request, reply) => { await save(request.body as Item); });\n\
         router.patch(\"/items/:id\", auth, async (req, res) => { const data = req.body; await db.update(data); res.json({}); });\n\
         router.post(\"/items\", async ({ body }, res) => res.json(await Item.create({ ...body })));\n\
         router.post(\"/things\", async (ctx) => { ctx.body = await things.insert(ctx.request.body); });\n\
         app.post(\"/notes\", async (c) => c.json(await notes.add(await c.req.json())));\n\
         app.post(\"/users\", function (req, res) { new User(req.body).save(); });\n\
         app.post(\"/typed\", { schema: { params: Params } }, async (req) => store(req.body));\n");
    assert_eq!(
        got,
        [
            "unchecked-body:POST /api/items:src/api.ts:1",
            "unchecked-body:PUT /api/items/:id:src/api.ts:2",
            "unchecked-body:PATCH /items/:id:src/api.ts:3",
            "unchecked-body:POST /items:src/api.ts:4",
            "unchecked-body:POST /things:src/api.ts:5",
            "unchecked-body:POST /notes:src/api.ts:6",
            "unchecked-body:POST /users:src/api.ts:7",
            "unchecked-body:POST /typed:src/api.ts:8",
        ]
    );
}

#[test]
fn a_body_that_is_checked_or_only_read_passes() {
    let got = of("app.post(\"/a\", { schema: { body: Item } }, async (req) => store(req.body));\n\
         app.post(\"/b\", { schema: itemSchema }, async (req) => store(req.body));\n\
         app.post(\"/c\", async (req) => store(ItemSchema.parse(req.body)));\n\
         app.post(\"/d\", validate(itemSchema), async (req, res) => res.json(await store(req.body)));\n\
         app.post(\"/e\", { preValidation: [validateItem] }, async (req) => store(req.body));\n\
         app.post(\"/f\", async (req) => { const { name } = req.body; return store(name); });\n\
         app.post(\"/g\", async (req) => store(req.body.name));\n\
         app.post(\"/h\", async (req, res) => { console.log(req.body); logger.info(req.body); res.json(req.body); });\n\
         app.post(\"/i\", auth, controller.create);\n\
         app.post(\"/j\", zValidator(\"json\", Item), async (c) => c.json(await store(c.req.valid(\"json\"))));\n\
         app.post(\"/k\", async (req) => { const input = assertItem(req.body); return store(input); });\n\
         app.post(\"/l\", async (ctx) => { ctx.body = await store(ctx.params.id); });\n\
         app.post(\"/m\", async (req) => store(other.body));\n\
         app.post(\"/n\", async (req) => store(fromBinary(SyncRequestSchema, req.body)));\n");
    assert_eq!(got, [] as [&str; 0]);
}

#[test]
fn a_package_that_checks_every_request_against_the_description_passes() {
    let routes = "app.post(\"/items\", async (req) => store(req.body));\n";
    let setup = "import * as OpenApiValidator from \"express-openapi-validator\";\napp.use(OpenApiValidator.middleware({ apiSpec }));\n";
    assert_eq!(found(&[("src/api.ts", routes), ("src/app.ts", setup)], json!({})), [] as [&str; 0]);
    assert_eq!(found(&[("src/api.ts", routes), ("openapi.yaml", "")], json!({})).len(), 1);
}

#[test]
fn a_get_that_reads_the_body_is_found() {
    let got = of("app.get(\"/items\", async (req) => search(req.body.filter));\n\
         router.get(\"/things\", async (ctx) => { ctx.body = await find(ctx.request.body); });\n\
         app.get(\"/notes\", async (c) => c.json(await find(await c.req.json())));\n");
    assert_eq!(
        got,
        [
            "get-with-body:GET /items:src/api.ts:1",
            "get-with-body:GET /things:src/api.ts:2",
            "get-with-body:GET /notes:src/api.ts:3",
        ]
    );
}

#[test]
fn a_get_that_writes_the_response_body_or_reads_the_query_passes() {
    // Koa's `ctx.body = …` and Hono's `c.body(…)` are the response.
    let got = of("router.get(\"/things\", async (ctx) => { ctx.body = await find(ctx.query); });\n\
         app.get(\"/empty\", (c) => c.body(null, 204));\n\
         app.get(\"/items\", async (req) => search(req.query));\n\
         app.get(\"/proxied\", async (req) => { const res = await fetch(url); return res.body; });\n\
         app.get(\"/clock\", (c) => c.json({ now: now() }));\n");
    assert_eq!(got, [] as [&str; 0]);
}
