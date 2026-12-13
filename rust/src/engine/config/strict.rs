//! `baseline` (#87): how `check` treats the committed mark. `strict` alone:
//! an entry that fell fails `check` until `tidemark baseline` lowers it.
use serde_json::Value;

/// `baseline`: how `check` treats the committed mark; `strict` alone for now.
pub(super) fn read_strict(value: &Value, errors: &mut Vec<String>) -> bool {
    let Some(fields) = value.as_object() else {
        errors.push("baseline: must be an object".to_owned());
        return false;
    };
    let mut strict = false;
    for (key, v) in fields {
        match (key.as_str(), v.as_bool()) {
            ("strict", Some(b)) => strict = b,
            ("strict", None) => errors.push("baseline.strict: must be true or false".to_owned()),
            _ => errors.push(format!("baseline.{key}: unknown setting")),
        }
    }
    strict
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::read_strict;

    fn read(text: &str) -> (bool, Vec<String>) {
        let mut errors = Vec::new();
        let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        (read_strict(&value, &mut errors), errors)
    }

    #[test]
    fn strict_is_off_unless_set_and_a_misspelling_is_refused() {
        assert_eq!(read(r#"{"strict": true}"#), (true, vec![]));
        assert_eq!(read(r#"{"strict": false}"#), (false, vec![]));
        assert_eq!(read("{}"), (false, vec![]));
        assert_eq!(read(r#"{"strict": "yes"}"#).1, ["baseline.strict: must be true or false"]);
        assert_eq!(read(r#"{"strickt": true}"#).1, ["baseline.strickt: unknown setting"]);
        assert_eq!(read("true").1, ["baseline: must be an object"]);
    }
}
