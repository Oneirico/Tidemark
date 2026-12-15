#!/usr/bin/env node
// A stand-in for `gh`, as scripts/release-cut.mjs calls it: GitHub's releases
// and one release-build run, kept in $GH_STATE. An argument it does not know fails.
import { readFileSync, writeFileSync } from "node:fs";

const args = process.argv.slice(2);
const state = JSON.parse(readFileSync(process.env.GH_STATE, "utf8"));
const save = () => writeFileSync(process.env.GH_STATE, JSON.stringify(state));
const say = (value) => process.stdout.write(typeof value === "string" ? `${value}\n` : JSON.stringify(value));
const has = (...words) => words.every((w) => args.includes(w));
const fields = () =>
  Object.fromEntries(args.flatMap((a, i) => (/^-[fF]$/.test(args[i - 1] ?? "") ? [a.split(/=(.*)/s).slice(0, 2)] : [])));
const url = args.find((a) => /^(repos\/|https:)/.test(a)) ?? "";
const release = (id) => state.releases.find((r) => String(r.id) === id);

state.log.push(args.join(" "));
save();
if (has("repo", "view")) say("o/t");
else if (has("run", "list", "ci.yml")) say([{ databaseId: 1, status: "completed", conclusion: state.ci }]);
else if (has("run", "view")) say(state.run);
else if (/\/actions\/runs\/\d+$/.test(url)) say({ path: ".github/workflows/release-build.yml", head_branch: "main", head_sha: state.built });
else if (has("release", "view")) say(`https://example.invalid/${args[2]}`);
else if (has("--paginate")) say([state.releases]);
else if (/\/releases\/assets\//.test(url)) process.stdout.write(state.bytes[url.split("/").at(-1)]);
else if (has("-X", "POST") && url.startsWith("https://uploads.")) {
  const [, id, name] = /releases\/(\d+)\/assets\?name=(.+)$/.exec(url);
  const assetId = `${id}-${name}`;
  state.bytes[assetId] = readFileSync(args[args.indexOf("--input") + 1], "utf8");
  release(id).assets.push({ id: assetId, name });
} else if (has("-X", "POST") && url.endsWith("/releases")) {
  state.releases.push({ id: 900, tag_name: fields().tag_name, draft: true, prerelease: false, body: "", assets: [] });
  say({ id: 900 });
} else if (has("-X", "PATCH")) {
  const f = fields();
  Object.assign(release(url.split("/").at(-1)), {
    tag_name: f.tag_name, draft: f.draft === "true", prerelease: f.prerelease === "true", make_latest: f.make_latest,
    body: readFileSync(f.body.slice(1), "utf8"),
  });
} else if (/\/releases\/tags\//.test(url)) say(state.releases.find((r) => !r.draft && r.tag_name === url.split("/").at(-1)));
else if (/\/releases\/\d+$/.test(url)) say(release(url.split("/").at(-1)));
else {
  process.stderr.write(`gh stand-in: ${args.join(" ")}\n`);
  process.exit(1);
}
save();
