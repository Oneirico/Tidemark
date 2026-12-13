// The Action's registry step (#86): for each direct dependency above the mark
// — the binary's `newDependencies`, never the whole manifest — ask its
// registry whether it exists and when it was first released, and write the
// answers as SARIF the binary's `--import` ratchets. The binary reaches no
// network (ADR-0003 §2.4); this does, and sends nothing but a package's name
// in a URL: no token, no cookie, no file of the repository.
//
//   missing  the registry has no such package (or none it ever released):
//            a name made up, which is what slopsquatting registers
//   young    its first release is younger than `minAgeDays`
//
// A registry that does not answer (a timeout, a 5xx, a 429) is a warning and
// no finding: a gate must not go red because a registry is down.

export const DRIVER = "tidemark-registries";
const UA = "tidemark-registries (+https://github.com/Oneirico/Tidemark)";
const DAY = 86_400_000;

/** Go's module path as the proxy spells it: `!x` for an upper-case `X`. */
export const goEscape = (path) => path.replace(/[A-Z]/g, (c) => `!${c.toLowerCase()}`);

/** Versions in ascending semantic order, close enough for the first release. */
function semverAscending(versions) {
  const parts = (v) => v.replace(/^v/, "").split(/[-+]/)[0].split(".").map((n) => Number.parseInt(n, 10) || 0);
  return [...versions].sort((a, b) => {
    const [x, y] = [parts(a), parts(b)];
    for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
    return a.includes("-") - b.includes("-");
  });
}

// Each ecosystem: how to ask, and how to read the answer into
// `{ exists, first }` (first: an ISO time, or null when it has no release).
const ASK = {
  npm: async (get, name) => {
    const doc = await get(`https://registry.npmjs.org/${name.replace("/", "%2f")}`);
    if (doc === null) return { exists: false };
    const released = Object.keys(doc.versions ?? {}).length > 0;
    return { exists: released, first: released ? doc.time?.created ?? null : null };
  },
  PyPI: async (get, name) => {
    const doc = await get(`https://pypi.org/pypi/${encodeURIComponent(name)}/json`);
    if (doc === null) return { exists: false };
    const times = Object.values(doc.releases ?? {}).flat().map((f) => f.upload_time_iso_8601).filter(Boolean).sort();
    return { exists: times.length > 0, first: times[0] ?? null };
  },
  "crates.io": async (get, name) => {
    const doc = await get(`https://crates.io/api/v1/crates/${encodeURIComponent(name)}`);
    if (doc === null) return { exists: false };
    return { exists: true, first: doc.crate?.created_at ?? null };
  },
  Go: async (get, name) => {
    const base = `https://proxy.golang.org/${goEscape(name)}/@v`;
    const list = await get(`${base}/list`, "text");
    if (list === null) return { exists: false };
    const [lowest] = semverAscending(list.split("\n").map((v) => v.trim()).filter(Boolean));
    const info = await get(lowest ? `${base}/${lowest}.info` : `https://proxy.golang.org/${goEscape(name)}/@latest`);
    return { exists: info !== null, first: info?.Time ?? null };
  },
};

export const ECOSYSTEMS = Object.keys(ASK);

export class Unanswered extends Error {}

/** A GET through `fetchImpl`: the body, null for not found, else Unanswered. */
export function getter(fetchImpl = fetch, timeoutMs = 15_000) {
  return async (url, as = "json") => {
    let res;
    try {
      res = await fetchImpl(url, { headers: { "user-agent": UA, accept: "application/json" }, signal: AbortSignal.timeout(timeoutMs) });
    } catch (e) {
      throw new Unanswered(`${url}: ${e.message}`);
    }
    if (res.status === 404 || res.status === 410) return null;
    if (!res.ok) throw new Unanswered(`${url}: HTTP ${res.status}`);
    return as === "text" ? res.text() : res.json();
  };
}

/**
 * Ask about each dependency, one at a time (a pull request adds a handful).
 * Returns `{ results, warnings }`; a result is `{ dep, rule, message }`.
 */
export async function ask(deps, { get, now = Date.now(), minAgeDays = 30, skip = () => false }) {
  const results = [];
  const warnings = [];
  const seen = new Set();
  for (const dep of deps) {
    const id = `${dep.ecosystem}:${dep.name}`;
    if (!ASK[dep.ecosystem] || seen.has(`${id}|${dep.manifest}`) || skip(dep)) continue;
    seen.add(`${id}|${dep.manifest}`);
    let answer;
    try {
      answer = await ASK[dep.ecosystem](get, dep.name);
    } catch (e) {
      warnings.push(`${dep.ecosystem} did not answer for ${dep.name}: ${e.message}`);
      continue;
    }
    if (!answer.exists) {
      results.push({ dep, rule: "missing", message: `${dep.name} is not on ${dep.ecosystem}'s registry: a name made up, or one someone may register — check the name` });
      continue;
    }
    const age = answer.first ? Math.floor((now - Date.parse(answer.first)) / DAY) : null;
    if (age !== null && age < minAgeDays) {
      results.push({ dep, rule: "young", message: `${dep.name} was first released on ${dep.ecosystem} ${age} day(s) ago (${answer.first.slice(0, 10)}): a package that new has no history to trust — wait, or review its source` });
    }
  }
  return { results, warnings };
}

/** The answers as one SARIF 2.1.0 run, keyed by ecosystem and name, never a line. */
export function sarif(results) {
  return {
    version: "2.1.0",
    $schema: "https://json.schemastore.org/sarif-2.1.0.json",
    runs: [{
      tool: { driver: { name: DRIVER, rules: [
        { id: "missing", shortDescription: { text: "A new dependency its registry does not have" }, defaultConfiguration: { level: "error" } },
        { id: "young", shortDescription: { text: "A new dependency first released days ago" }, defaultConfiguration: { level: "warning" } },
      ] } },
      results: results.map(({ dep, rule, message }) => ({
        ruleId: rule,
        level: rule === "missing" ? "error" : "warning",
        message: { text: message },
        locations: [{ physicalLocation: { artifactLocation: { uri: encodeURI(dep.manifest) } } }],
        partialFingerprints: { [`${DRIVER}/v1`]: `${dep.ecosystem}:${dep.name}` },
      })),
    }],
  };
}
