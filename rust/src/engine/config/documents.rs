//! `documents` (#86): which Markdown files are decision records, specs and
//! changes, and the words for a record's status. Typed here, with the rest of
//! the file, so a misspelt key is refused when the file is read rather than
//! leaving a document check with nothing to read.
use serde_json::Value;

use super::strings;
use crate::checks::documents::{Changes, Decisions, Documents, Homes, Status};

pub(super) fn read_documents(value: &Value, errors: &mut Vec<String>) -> Documents {
    let mut out = Documents::default();
    let Some(fields) = value.as_object() else {
        errors.push("documents: must be an object".to_owned());
        return out;
    };
    for (key, v) in fields {
        let at = format!("documents.{key}");
        match key.as_str() {
            "decisions" => out.decisions = Some(decisions(v, &at, errors)),
            "specs" => out.specs = strings(v, &at, errors),
            "changes" => out.changes = Some(changes(v, &at, errors)),
            "homes" => out.homes = Some(homes(v, &at, errors)),
            _ => errors.push(format!("{at}: unknown setting")),
        }
    }
    out
}

fn decisions(value: &Value, at: &str, errors: &mut Vec<String>) -> Decisions {
    let mut out = Decisions::new(Vec::new());
    let Some(fields) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return out;
    };
    if !fields.contains_key("files") {
        errors.push(format!("{at}.files: required"));
    }
    for (key, v) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "files" => out.files = strings(v, &here, errors),
            "number" => out.number = number(v, &here, errors),
            "statusField" => match v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                Some(s) => s.clone_into(&mut out.status_field),
                None => errors.push(format!("{here}: must be a non-empty string")),
            },
            "statuses" => statuses(v, &here, &mut out, errors),
            _ => errors.push(format!("{here}: unknown setting")),
        }
    }
    out
}

/// A pattern with exactly one group: the number it captures is the record's.
fn number(value: &Value, at: &str, errors: &mut Vec<String>) -> Option<String> {
    let Some(pattern) = value.as_str() else {
        errors.push(format!("{at}: must be a string"));
        return None;
    };
    match regex::Regex::new(pattern) {
        Ok(re) if re.captures_len() == 2 => Some(pattern.to_owned()),
        Ok(_) => {
            errors.push(format!("{at}: must have exactly one group, the number"));
            None
        }
        Err(e) => {
            let first = e.to_string().lines().last().unwrap_or_default().trim().to_owned();
            errors.push(format!("{at}: not a regular expression: {first}"));
            None
        }
    }
}

/// Per class, its words; a word may mean one class only.
fn statuses(value: &Value, at: &str, out: &mut Decisions, errors: &mut Vec<String>) {
    let Some(classes) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return;
    };
    for (class, words) in classes {
        let here = format!("{at}.{class}");
        let Some(status) = Status::ALL.into_iter().find(|s| s.as_str() == class) else {
            let names: Vec<&str> = Status::ALL.iter().map(|s| s.as_str()).collect();
            errors.push(format!("{here}: unknown status, expected one of {}", names.join(", ")));
            continue;
        };
        let words = strings(words, &here, errors);
        if words.iter().any(|w| w.trim().is_empty()) {
            errors.push(format!("{here}: a word must not be empty"));
        }
        if let Some(entry) = out.statuses.iter_mut().find(|(s, _)| *s == status) {
            entry.1 = words;
        }
    }
    errors.extend(ambiguous(&out.statuses).into_iter().map(|e| format!("{at}: {e}")));
}

/// Each word that two classes claim, ignoring case.
fn ambiguous(statuses: &[(Status, Vec<String>)]) -> Vec<String> {
    let words = statuses.iter().flat_map(|(status, words)| words.iter().map(move |w| (w, *status)));
    let mut seen: Vec<(String, Status)> = Vec::new();
    let mut out = Vec::new();
    for (word, status) in words {
        let lower = word.trim().to_lowercase();
        match seen.iter().find(|(w, _)| *w == lower) {
            Some((_, other)) if *other != status => {
                out.push(format!("\"{word}\" is both {} and {}", other.as_str(), status.as_str()));
            }
            _ => seen.push((lower, status)),
        }
    }
    out
}

fn changes(value: &Value, at: &str, errors: &mut Vec<String>) -> Changes {
    let mut out = Changes::default();
    let Some(fields) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return out;
    };
    if !fields.contains_key("dirs") {
        errors.push(format!("{at}.dirs: required"));
    }
    for (key, v) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "dirs" => out.dirs = strings(v, &here, errors),
            "archived" => out.archived = strings(v, &here, errors),
            "deltas" => out.deltas = strings(v, &here, errors),
            _ => errors.push(format!("{here}: unknown setting")),
        }
    }
    out
}

fn homes(value: &Value, at: &str, errors: &mut Vec<String>) -> Homes {
    let mut out = Homes::default();
    let Some(fields) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return out;
    };
    if !fields.contains_key("files") {
        errors.push(format!("{at}.files: required"));
    }
    for (key, v) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "files" => out.files = strings(v, &here, errors),
            "generated" => out.generated = strings(v, &here, errors),
            _ => errors.push(format!("{here}: unknown setting")),
        }
    }
    out
}

#[cfg(test)]
mod tests;
