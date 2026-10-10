import { test } from "node:test";
import assert from "node:assert/strict";
import { findings, rules } from "./helpers.mjs";

test("config-in-code: an env read that falls back to localhost, in every language", () => {
  const fs = findings({
    "a.ts": 'const u = process.env.SOLVE_URL ?? "http://127.0.0.1:8390";',
    "b.py": 'u = os.environ.get("SOLVE_URL", "http://127.0.0.1:8390")',
    "c.jl": 'u = get(ENV, "SOLVE_URL", "http://127.0.0.1:8390")',
    "d.sh": 'u="${SOLVE_URL:-http://127.0.0.1:8390}"',
  }, "config-in-code");
  assert.equal(fs.length, 4);
  assert.ok(fs.every((f) => f.rule === "env-default" && f.severity === "medium" && f.key === "SOLVE_URL"));
});

test("config-in-code: an environment-name default is fail-open", () => {
  const [f] = findings({ "a.py": 'env = os.environ.get("APP_ENV", "dev")' }, "config-in-code");
  assert.equal(f.rule, "env-default");
  assert.match(f.message, /fail-open/);
});

test("config-in-code: own domains are high, vendors low; namespaces, docs and templates are nothing", () => {
  const fs = findings({
    ".tidemark/config.json": { ownDomains: ["acme.io"] },
    "a.ts": [
      'const app = "https://app.acme.io/x";',
      'const api = "https://api.vendor.com";',
      'const ns = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";',
      'const doc = "https://github.com/acme/repo";',
      "const t = `https://${host}/v1`;",
      'const base = new URL(p, "http://x");',
      "// see https://app.acme.io in a comment",
    ].join("\n"),
  }, "config-in-code");
  assert.deepEqual(fs.map((f) => `${f.line}:${f.severity}`), ["1:high", "2:low"]);
});

test("config-in-code: credentials — literals caught, references and placeholders not", () => {
  const fs = findings({
    "a.ts": [
      'const password = "hunter22";',
      'const token = process.env.TOKEN ?? "";',
      'const apiKey = "__FROM_SECRET_STORE__";',
      'const url = "postgres://app:s3cret@db:5432/app";',
      'const url2 = `postgres://app:${pw}@db/app`;',
      'const tokenize = "porter";',
      'fetch(u, { credentials: "same-origin" });',
    ].join("\n"),
  }, "config-in-code");
  assert.deepEqual(rules(fs).filter((r) => r.startsWith("credential")), ["credential-literal@1", "credential-literal@4"]);
});

test("config-in-code: branching on an environment name", () => {
  const fs = findings({ "a.ts": 'if (process.env.NODE_ENV === "production") enable();' }, "config-in-code");
  assert.deepEqual(rules(fs), ["env-name-branch@1"]);
});

test("env: a read missing from the nearest .env.example; a declared one passes", () => {
  const fs = findings({
    "svc/.env.example": "DATABASE_URL=\n# OPTIONAL_FLAG=1\n",
    "svc/src/a.ts": "const a = process.env.DATABASE_URL; const b = process.env.OPTIONAL_FLAG; const c = process.env.SECRET_KEY;",
  }, "env");
  assert.deepEqual(fs.map((f) => `${f.rule}:${f.key}:${f.file}`), ["undeclared:SECRET_KEY:svc/.env.example"]);
});

test("env: with a boundary declared, a read outside it is a finding", () => {
  const fs = findings({
    ".env.example": "A=\n",
    ".tidemark/config.json": { checks: { env: { boundary: ["src/config.ts"] } } },
    "src/config.ts": "export const a = process.env.A;",
    "src/route.ts": "const a = process.env.A;",
  }, "env");
  assert.deepEqual(fs.map((f) => `${f.rule}:${f.file}`), ["outside-boundary:src/route.ts"]);
});

