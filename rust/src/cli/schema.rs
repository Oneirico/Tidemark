//! `tidemark schema`: the JSON Schema of `.tidemark/config.json`, pretty, as
//! committed in `schema/config.schema.json`.
use crate::engine::schema::config_schema;

pub(super) fn text() -> String {
    // A `Value` with string keys always serialises; the default is never seen.
    let mut out = serde_json::to_string_pretty(&config_schema()).unwrap_or_default();
    out.push('\n');
    out
}
