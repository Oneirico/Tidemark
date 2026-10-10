// What "configuration in code" looks like on one line. 12-factor III: config is
// everything that is likely to vary between deploys. Each rule is a regex plus
// a predicate so a reviewer can read what it catches without running it.

// Hosts that name no deploy: standards bodies, documentation, reserved names.
const NOT_A_DEPLOY_HOST = new RegExp("(?:^|\\.)(?:" + [
  "example\\.(?:com|org|net)", "[\\w-]+\\.(?:test|invalid|example|localhost)", "w3\\.org", "json-schema\\.org",
  "schema\\.org", "openapis\\.org", "ietf\\.org", "rfc-editor\\.org", "github\\.com", "githubusercontent\\.com",
  "npmjs\\.(?:com|org)", "pypi\\.org", "julialang\\.org", "mozilla\\.org", "spdx\\.org", "opensource\\.org",
  "creativecommons\\.org", "wikipedia\\.org", "purl\\.org", "apache\\.org", "12factor\\.net",
].join("|") + ")$", "i");
// XML namespaces and schema ids: identifiers shaped like URLs, never connected to.
const NAMESPACE_HOST = /^(?:schemas\.[\w.-]+|json\.schemastore\.org|[\w-]+\.github\.io|www\.w3\.org|xmlns\.[\w.-]+)$/i;
const LOOPBACK = /^(?:localhost|127\.\d+\.\d+\.\d+|0\.0\.0\.0|\[?::1\]?|host\.docker\.internal)$/i;
const PRIVATE_IP = /^(?:10\.\d+\.\d+\.\d+|192\.168\.\d+\.\d+|172\.(?:1[6-9]|2\d|3[01])\.\d+\.\d+)$/;

