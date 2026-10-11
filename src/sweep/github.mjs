// The GitHub App's side of the sweep: who it is (a JWT signed with its key),
// where it is installed, a short-lived token cut down to read-only, and the
// repositories that token can see. node:crypto signs; there is no SDK.
import { createSign } from "node:crypto";
import { ALLOWED } from "./permissions.mjs";

export class GitHubError extends Error {}

const b64url = (s) => Buffer.from(s).toString("base64url");

/** An App JWT (RS256), valid from a minute ago (clock skew) for ten minutes. */
export function appJwt(appId, privateKey, now = Date.now()) {
  const iat = Math.floor(now / 1000) - 60;
  const unsigned = `${b64url(JSON.stringify({ alg: "RS256", typ: "JWT" }))}.${b64url(JSON.stringify({ iat, exp: iat + 600, iss: String(appId) }))}`;
  return `${unsigned}.${createSign("RSA-SHA256").update(unsigned).sign(privateKey, "base64url")}`;
}

/** A REST caller bound to one API root. Errors name the call, never the credential. */
export function client(apiUrl, fetchImpl = fetch) {
  const root = apiUrl.replace(/\/+$/, "");
  return async (method, path, auth, body) => {
    const res = await fetchImpl(`${root}${path}`, {
      method,
      headers: {
        accept: "application/vnd.github+json", "x-github-api-version": "2022-11-28",
        "user-agent": "tidemark-sweep", authorization: auth,
        ...(body ? { "content-type": "application/json" } : {}),
      },
      body: body ? JSON.stringify(body) : undefined,
    });
    if (!res.ok) throw new GitHubError(`${method} ${path}: HTTP ${res.status} ${(await res.text()).slice(0, 200)}`);
    return res.status === 204 ? null : res.json();
  };
}

export const orgInstallation = (call, jwt, org) =>
  call("GET", `/orgs/${encodeURIComponent(org)}/installation`, `Bearer ${jwt}`);

// Asking for exactly the read-only set means the token cannot exceed it even
// if the installation was granted more; the caller still refuses that case.
export const mintToken = (call, jwt, installationId) =>
  call("POST", `/app/installations/${installationId}/access_tokens`, `Bearer ${jwt}`, { permissions: ALLOWED });

export const revokeToken = (call, token) => call("DELETE", "/installation/token", `token ${token}`);

export async function repositories(call, token) {
  const all = [];
  for (let page = 1; ; page++) {
    const r = await call("GET", `/installation/repositories?per_page=100&page=${page}`, `token ${token}`);
    all.push(...r.repositories);
    if (r.repositories.length < 100 || all.length >= r.total_count) return all;
  }
}
