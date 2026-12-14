// The fleet sweep (#28, ADR-0001 §2.3 mode 2): every repository the App can
// read, scanned as it stands on its default branch, one JSON each plus an
// index. Read-only end to end; refuses to start with anything more.
//
// It decides nothing (ADR-0003 §2.3): each clone is scanned by the Tidemark
// binary in its own process, so a config error or a crash in one repository
// is that repository's result, not the end of the sweep. This directory
// imports only node: built-ins and itself.
import { mkdtempSync, mkdirSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { appJwt, client, orgInstallation, mintToken, revokeToken, repositories } from "./github.mjs";
import { excess } from "./permissions.mjs";
import { shallowClone } from "./clone.mjs";
import { scanWith } from "./binary.mjs";

export class SweepRefused extends Error {}

export const DEFAULT_TIMEOUT_MS = 600_000;

function refuseUnlessReadOnly(permissions, what) {
  const extra = excess(permissions);
  if (extra.length) throw new SweepRefused(`${what} has more than read-only contents and metadata (${extra.join(", ")}); refusing to sweep`);
}

// A rule whose waiver rate passes this is likely wrong, not the code (ADR-0001 §5).
export const WAIVER_RATE_LIMIT = 0.1;

// How each repository uses the gate (#97), rolled up beside its totals: the
// findings it waives, and the rules it waives past the limit. A report from a
// binary without `rules` gives none.
const overWaived = (rules = {}) =>
  Object.entries(rules).filter(([, r]) => r.waiverRate > WAIVER_RATE_LIMIT).map(([id]) => id).sort();

const summary = (r) => r.report
  ? { repo: r.repo, sha: r.sha, adopted: r.adopted, exit: r.exit, files: r.report.files, totals: r.report.totals,
      waived: r.report.waived ?? 0, overWaived: overWaived(r.report.rules) }
  : { repo: r.repo, sha: r.sha, adopted: r.adopted, error: r.error };

function sweepOne(repo, token, { out, clone, scanRepo }) {
  const base = { repo: repo.full_name, branch: repo.default_branch };
  if (repo.archived) return { ...base, skipped: "archived" };
  const dir = mkdtempSync(join(tmpdir(), "tidemark-sweep-"));
  const root = join(dir, "repo");
  try {
    const sha = clone(repo.clone_url, root, token);
    // A repository's own config is honoured by the binary; one without it runs on defaults.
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
 * opts: { org, out, appId, privateKey, apiUrl, tidemark: { path, version },
 *         timeoutMs?, only?, log?, now?, fetchImpl?, clone?, scanRepo? }
 * (the last three are seams for tests).
 * Writes out/<repo>.json per repository and out/index.json; returns the index.
 */
export async function sweep(opts) {
  const log = opts.log ?? (() => {});
  const clone = opts.clone ?? shallowClone;
  const scanRepo = opts.scanRepo ?? scanWith(opts.tidemark.path, opts.timeoutMs ?? DEFAULT_TIMEOUT_MS);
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
    // `version` is the binary's: it is what scanned, and what a reader compares sweeps by.
    const index = { tool: "tidemark-sweep", version: opts.tidemark.version, org: opts.org,
      sweptAt: new Date(opts.now ?? Date.now()).toISOString(), permissions: minted.permissions, repositories: [] };
    for (const repo of repos) {
      log(`sweep: ${repo.full_name}`);
      index.repositories.push(sweepOne(repo, minted.token, { out: opts.out, clone, scanRepo }));
    }
    writeFileSync(join(opts.out, "index.json"), JSON.stringify(index, null, 2) + "\n");
    return index;
  } finally {
    await revokeToken(call, minted.token).catch((e) => log(`sweep: could not revoke the token, it expires within the hour: ${e.message}`));
  }
}