const URL_IN_STRING = /(["'`])((?:https?|wss?|postgres(?:ql)?|redis|amqp|mongodb|grpc|mysql):\/\/(?:[^/:"'`\s@]+(?::[^@"'`\s]*)?@)?([^/:"'`\s?#]+)(?::(\d+))?[^"'`\s]*)\1?/gi;
const BARE_LOOPBACK = /(["'`])((?:localhost|127\.0\.0\.1|0\.0\.0\.0)(?::\d+)?)\1/gi;
const URL_CREDENTIAL = /:\/\/[^/:@\s"'`]+:([^@\s"'`]+)@/;

// The key must END in the secret word: `token = …` holds one; `tokenize`,
// `TOKEN_HOST`, `token_key` and `credentials: "same-origin"` do not.
const SECRET_KEY = /(?:secret|passw(?:or)?d|passwd|pwd|token|api[_-]?key|private[_-]?key)$/i;
const QUOTED_ASSIGN = /["']?([A-Za-z_][\w-]*)["']?\s*(?::|=)\s*(["'`])([^"'`]{4,})\2(?!\s+in\b)/g;
const PLACEHOLDER = /^(?:__[A-Z0-9_]+__|<[^>]+>|changeme|change-me|x{4,}|\*+|redacted|dummy|placeholder|your[-_ ].*|none|null|undefined|bearer|basic)$/i;
// A value built from something else — `$VAR`, `${x}`, `{host}`, `%s`, `<x>` — is a reference.
const REFERENCE = /\$|\{[^}]*\}|%[sd]|<[^>]+>/;

const ENV_DEFAULT = {
  js: [
    /process\.env\.([A-Z][A-Z0-9_]*)\s*(?:\?\?|\|\|)\s*(["'`])(?<v>[^"'`]*)\2/g,
    /process\.env\[["']([A-Z][A-Z0-9_]*)["']\]\s*(?:\?\?|\|\|)\s*(["'`])(?<v>[^"'`]*)\2/g,
  ],
  py: [
    /(?:os\.environ|(?<![\w.])environ)\.get\(\s*["']([A-Z][A-Z0-9_]*)["']\s*,\s*(["'])(?<v>[^"']*)\2/g,
    /os\.getenv\(\s*["']([A-Z][A-Z0-9_]*)["']\s*,\s*(["'])(?<v>[^"']*)\2/g,
  ],
  jl: [/get\(\s*ENV\s*,\s*"([A-Z][A-Z0-9_]*)"\s*,\s*(")(?<v>[^"]*)"/g],
  sh: [/\$\{([A-Z][A-Z0-9_]*):?-(["']?)(?<v>[^}"']*)\2\}/g],
};

// Code that branches on the NAME of an environment. 12-factor: per-deploy
// values, not a code path per environment.
const ENV_NAME_VAR = "(?:NODE_ENV|APP_ENV|ENVIRONMENT|DEPLOY_ENV|STAGE|[A-Z]+_ENV)";
const ENV_NAMES = "(production|prod|staging|stage|pilot|dev|development|local|cloud|test)";
const ENV_NAME_BRANCH = new RegExp(
  `${ENV_NAME_VAR}\\b["'\\])]*\\s*(?:===?|!==?)\\s*["']${ENV_NAMES}["']|["']${ENV_NAMES}["']\\s*(?:===?|!==?)\\s*[\\w.\\[\\]"']*${ENV_NAME_VAR}`,
);

const ENDPOINT_SEVERITY = { own: "high", "private-ip": "high", loopback: "medium", service: "medium", vendor: "low" };

export function makeClassifier(ownDomains = []) {
  const own = ownDomains.length
    ? new RegExp(`(?:^|\\.)(?:${ownDomains.map((d) => d.replace(/\./g, "\\.")).join("|")})$`, "i")
    : null;
  return (host, port) => {
    if (LOOPBACK.test(host)) return "loopback";
    if (PRIVATE_IP.test(host)) return "private-ip";
    if (NAMESPACE_HOST.test(host) || NOT_A_DEPLOY_HOST.test(host)) return null;
    if (!host.includes(".")) return port ? "service" : null; // `http://x` is a URL-parsing base
    if (own?.test(host)) return "own";
    return "vendor";
  };
}

const mask = (v) => (v.length <= 4 ? "****" : `${v.slice(0, 2)}…(${v.length} chars)`);

function endpoints(line, classify) {
  const out = [];
  for (const m of line.matchAll(URL_IN_STRING)) {
    if (REFERENCE.test(m[3])) continue;
    const kind = classify(m[3], m[4]);
    if (!kind) continue;
    out.push({ rule: "endpoint-literal", severity: ENDPOINT_SEVERITY[kind], key: m[2], message: `${kind} endpoint in code: ${m[2]}` });
  }
  for (const m of line.matchAll(BARE_LOOPBACK)) {
    out.push({ rule: "endpoint-literal", severity: "medium", key: m[2], message: `loopback address in code: ${m[2]}` });
  }
  return out;
}

function credentials(line) {
  const out = [];
  const u = URL_CREDENTIAL.exec(line);
  if (u && !PLACEHOLDER.test(u[1]) && !REFERENCE.test(u[1])) {
    out.push({ rule: "credential-literal", severity: "high", key: "url-credential", message: "credentials embedded in a URL" });
  }
  for (const m of line.matchAll(QUOTED_ASSIGN)) {
    const [, key, , value] = m;
    if (!SECRET_KEY.test(key)) continue;
    if (PLACEHOLDER.test(value) || REFERENCE.test(value) || /^[A-Z][A-Z0-9_]+$/.test(value)) continue;
    if (value.trim().split(/\s+/).length > 2) continue; // prose: a message, not a value
    out.push({ rule: "credential-literal", severity: "high", key, message: `${key} is assigned a literal (${mask(value)})` });
  }
  return out;
}

function envDefaults(line, lang) {
  const out = [];
  for (const re of ENV_DEFAULT[lang] ?? []) {
    for (const m of line.matchAll(re)) {
      const [name, v] = [m[1], m.groups.v];
      if (/(?:^|_)(?:ENV|ENVIRONMENT|STAGE)$/.test(name) && /^(?:dev|development|local|test)$/i.test(v)) {
        out.push({ rule: "env-default", severity: "medium", key: name,
          message: `${name} falls back to "${v}": a deploy that forgets it runs in ${v} mode (fail-open)` });
        continue;
      }
      const isEndpoint = /:\/\/|^localhost\b|^127\.|^0\.0\.0\.0|^[\w-]+(?:\.[\w-]+)+:\d+$/.test(v);
      const isCred = SECRET_KEY.test(name) && v !== "" && !PLACEHOLDER.test(v) && !REFERENCE.test(v);
      if (!isEndpoint && !isCred) continue;
      out.push({ rule: "env-default", severity: isCred ? "high" : "medium", key: name,
        message: `${name} falls back to ${isCred ? "a literal credential" : `"${v}"`} when unset; a missing setting should fail, not guess` });
    }
  }
  return out;
}

function envNameBranch(line) {
  const m = ENV_NAME_BRANCH.exec(line);
  if (!m) return [];
  const name = m[1] ?? m[2];
  return [{ rule: "env-name-branch", severity: "low", key: name,
    message: `branches on the environment name "${name}"; prefer a setting for the behaviour itself` }];
}

/** Every finding on one comment-blanked line. */
export function scanLine(line, lang, classify) {
  const found = [...envDefaults(line, lang), ...credentials(line), ...envNameBranch(line)];
  // An env-default already reports its fallback endpoint; don't count it twice.
  if (!found.some((f) => f.rule === "env-default")) found.push(...endpoints(line, classify));
  return found;
}

/**
 * Domains that look like the organisation's own: a registrable domain (last
 * two labels — approximate, and only ever a suggestion) seen in code under at
 * least two different subdomains, the shape of `app.x.com` + `auth.x.com`.
 * A vendor's API usually appears under one host; a product under several.
 */
// Cloud and certificate vendors serve many subdomains to everyone; never ours.
const SHARED_PLATFORMS = new Set([
  "amazonaws.com", "googleapis.com", "google.com", "azure.com", "windows.net", "microsoft.com",
  "microsoftonline.com", "cloudflare.com", "letsencrypt.org", "digitaloceanspaces.com", "heroku.com",
]);

export function suggestOwnDomains(lines) {
  const classify = makeClassifier([]);
  const subdomains = new Map();
  for (const line of lines) {
    for (const m of line.matchAll(URL_IN_STRING)) {
      const host = m[3].toLowerCase();
      if (REFERENCE.test(host) || classify(host, m[4]) !== "vendor") continue;
      const labels = host.split(".");
      if (labels.length < 3) continue;
      const domain = labels.slice(-2).join(".");
      if (!subdomains.has(domain)) subdomains.set(domain, new Set());
      subdomains.get(domain).add(labels.slice(0, -2).join("."));
    }
  }
  return [...subdomains].filter(([d, subs]) => subs.size >= 2 && !SHARED_PLATFORMS.has(d)).map(([d]) => d).sort();
}
