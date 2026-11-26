//! `mutate` (#42): how `tidemark mutate` runs one test file. Read only by
//! `mutate`; `check` never runs a process. Typed here, with the rest of the
//! file, so a misspelt setting is refused when the file is read.
use std::path::{Component, Path};

use serde_json::{Map, Value};

use super::{CONFIG_DIR, CONFIG_FILE, strings};
use crate::engine::Error;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MutateSettings {
    /// Per test path, the command that runs one test file; the first whose `tests` match is used.
    pub commands: Vec<MutateCommand>,
    /// Mutants per run, at most.
    pub max: Option<usize>,
    /// Directory names linked into the run's copy rather than copied.
    pub link: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MutateCommand {
    pub tests: Vec<String>,
    /// The argv, run with no shell; `{file}` is the test file relative to `cwd`.
    pub run: Vec<String>,
    /// Relative to the repository root, and inside it.
    pub cwd: Option<String>,
    /// Seconds before a run counts as killed.
    pub timeout: Option<f64>,
}

/// The `mutate` settings, typed; `Value::Null` is the defaults.
pub fn mutate_settings(value: &Value) -> Result<MutateSettings, Error> {
    let mut errors = Vec::new();
    let settings = read_mutate(value, &mut errors);
    if errors.is_empty() {
        return Ok(settings);
    }
    Err(Error::Config(format!("{CONFIG_DIR}/{CONFIG_FILE}:\n  {}", errors.join("\n  "))))
}

pub(super) fn read_mutate(value: &Value, errors: &mut Vec<String>) -> MutateSettings {
    let mut out = MutateSettings::default();
    let fields = match value {
        Value::Null => return out,
        Value::Object(fields) => fields,
        _ => {
            errors.push("mutate: must be an object".to_owned());
            return out;
        }
    };
    for (key, v) in fields {
        setting(&mut out, key, v, errors);
    }
    out
}

fn setting(out: &mut MutateSettings, key: &str, v: &Value, errors: &mut Vec<String>) {
    match key {
        "commands" => out.commands = commands(v, errors),
        "max" => out.max = max(v, errors),
        "link" => out.link = strings(v, "mutate.link", errors),
        _ => errors.push(format!("mutate.{key}: unknown setting")),
    }
}

fn commands(value: &Value, errors: &mut Vec<String>) -> Vec<MutateCommand> {
    let Some(list) = value.as_array() else {
        errors.push("mutate.commands: must be an array".to_owned());
        return Vec::new();
    };
    list.iter().enumerate().filter_map(|(i, c)| command(c, &format!("mutate.commands[{i}]"), errors)).collect()
}

fn max(value: &Value, errors: &mut Vec<String>) -> Option<usize> {
    let n = value.as_u64().filter(|n| *n > 0);
    if n.is_none() {
        errors.push("mutate.max: must be a positive integer".to_owned());
    }
    n.map(|n| usize::try_from(n).unwrap_or(usize::MAX))
}

fn command(value: &Value, at: &str, errors: &mut Vec<String>) -> Option<MutateCommand> {
    let Some(fields) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return None;
    };
    let before = errors.len();
    let mut c = MutateCommand { tests: Vec::new(), run: Vec::new(), cwd: None, timeout: None };
    for (key, v) in fields {
        field(&mut c, key, v, &format!("{at}.{key}"), errors);
    }
    required(fields, &c, at, errors, before);
    (errors.len() == before).then_some(c)
}

fn field(c: &mut MutateCommand, key: &str, v: &Value, here: &str, errors: &mut Vec<String>) {
    match key {
        "tests" => c.tests = strings(v, here, errors),
        "run" => c.run = strings(v, here, errors),
        // Joined to the throwaway copy: an absolute path or `..` would run in the checkout itself.
        "cwd" => match v.as_str().filter(|s| inside(s)) {
            Some(s) => c.cwd = Some(s.to_owned()),
            None => errors.push(format!("{here}: must be a relative path inside the repository")),
        },
        "timeout" => match v.as_f64().filter(|t| *t > 0.0 && t.is_finite()) {
            Some(t) => c.timeout = Some(t),
            None => errors.push(format!("{here}: must be a positive number of seconds")),
        },
        _ => errors.push(format!("{here}: unknown setting")),
    }
}

/// `tests` must be given; `run` must name a program. Said only when nothing else was wrong.
fn required(fields: &Map<String, Value>, c: &MutateCommand, at: &str, errors: &mut Vec<String>, before: usize) {
    let missing =
        [(!fields.contains_key("tests"), "tests: required"), (c.run.is_empty(), "run: required, and not empty")];
    for (_, what) in missing.into_iter().filter(|(m, _)| *m) {
        if errors.len() == before {
            errors.push(format!("{at}.{what}"));
        }
    }
}

fn inside(path: &str) -> bool {
    let components = Path::new(path).components();
    !path.is_empty()
        && Path::new(path).is_relative()
        && components.into_iter().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}
