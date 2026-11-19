// The subset of JSON Schema Tidemark's config needs, and nothing more: type,
// properties, additionalProperties (false, or a schema for every other key),
// required, items, enum, const,
// anyOf, minimum. One schema is both the validator's input and the file
// editors read (#13) — two copies would drift, and a typo in a check's
// settings would again fall back silently to the default.

const TYPES = {
  object: (v) => v !== null && typeof v === "object" && !Array.isArray(v),
  array: Array.isArray,
  string: (v) => typeof v === "string",
  integer: Number.isInteger,
  number: (v) => typeof v === "number" && Number.isFinite(v),
  boolean: (v) => typeof v === "boolean",
};

const show = (v) => JSON.stringify(v);

function anyOf(value, schema, path, at) {
  const fits = schema.anyOf.map((s) => validate(value, s, path));
  if (fits.some((e) => !e.length)) return [];
  // Report against the branch of the right type — the one the author meant.
  const typed = schema.anyOf.findIndex((s) => s.type && TYPES[s.type](value));
  return typed >= 0 ? fits[typed] : [`${at}: ${show(value)} is not allowed here`];
}

/** The first problem with the value itself (its type, enum, minimum), or null. */
function scalar(value, schema, at) {
  if (schema.type && !TYPES[schema.type](value)) return `${at}: must be ${schema.type === "integer" ? "an integer" : `a ${schema.type}`}`;
  if (schema.enum && !schema.enum.includes(value)) return `${at}: must be one of ${schema.enum.map(show).join(", ")}`;
  if (typeof schema.minimum === "number" && value < schema.minimum) return `${at}: must be at least ${schema.minimum}`;
  return null;
}

function member(k, v, schema, path) {
  const p = path ? `${path}.${k}` : k;
  const props = schema.properties ?? {};
  if (props[k]) return validate(v, props[k], p);
  if (schema.additionalProperties === false) return [`${p}: unknown setting`];
  if (typeof schema.additionalProperties === "object") return validate(v, schema.additionalProperties, p);
  return [];
}

function object(value, schema, path) {
  const errors = [];
  for (const k of schema.required ?? []) if (!(k in value)) errors.push(`${path ? `${path}.` : ""}${k}: is required`);
  for (const [k, v] of Object.entries(value)) errors.push(...member(k, v, schema, path));
  return errors;
}

/** Every problem with `value` against `schema`, as "path: message" strings. */
export function validate(value, schema, path = "") {
  const at = path || "(root)";
  if ("const" in schema) return value === schema.const ? [] : [`${at}: must be ${show(schema.const)}`];
  if (schema.anyOf) return anyOf(value, schema, path, at);
  const wrong = scalar(value, schema, at);
  if (wrong) return [wrong];
  if (schema.type === "array" && schema.items) return value.flatMap((item, i) => validate(item, schema.items, `${path}[${i}]`));
  if (schema.type === "object") return object(value, schema, path);
  return [];
}
