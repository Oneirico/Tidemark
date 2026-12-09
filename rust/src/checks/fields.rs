//! Reading a check's settings into types: each problem is one line naming the
//! setting (`rules[0].match: …`); the engine prefixes the check.
use serde_json::{Map, Value};

pub(in crate::checks) type Object = Map<String, Value>;

/// Collects every problem, so a config is fixed in one pass, not one a run.
#[derive(Default)]
pub(in crate::checks) struct Problems(Vec<String>);

impl Problems {
    pub(in crate::checks) fn add(&mut self, at: &str, problem: &str) {
        self.0.push(format!("{at}: {problem}"));
    }

    pub(in crate::checks) fn into_result<T>(self, value: T) -> Result<T, String> {
        if self.0.is_empty() { Ok(value) } else { Err(self.0.join("\n")) }
    }

    /// Refuses a key outside `known`: a misspelt setting must not fall back
    /// silently to its default.
    pub(in crate::checks) fn unknown(&mut self, object: &Object, known: &[&str], at: &str) {
        for key in object.keys().filter(|k| !known.contains(&k.as_str())) {
            self.add(&join(at, key), "unknown setting");
        }
    }

    pub(in crate::checks) fn string(&mut self, object: &Object, key: &str, at: &str) -> Option<String> {
        let value = object.get(key)?;
        let s = value.as_str().map(str::to_owned);
        if s.is_none() {
            self.add(&join(at, key), "must be a string");
        }
        s
    }

    pub(in crate::checks) fn strings(&mut self, object: &Object, key: &str, at: &str) -> Option<Vec<String>> {
        let value = object.get(key)?;
        let list: Option<Vec<String>> =
            value.as_array().and_then(|a| a.iter().map(|v| v.as_str().map(str::to_owned)).collect());
        if list.is_none() {
            self.add(&join(at, key), "must be an array of strings");
        }
        list
    }

    /// A required list with at least one entry.
    pub(in crate::checks) fn required(&mut self, object: &Object, key: &str, at: &str) -> Vec<String> {
        match self.strings(object, key, at) {
            Some(list) if !list.is_empty() => list,
            Some(_) => {
                self.add(&join(at, key), "must not be empty");
                Vec::new()
            }
            None if object.contains_key(key) => Vec::new(),
            None => {
                self.add(&join(at, key), "is required");
                Vec::new()
            }
        }
    }

    /// One of `allowed`, as written.
    pub(in crate::checks) fn one_of(
        &mut self,
        object: &Object,
        key: &str,
        allowed: &[&str],
        at: &str,
    ) -> Option<String> {
        let s = self.string(object, key, at)?;
        if allowed.contains(&s.as_str()) {
            return Some(s);
        }
        let names: Vec<String> = allowed.iter().map(|a| format!("\"{a}\"")).collect();
        self.add(&join(at, key), &format!("must be one of {}", names.join(", ")));
        None
    }

    /// A pattern in a setting. The `regex` crate has no look-around or
    /// back-references (ADR-0003 §4): such a pattern is refused here, by name,
    /// rather than matching nothing at run time.
    pub(in crate::checks) fn regex(&mut self, source: &str, at: &str) -> Option<regex::Regex> {
        match regex::Regex::new(source) {
            Ok(re) => Some(re),
            Err(e) => {
                let first = e.to_string().lines().last().unwrap_or_default().trim().to_owned();
                self.add(at, &format!("not a pattern Tidemark can run ({first})"));
                None
            }
        }
    }

    /// `settings.rules`: every entry an object, each with its path.
    pub(in crate::checks) fn rules<'s>(&mut self, settings: &'s Object) -> Vec<(String, &'s Object)> {
        self.objects(settings, "rules")
    }

    /// `settings[key]`, a list whose every entry is an object: each with its
    /// path (`allow[2]`).
    pub(in crate::checks) fn objects<'s>(&mut self, settings: &'s Object, key: &str) -> Vec<(String, &'s Object)> {
        let Some(value) = settings.get(key) else { return Vec::new() };
        let Some(list) = value.as_array() else {
            self.add(key, "must be an array");
            return Vec::new();
        };
        let mut out = Vec::new();
        for (n, entry) in list.iter().enumerate() {
            let at = format!("{key}[{n}]");
            match entry.as_object() {
                Some(object) => out.push((at, object)),
                None => self.add(&at, "must be an object"),
            }
        }
        out
    }

    /// A string that must be there and must say something: an allowance's
    /// reason, or what it allows.
    pub(in crate::checks) fn present(&mut self, object: &Object, key: &str, at: &str) -> Option<String> {
        let value = self.string(object, key, at);
        match value.as_deref().map(str::trim) {
            Some("") => self.add(&join(at, key), "must not be empty"),
            None if !object.contains_key(key) => self.add(&join(at, key), "is required"),
            _ => {}
        }
        value.filter(|v| !v.trim().is_empty())
    }
}

fn join(at: &str, key: &str) -> String {
    if at.is_empty() { key.to_owned() } else { format!("{at}.{key}") }
}

/// A setting's schema: a list of strings. Each check's `settings()` is built
/// from these and `serde_json::json!`.
pub(in crate::checks) fn list(description: &str) -> Value {
    serde_json::json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

/// A setting's schema: what `Problems::required` accepts.
pub(in crate::checks) fn nonempty(description: &str) -> Value {
    serde_json::json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "description": description })
}

/// A setting's schema: an integer of at least `minimum`.
pub(in crate::checks) fn integer(minimum: u64, description: &str) -> Value {
    serde_json::json!({ "type": "integer", "minimum": minimum, "description": description })
}

/// The `ceiling` of a report-only check, one wording for all of them.
pub(in crate::checks) fn ceiling() -> Value {
    integer(
        0,
        "How many findings the repository may hold and the check only report; above it, a new one gates (default: none, report-only).",
    )
}
