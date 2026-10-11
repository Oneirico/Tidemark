// The sweep's whole trust argument (#28): the App reads, and does nothing
// else. Checked against what GitHub reports on every run, before the first
// clone, so a permission added to the App later stops the sweep instead of
// quietly widening what it can do.
export const ALLOWED = Object.freeze({ contents: "read", metadata: "read" });

/** Every permission beyond read-only contents and metadata, as "name: level". */
export function excess(permissions) {
  return Object.entries(permissions ?? {})
    .filter(([name, level]) => ALLOWED[name] !== level)
    .map(([name, level]) => `${name}: ${level}`)
    .sort();
}
