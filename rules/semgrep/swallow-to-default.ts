export async function load(path: string) {
  // ruleid: tidemark.log-and-default-js
  try {
    return await read(path);
  } catch (e) {
    console.warn("could not read", path, e);
    return [];
  }
}

export async function loadStrict(path: string) {
  // ok: tidemark.log-and-default-js
  try {
    return await read(path);
  } catch (e) {
    console.error("could not read", path, e);
    throw e;
  }
}

export async function get(path: string) {
  // ok: tidemark.log-and-default-js
  try {
    return { ok: true, body: await read(path) };
  } catch (e) {
    log.error("read failed", path);
    return { ok: false, status: 502 };
  }
}
