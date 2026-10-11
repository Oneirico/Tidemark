// The fleet sweep (#28, ADR-0001 §2.3 mode 2): every repository the App can
// read, scanned as it stands on its default branch, one JSON each plus an
// index. Read-only end to end; refuses to start with anything more.
import { mkdtempSync, mkdirSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { appJwt, client, orgInstallation, mintToken, revokeToken, repositories } from "./github.mjs";
import { excess } from "./permissions.mjs";
import { shallowClone } from "./clone.mjs";

const BIN = fileURLToPath(new URL("../../bin/tidemark.mjs", import.meta.url));

export class SweepRefused extends Error {}

// Each repository in its own process: a config error or a crash in one is
// that repository's result, not the end of the sweep.
export function scan(root) {
  const r = spawnSync(process.execPath, [BIN, "report", "--root", root, "--format", "json"],
    { encoding: "utf8", maxBuffer: 256 * 1024 * 1024, timeout: 600_000 });
  if (r.status !== 0) return { error: (r.stderr || r.error?.message || `exit ${r.status}`).trim().slice(0, 500) };
  return { report: JSON.parse(r.stdout) };
}

function refuseUnlessReadOnly(permissions, what) {
  const extra = excess(permissions);
  if (extra.length) throw new SweepRefused(`${what} has more than read-only contents and metadata (${extra.join(", ")}); refusing to sweep`);
}

const summary = (r) => r.report
  ? { repo: r.repo, sha: r.sha, adopted: r.adopted, files: r.report.files, totals: r.report.totals }
  : { repo: r.repo, sha: r.sha, adopted: r.adopted, error: r.error };

function sweepOne(repo, token, { out, clone = shallowClone, scanRepo = scan }) {
  const base = { repo: repo.full_name, branch: repo.default_branch };
  if (repo.archived) return { ...base, skipped: "archived" };
  const dir = mkdtempSync(join(tmpdir(), "tidemark-sweep-"));
  const root = join(dir, "repo");
  try {
    const sha = clone(repo.clone_url, root, token);
    // A repository's own config is honoured; one without it runs on defaults.
    const result = { ...base, sha, adopted: existsSync(join(root, ".tidemark", "config.json")), ...scanRepo(root) };
    if (result.report) result.report.root = repo.full_name;
    writeFileSync(join(out, `${repo.name}.json`), JSON.stringify(result, null, 2) + "\n");
    return summary(result);
  } catch (e) {
    return { ...base, error: e.message };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/**
 * opts: { org, out, appId, privateKey, apiUrl, version, only?, log?, now?,
 *         fetchImpl?, clone?, scanRepo? } (the last three are seams for tests).
 * Writes out/<repo>.json per repository and out/index.json; returns the index.
 */
export async function sweep(opts) {
  const log = opts.log ?? (() => {});
  const call = client(opts.apiUrl, opts.fetchImpl);
  const jwt = appJwt(opts.appId, opts.privateKey, opts.now);
  const installation = await orgInstallation(call, jwt, opts.org);
  refuseUnlessReadOnly(installation.permissions, `the App's installation on ${opts.org}`);
  const minted = await mintToken(call, jwt, installation.id);
  try {
    refuseUnlessReadOnly(minted.permissions, "the minted token");
    const wanted = (r) => !opts.only || opts.only.includes(r.name) || opts.only.includes(r.full_name);
    const repos = (await repositories(call, minted.token)).filter(wanted);
    mkdirSync(opts.out, { recursive: true });
    const index = { tool: "tidemark-sweep", version: opts.version, org: opts.org, sweptAt: new Date(opts.now ?? Date.now()).toISOString(),
      permissions: minted.permissions, repositories: [] };
    for (const repo of repos) {
      log(`sweep: ${repo.full_name}`);
      index.repositories.push(sweepOne(repo, minted.token, opts));
    }
    writeFileSync(join(opts.out, "index.json"), JSON.stringify(index, null, 2) + "\n");
    return index;
  } finally {
    await revokeToken(call, minted.token).catch((e) => log(`sweep: could not revoke the token, it expires within the hour: ${e.message}`));
  }
}
