export async function proxy(req: Request, res: Response) {
  // ruleid: tidemark.ssrf-user-url-js
  const r = await fetch(req.query.target);
  const base = req.body.callback;
  // ruleid: tidemark.ssrf-user-url-js
  await fetch(`${base}/notify`, { method: "POST" });
  // ok: tidemark.ssrf-user-url-js
  await fetch(config.upstreamUrl);
  // ok: tidemark.ssrf-user-url-js
  await fetch(`${config.upstreamUrl}/items/${encodeURIComponent(String(req.params.id))}`);
  // ok: tidemark.ssrf-user-url-js
  const token = (await (await fetch(`${KC}/token`)).json()).access_token;
  // ok: tidemark.ssrf-user-url-js
  await fetch(`${KC}/admin/${token}`, { headers });
  return r;
}
