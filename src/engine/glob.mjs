// A small glob: `**` crosses directories, `*` and `?` do not. Enough for the
// path lists a config names; not a shell. Patterns are matched against a
// repository-relative path with forward slashes.

const cache = new Map();

export function globToRegExp(glob) {
  let re = "";
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i];
    if (c === "*") {
      if (glob[i + 1] === "*") {
        // `**/` matches zero or more whole directories; a trailing `**` matches the rest.
        const slash = glob[i + 2] === "/";
        re += slash ? "(?:.*/)?" : ".*";
        i += slash ? 2 : 1;
      } else {
        re += "[^/]*";
      }
    } else if (c === "?") {
      re += "[^/]";
    } else {
      re += c.replace(/[.+^${}()|[\]\\]/g, "\\$&");
    }
  }
  return new RegExp(`^${re}$`);
}

/** Whether `path` matches any of `globs`. A glob with no slash matches a basename anywhere. */
export function matchesAny(path, globs = []) {
  for (const g of globs) {
    const pattern = g.includes("/") ? g : `**/${g}`;
    if (!cache.has(pattern)) cache.set(pattern, globToRegExp(pattern));
    if (cache.get(pattern).test(path)) return true;
  }
  return false;
}