test("escape-hatches: comment hatches counted in comments only; .only is high; tests are scanned", () => {
  const fs = findings({
    "a.py": "x = 1  # noqa\ny = 2  # noqa: E501\nmsg = 'add # noqa to silence'\nz = f()  # type: ignore\n",
    "a.ts": 'const m = "use @ts-ignore";\n// @ts-ignore\nconst v = x as any;\n',
    "a.test.ts": "it.only('x', () => {});\n",
  }, "escape-hatches");
  assert.deepEqual(fs.map((f) => `${f.file}:${f.rule}:${f.severity}`).sort(), [
    "a.py:noqa-bare:medium", "a.py:noqa:low", "a.py:type-ignore-bare:medium",
    "a.test.ts:test-only:high", "a.ts:any:low", "a.ts:ts-ignore:medium",
  ]);
});

test("size: a long Python function and an over-limit file are measured findings", () => {
  const body = Array.from({ length: 6 }, (_, i) => `    x${i} = ${i}`).join("\n");
  const fs = findings({
    "a.py": `def long():\n${body}\n\ndef short():\n    return 1\n`,
    ".tidemark/config.json": { checks: { size: { maxFunctionLines: 4, maxFileLines: 5 } } },
  }, "size");
  assert.deepEqual(fs.map((f) => `${f.rule}:${f.key}:${f.measure}`), ["file:file:9", "function:long:7"]);
});

test("error-handling: broad + swallowed is high, documented is lower, a narrow `return None` is fine", () => {
  const fs = findings({
    "a.py": [
      "try:\n    a()\nexcept Exception:\n    pass",
      "try:\n    a()\nexcept Exception:  # optional cache, absence is normal\n    return None",
      "try:\n    a()\nexcept KeyError:\n    return None",
      "try:\n    a()\nexcept Exception as e:\n    log(e)\n    raise",
    ].join("\n"),
  }, "error-handling");
  assert.deepEqual(fs.map((f) => `${f.rule}@${f.line}:${f.severity}`), [
    "swallowed@3:high", "swallowed@7:medium", "broad-catch@15:medium",
  ]);
});

test("error-handling: empty catches in JS and Julia", () => {
  const fs = findings({
    "a.ts": "try { a(); } catch {}\np.catch(() => {});\nconst b = await r.json().catch(() => null);\ntry { a(); } catch (e) {\n}\ntry { a(); } catch (e) { log(e); }\n",
    "b.jl": "try\n  a()\ncatch\nend\n",
  }, "error-handling");
  assert.deepEqual(fs.map((f) => `${f.file}@${f.line}:${f.severity}`), ["a.ts@1:medium", "a.ts@2:medium", "a.ts@3:low", "a.ts@4:medium", "b.jl@3:medium"]);
});

test("layers: a forbidden import, written relative or bare, is caught where the rule applies", () => {
  const fs = findings({
    ".tidemark/config.json": { checks: { layers: { rules: [
      { name: "routes do not touch persistence", files: ["src/routes/**"], forbid: ["^@prisma/client$", "^src/db$"] },
    ] } } },
    "src/routes/a.ts": 'import { prisma } from "../db";\nimport x from "../services/x";\n',
    "src/routes/b.ts": 'import { PrismaClient } from "@prisma/client";\n',
    "src/services/x.ts": 'import { prisma } from "../db";\n',
    "app/routes/c.py": "from ..db import session\n",
  }, "layers");
  assert.deepEqual(fs.map((f) => `${f.file}@${f.line}`), ["src/routes/a.ts@1", "src/routes/b.ts@1"]);
});

test("escape-hatches: a pattern inside a string is text, not code (#9)", () => {
  const fs = findings({
    "a.test.ts": 'const fixture = { "x.test.ts": "it.only(1); const v = y as any;" };\nit.only("real", () => {});\n',
  }, "escape-hatches");
  assert.deepEqual(fs.map((f) => `${f.rule}@${f.line}`), ["test-only@2"]);
});
