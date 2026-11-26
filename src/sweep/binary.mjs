// The Tidemark binary, as the sweep runs it (ADR-0003 §2.3): found once,
// asked its version, then run once per clone. The sweep decides nothing about
// a repository; the binary does, and its JSON is the result.
//
// The binary runs on code nobody here reviewed, so it gets an argument vector
// (never a shell), a time limit, and an environment built from an allow-list:
// the App's key and the installation token stay in this process.
import { accessSync, constants, statSync } from "node:fs";
import { delimiter, isAbsolute, join, resolve } from "node:path";
import { spawnSync } from "node:child_process";

export class BinaryMissing extends Error {}

/** All the scan may see of the sweep's environment. */
export const CHILD_ENV = Object.freeze(["PATH", "LANG", "LC_ALL", "LC_CTYPE", "TZ", "TMPDIR"]);

export function childEnv(source = process.env) {
  return Object.fromEntries(CHILD_ENV.filter((k) => source[k] !== undefined).map((k) => [k, source[k]]));
}

const runnable = (p) => {
  try {
    accessSync(p, constants.X_OK);
    return statSync(p).isFile();
  } catch {
    return false;
  }
};

/** An explicit path (--tidemark, else TIDEMARK_BIN), else `tidemark` on PATH. */
export function locate(explicit, env = process.env) {
  const named = explicit ?? env.TIDEMARK_BIN;
  if (named) {
    const p = isAbsolute(named) ? named : resolve(named);
    if (!runnable(p)) throw new BinaryMissing(`the Tidemark binary ${p} does not exist or cannot be run`);
    return p;
  }
  for (const dir of (env.PATH ?? "").split(delimiter).filter(Boolean)) {
    const p = join(dir, "tidemark");
    if (runnable(p)) return p;
  }
  throw new BinaryMissing("no Tidemark binary: pass --tidemark <path>, set TIDEMARK_BIN, or put tidemark on PATH");
}

/** The binary's own `--version`, or a refusal: a sweep by an unknown build records nothing useful. */
export function version(bin) {
  const r = spawnSync(bin, ["--version"], { env: childEnv(), encoding: "utf8", timeout: 30_000 });
  const v = (r.stdout ?? "").trim();
  if (r.status !== 0 || !v) {
    throw new BinaryMissing(`${bin} --version failed: ${(r.stderr || r.error?.message || `exit ${r.status}`).trim().slice(0, 300)}`);
  }
  return v;
}

/**
 * One scan of one clone. Exit 0 is a report, 1 a report with findings above
 * the clone's own mark; anything else, a signal or the time limit is that
 * repository's failure, with what the binary said.
 */
export function scanWith(bin, timeoutMs) {
  return (root) => {
    const r = spawnSync(bin, ["report", "--format", "json", "--root", root],
      { env: childEnv(), encoding: "utf8", maxBuffer: 256 * 1024 * 1024, timeout: timeoutMs, killSignal: "SIGKILL" });
    if (r.error?.code === "ETIMEDOUT") return { error: `timed out after ${Math.round(timeoutMs / 1000)}s` };
    if (r.status !== 0 && r.status !== 1) {
      return { error: (r.stderr || r.error?.message || (r.signal ? `killed by ${r.signal}` : `exit ${r.status}`)).trim().slice(0, 500) };
    }
    try {
      return { exit: r.status, report: JSON.parse(r.stdout) };
    } catch {
      return { error: `exit ${r.status} without a JSON report: ${(r.stdout || r.stderr).trim().slice(0, 300)}` };
    }
  };
}
