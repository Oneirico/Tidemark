// Static only (#28): a shallow clone of the default branch and nothing else.
// No install, no build, no test, no submodules, no LFS smudge filter, and
// neither the user's nor the system's git config, so nothing in the cloned
// repository or on the runner gets to run code.
//
// The token reaches git through its environment (GIT_CONFIG_*), never the
// command line or the URL, so neither `ps` nor git's own messages show it.
import { spawnSync } from "node:child_process";

const git = (args, env) => spawnSync("git", args, { env, encoding: "utf8", timeout: 600_000 });

export function shallowClone(cloneUrl, dir, token) {
  const env = {
    PATH: process.env.PATH, GIT_TERMINAL_PROMPT: "0", GIT_LFS_SKIP_SMUDGE: "1",
    GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_CONFIG_COUNT: "1", GIT_CONFIG_KEY_0: "http.extraHeader",
    GIT_CONFIG_VALUE_0: `AUTHORIZATION: basic ${Buffer.from(`x-access-token:${token}`).toString("base64")}`,
  };
  const r = git(["clone", "--depth", "1", "--single-branch", "--no-tags", "--quiet", cloneUrl, dir], env);
  if (r.status !== 0) throw new Error(`git clone ${cloneUrl} failed: ${(r.stderr || r.error?.message || "").trim().slice(0, 300)}`);
  return git(["-C", dir, "rev-parse", "HEAD"], env).stdout.trim();
}
