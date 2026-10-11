// tidemark sweep --org <org> [--out <dir>] [--repos a,b]
//
// Reads every repository the GitHub App can see in <org>, read-only, and
// writes one JSON report per repository plus index.json (#28). Credentials
// come from the environment, which a workflow fills from the `sweep`
// environment only:
//
//   TIDEMARK_APP_ID           the App's id
//   TIDEMARK_APP_PRIVATE_KEY  its private key (PEM)
//   GITHUB_API_URL            the REST API root; Actions sets it
//
// Exit: 0 every repository scanned · 1 some failed (their entries say why) ·
//       2 usage, credentials, or the App holds more than read-only.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { sweep, SweepRefused } from "../sweep/sweep.mjs";

const VERSION = JSON.parse(readFileSync(new URL("../../package.json", import.meta.url), "utf8")).version;

function parse(argv) {
  const a = { org: null, out: "tidemark-sweep", only: null };
  const rest = [...argv];
  while (rest.length) {
    const flag = rest.shift();
    const v = rest.shift();
    if (v === undefined || v.startsWith("--")) throw new Error(`${flag} needs a value`);
    if (flag === "--org") a.org = v;
    else if (flag === "--out") a.out = v;
    else if (flag === "--repos") a.only = v.split(",").map((s) => s.trim()).filter(Boolean);
    else throw new Error(`unknown option "${flag}"`);
  }
  if (!a.org) throw new Error("sweep needs --org");
  return a;
}

function credentials() {
  const need = { appId: "TIDEMARK_APP_ID", privateKey: "TIDEMARK_APP_PRIVATE_KEY", apiUrl: "GITHUB_API_URL" };
  const values = {
    appId: process.env.TIDEMARK_APP_ID,
    privateKey: process.env.TIDEMARK_APP_PRIVATE_KEY,
    apiUrl: process.env.GITHUB_API_URL,
  };
  const missing = Object.keys(need).filter((k) => !values[k]);
  if (missing.length) throw new Error(`sweep needs ${missing.map((k) => need[k]).join(", ")} in the environment`);
  return values;
}

export async function runSweep(argv) {
  let args, creds;
  try {
    args = parse(argv);
    creds = credentials();
  } catch (e) {
    process.stderr.write(`tidemark: ${e.message}\n`);
    return 2;
  }
  try {
    const index = await sweep({ ...args, ...creds, out: resolve(args.out), version: VERSION, log: (m) => process.stderr.write(`${m}\n`) });
    const failed = index.repositories.filter((r) => r.error);
    process.stdout.write(`tidemark: swept ${index.repositories.length} repositories into ${args.out}` +
      `${failed.length ? `; ${failed.length} failed: ${failed.map((r) => r.repo).join(", ")}` : ""}\n`);
    return failed.length ? 1 : 0;
  } catch (e) {
    process.stderr.write(`tidemark: ${e instanceof SweepRefused ? "" : "sweep failed: "}${e.message}\n`);
    return 2;
  }
}
