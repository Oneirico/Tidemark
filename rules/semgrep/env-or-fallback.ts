const raw = process.env.CONTROL_PLANE_URL;
// ruleid: tidemark.env-fallback-assigned-js
export const cp = raw ?? "http://127.0.0.1:8395";
const level = process.env.LOG_LEVEL;
// ok: tidemark.env-fallback-assigned-js
export const lvl = level ?? "info";
