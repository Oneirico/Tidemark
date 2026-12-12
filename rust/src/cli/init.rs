//! `tidemark init` (#8): the first run in a repository. Writes a starter
//! config naming every check — so switching one off is an edit, not a lookup —
//! and records the first baseline.
use std::collections::BTreeMap;

use serde::Serialize;

use super::args::Args;
use super::hook::{RUNNER, write_agent_hooks};
use super::{VERSION, baseline_path, print};
use crate::engine::Error;
use crate::engine::baseline::{Baseline, next_entries, next_floors, write_baseline};
use crate::engine::config::{CONFIG_DIR, CONFIG_FILE};
use crate::engine::run::{RunOptions, run_checks};

use crate::engine::schema::{REPOSITORY, SCHEMA_ID};
use crate::report::plural;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Starter<'a> {
    #[serde(rename = "$schema")]
    schema: &'static str,
    own_domains: &'a [String],
    checks: BTreeMap<&'static str, serde_json::Map<String, serde_json::Value>>,
}

pub fn starter_config(own_domains: &[String]) -> String {
    let checks = crate::checks::all().iter().map(|c| (c.id(), serde_json::Map::new())).collect();
    let starter = Starter { schema: SCHEMA_ID, own_domains, checks };
    serde_json::to_string_pretty(&starter).unwrap_or_else(|_| "{}".to_owned()) + "\n"
}

/// `init --agent-hooks` (#54): Claude Code's hooks only, no config or
/// baseline — a repository already gated adds them in a change of their own.
fn agent_hooks(args: &Args) -> Result<u8, Error> {
    let r = write_agent_hooks(&args.root, RUNNER, args.force)?;
    if !r.out.is_empty() {
        print(&format!("{}\n", r.out))?;
    }
    if !r.err.is_empty() {
        eprintln!("{}", r.err);
    }
    Ok(r.code)
}

/// Writes nothing when it refuses.
pub fn run(args: &Args) -> Result<u8, Error> {
    if args.agent_hooks {
        return agent_hooks(args);
    }
    let dir = args.root.join(CONFIG_DIR);
    let config_path = dir.join(CONFIG_FILE);
    if config_path.exists() && !args.force {
        eprintln!("tidemark: {CONFIG_DIR}/{CONFIG_FILE} exists — edit it, or run init --force to start over");
        return Ok(2);
    }
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", config_path.display()));
    std::fs::create_dir_all(&dir).map_err(io)?;
    std::fs::write(&config_path, starter_config(&args.own_domains)).map_err(io)?;

    let within = super::repository_files(&args.root)?;
    let run =
        run_checks(&args.root, &RunOptions { within, now: super::ages::now(&args.root), ..RunOptions::default() })?;
    let baseline = Baseline {
        entries: next_entries(&run.findings, None, false, Some(&run.ran)),
        floors: next_floors(&run.floors, None, false, None),
    };
    write_baseline(&baseline_path(&args.root), &baseline)?;

    let mut lines = vec![format!(
        "tidemark: wrote {CONFIG_DIR}/{CONFIG_FILE} and {CONFIG_DIR}/{} ({} file{} read)",
        crate::engine::config::BASELINE_FILE,
        run.files,
        plural(run.files)
    )];
    for id in run.ran.iter().filter(|c| *c != "waivers") {
        let n = run.findings.iter().filter(|f| f.check == *id).count();
        lines.push(format!("  {id:<16} {n} finding{} recorded", plural(n)));
    }
    lines.push(String::new());
    lines.push(format!(
        "  Next: review the baseline as a list, commit .tidemark/ in its own PR, then add the Action to CI: {}",
        adopting_url()
    ));
    print(&(lines.join("\n") + "\n"))
}

/// The adoption guide's CI section at this binary's own tag: the adopter's
/// repository has no `docs/adopting.md` of Tidemark's.
fn adopting_url() -> String {
    format!("{REPOSITORY}/blob/v{VERSION}/docs/adopting.md#4-gate-in-ci")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_names_every_check_and_the_domains_given() {
        let v: serde_json::Value = serde_json::from_str(&starter_config(&["a.com".to_owned()])).unwrap();
        assert_eq!(v["$schema"], SCHEMA_ID);
        assert_eq!(v["ownDomains"], serde_json::json!(["a.com"]));
        for c in crate::checks::all() {
            assert_eq!(v["checks"][c.id()], serde_json::json!({}));
        }
    }
}
