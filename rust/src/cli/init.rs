//! `tidemark init` (#8): the first run in a repository. Writes a starter
//! config naming every check — so switching one off is an edit, not a lookup —
//! and records the first baseline.
use std::collections::BTreeMap;

use serde::Serialize;

use super::args::Args;
use super::hook::{Agent, NAMES, RUNNER, write_agent_hooks};
use super::{VERSION, baseline_path, print};
use crate::engine::Error;
use crate::engine::baseline::{Baseline, next_entries, next_floors, read_baseline, write_baseline};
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

/// `init --agent-hooks [--agent claude,gemini,…]` (#54, #44): the agents'
/// hooks only, no config or baseline — a repository already gated adds them
/// in a change of their own. Claude Code's when no agent is named; an unknown
/// name writes nothing.
fn agent_hooks(args: &Args) -> Result<u8, Error> {
    let agents = match agents_of(&args.agents) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return Ok(2);
        }
    };
    let mut code = 0;
    for agent in agents {
        let r = write_agent_hooks(&args.root, agent, RUNNER, args.force)?;
        if !r.out.is_empty() {
            print(&format!("{}\n", r.out))?;
        }
        if !r.err.is_empty() {
            eprintln!("{}", r.err);
        }
        code = code.max(r.code);
    }
    Ok(code)
}

/// The agents `--agent` names, Claude Code when none; an unknown name refuses all.
fn agents_of(names: &[String]) -> Result<Vec<Agent>, String> {
    if names.is_empty() {
        return Ok(vec![Agent::Claude]);
    }
    names
        .iter()
        .map(|n| Agent::named(n).ok_or_else(|| format!("tidemark: unknown agent \"{n}\" (say {NAMES})")))
        .collect()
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
    let path = baseline_path(&args.root);
    // A file already there may be read by an older Tidemark: its format stays.
    // One that does not parse is started over, as asked.
    let old = read_baseline(&path).ok().flatten().is_some_and(|b| !b.lists_measures());
    let baseline = Baseline {
        entries: next_entries(&run.findings, None, false, Some(&run.ran)),
        floors: next_floors(&run.floors, None, false, None),
    };
    let baseline = if old && !args.measures { baseline.without_measures().0 } else { baseline };
    write_baseline(&path, &baseline)?;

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
    lines.push(super::merge::WIRING.to_owned());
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

    #[test]
    fn agent_hooks_are_claude_codes_unless_named_and_an_unknown_name_writes_none() {
        let names = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(agents_of(&[]), Ok(vec![Agent::Claude]));
        assert_eq!(agents_of(&names(&["gemini", "copilot"])), Ok(vec![Agent::Gemini, Agent::Copilot]));
        assert_eq!(
            agents_of(&names(&["codex", "cursor"])).unwrap_err(),
            format!("tidemark: unknown agent \"cursor\" (say {NAMES})")
        );
    }
}
