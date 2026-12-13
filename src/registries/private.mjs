// Which dependencies come from somewhere other than the public registry: a
// path, a git URL or a workspace member; a private npm scope, a Python index
// of the repository's own, a Cargo registry named per dependency, a Go
// module GOPRIVATE covers or `replace` points elsewhere. The public registry
// not having one of those is no finding, and its name is not sent there. Read from the repository's own
// files and the runner's Go settings; never from the network.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const read = (root, rel) => {
  try {
    return readFileSync(join(root, rel), "utf8");
  } catch {
    return "";
  }
};
const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** A name as a pattern that any of `-`, `_` and `.` matches where it has one. */
const spelled = (name) => name.split(/[-_.]/).map(escape).join("[-_.]");

/** A `*` glob over a whole name. */
export const globMatch = (glob, name) => new RegExp(`^${glob.split("*").map(escape).join(".*")}$`).test(name);

/** Go's GOPRIVATE rule: a pattern matches a leading run of the path's elements. */
export function goPrivate(patterns, path) {
  const elems = path.split("/");
  return patterns.some((p) => {
    const want = p.split("/");
    return want.length <= elems.length && want.every((w, i) => globMatch(w, elems[i]));
  });
}

/** The npm scopes an `.npmrc` sends elsewhere, and whether all of it goes elsewhere. */
function npmrc(text) {
  const scopes = new Set();
  let elsewhere = false;
  for (const line of text.split("\n").map((l) => l.trim())) {
    const scoped = /^(@[^:\s]+):registry\s*=/.exec(line);
    if (scoped) scopes.add(scoped[1]);
    else if (/^registry\s*=/.test(line) && !/registry\.npmjs\.org/.test(line)) elsewhere = true;
  }
  return { scopes, elsewhere };
}

const NPM_FIELDS = ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"];
// A version that is no registry's under this name: `file:`, `link:`,
// `workspace:`, a git or tarball URL, a GitHub `owner/repo`, an `npm:` alias.
const NPM_ELSEWHERE = /^(file:|link:|workspace:|portal:|npm:|git\+|git:|github:|gitlab:|bitbucket:|https?:|[^@\s/]+\/)/;

function npmSpec(text, name) {
  try {
    const json = JSON.parse(text);
    return NPM_FIELDS.map((f) => json[f]?.[name]).find((v) => typeof v === "string") ?? "";
  } catch {
    return "";
  }
}

const PER_ECOSYSTEM = {
  npm: (dep, text, root) => {
    if (NPM_ELSEWHERE.test(npmSpec(text, dep.name))) return true;
    const dir = dirname(dep.manifest);
    const rcs = [".npmrc", dir === "." ? null : join(dir, ".npmrc")].filter(Boolean).map((r) => npmrc(read(root, r)));
    const scope = dep.name.startsWith("@") ? dep.name.split("/")[0] : null;
    return rcs.some((rc) => rc.elsewhere || (scope && rc.scopes.has(scope)));
  },
  // An index of its own, or a direct reference (`name @ git+https://…`).
  PyPI: (dep, text) => /index-url|\[\[tool\.poetry\.source\]\]|\[\[tool\.uv\.index\]\]/.test(text) ||
    new RegExp(`["'\\s]${spelled(dep.name)}(\\[[^\\]]*\\])?\\s*@\\s*\\S`, "i").test(`\n${text}`),
  "crates.io": (dep, text) => {
    const n = spelled(dep.name);
    const from = "\\b(registry|path|git)\\s*=";
    return new RegExp(`^\\s*"?${n}"?\\s*=.*${from}`, "m").test(text) ||
      new RegExp(`dependencies\\.${n}\\][^\\[]*${from}`).test(text);
  },
  Go: (dep, text, _root, env) => {
    const patterns = [env.GOPRIVATE, env.GONOPROXY].filter(Boolean).join(",").split(",").map((p) => p.trim()).filter(Boolean);
    return goPrivate(patterns, dep.name) || new RegExp(`^\\s*(replace\\s+)?${escape(dep.name)}(\\s+v\\S+)?\\s+=>`, "m").test(text);
  },
};

/** A `skip(dep)` for `ask`: what `ignore` names, and what comes from elsewhere. */
export function privateSources(root, ignore = [], env = process.env) {
  const texts = new Map();
  return (dep) => {
    if (ignore.some((g) => globMatch(g, dep.name))) return true;
    if (!texts.has(dep.manifest)) texts.set(dep.manifest, read(root, dep.manifest));
    return PER_ECOSYSTEM[dep.ecosystem]?.(dep, texts.get(dep.manifest), root, env) ?? false;
  };
}
