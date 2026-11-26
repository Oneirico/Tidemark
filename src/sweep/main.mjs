// node src/sweep/main.mjs --org <org> [--out <dir>] [--repos a,b]
//                         [--tidemark <binary>] [--timeout <seconds>]
//
// Reads every repository the GitHub App can see in <org>, read-only, and
// writes one JSON report per repository plus index.json (#28). Each clone is
// scanned by the Tidemark binary (ADR-0003 §2.3): --tidemark, else
// TIDEMARK_BIN, else `tidemark` on PATH. Credentials come from the
// environment, which a workflow fills from the `sweep` environment only:
//
//   TIDEMARK_APP_ID           the App's id
//   TIDEMARK_APP_PRIVATE_KEY  its private key (PEM)
//   GITHUB_API_URL            the REST API root; Actions sets it
//
// Exit: 0 every repository scanned · 1 some failed (their entries say why) ·
//       2 usage, credentials, no working binary, or the App holds more than read-only.
import { realpathSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { sweep, SweepRefused, DEFAULT_TIMEOUT_MS } from "./sweep.mjs";
import { locate, version } from "./binary.mjs";

function parse(argv) {
  const a = { org: null, out: "tidemark-sweep", only: null, tidemark: undefined, timeoutMs: DEFAULT_TIMEOUT_MS };
  const rest = [...argv];
  while (rest.length) {
    const flag = rest.shift();
    const v = rest.shift();
    if (v === undefined || v.startsWith("--")) throw new Error(`${flag} needs a value`);
    if (flag === "--org") a.org = v;
    else if (flag === "--out") a.out = v;
    else if (flag === "--repos") a.only = v.split(",").map((s) => s.trim()).filter(Boolean);
    else if (flag === "--tidemark") a.tidemark = v;
    else if (flag === "--timeout") {
      const s = Number(v);
      if (!Number.isFinite(s) || s <= 0) throw new Error("--timeout must be a number of seconds above 0");
      a.timeoutMs = s * 1000;
    } else throw new Error(`unknown option "${flag}"`);
  }
  if (!a.org) throw new Error("sweep needs --org");
  return a;
}

function credentials(env) {
  const need = { appId: "TIDEMARK_APP_ID", privateKey: "TIDEMARK_APP_PRIVATE_KEY", apiUrl: "GITHUB_API_URL" };
  const values = Object.fromEntries(Object.entries(need).map(([k, name]) => [k, env[name]]));
  const missing = Object.keys(need).filter((k) => !values[k]);
  if (missing.length) throw new Error(`sweep needs ${missing.map((k) => need[k]).join(", ")} in the environment`);
  return values;
}

/** The whole sweep from its arguments; resolves to the exit code. */
export async function runSweep(argv, env = process.env) {
  let args, creds, tidemark;
  try {
    args = parse(argv);
    creds = credentials(env);
    const path = locate(args.tidemark, env);
    tidemark = { path, version: version(path) };
  } catch (e) {
    process.stderr.write(`tidemark: ${e.message}\n`);
    return 2;
  }
  try {
    const index = await sweep({ ...args, ...creds, tidemark, out: resolve(args.out), log: (m) => process.stderr.write(`${m}\n`) });
    const failed = index.repositories.filter((r) => r.error);
    process.stdout.write(`tidemark: swept ${index.repositories.length} repositories into ${args.out} with tidemark ${tidemark.version}` +
      `${failed.length ? `; ${failed.length} failed: ${failed.map((r) => r.repo).join(", ")}` : ""}\n`);
    return failed.length ? 1 : 0;
  } catch (e) {
    process.stderr.write(`tidemark: ${e instanceof SweepRefused ? "" : "sweep failed: "}${e.message}\n`);
    return 2;
  }
}

const isMain = () => {
  try {
    return Boolean(process.argv[1]) && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href;
  } catch {
    return false;
  }
};

if (isMain()) process.exitCode = await runSweep(process.argv.slice(2));
