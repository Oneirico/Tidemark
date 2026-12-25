//! Which tree a hook judges (#175). An agent may enter a git worktree while it
//! works: Claude Code's `CLAUDE_PROJECT_DIR` then stays at the checkout the
//! session started in, and only the event says where the agent is.
use std::path::{Path, PathBuf};

use super::{Agent, Input, var};
use crate::engine::config::{BASELINE_FILE, CONFIG_DIR};
use crate::git;

/// Where a directory is, seen from the project's.
enum Seen {
    /// In the same tree, so the project's directory is the one to judge.
    Here,
    /// In another worktree of its repository: the project's directory there.
    Worktree(PathBuf),
    /// Outside it, in another repository or in none.
    Elsewhere,
}

/// The directory to judge: the agent's own variable, or the root above where
/// it ran; and where the edited file, or else the agent, is in another
/// worktree of that repository, the same directory in that worktree.
pub(super) fn root_of(agent: Agent, input: &Input, cwd: &Path) -> PathBuf {
    choose(agent.root_var().and_then(var).map(PathBuf::from), input, cwd)
}

pub(super) fn choose(named: Option<PathBuf>, input: &Input, cwd: &Path) -> PathBuf {
    let at = input.cwd.as_ref().map_or_else(|| cwd.to_path_buf(), PathBuf::from);
    let project = named.unwrap_or_else(|| adopted(&at));
    // The file may be new, and its folder too.
    let file = input.file.as_ref().and_then(|f| at.join(f).parent().map(Path::to_path_buf));
    for dir in [file, Some(at)].into_iter().flatten() {
        match seen(&project, &dir) {
            Seen::Here => return project,
            Seen::Worktree(root) => return root,
            Seen::Elsewhere => {}
        }
    }
    project
}

/// The nearest directory above `start`, in its repository, with a baseline;
/// else the outermost with a `.tidemark/`, since a package's holds only its
/// settings; else `start`.
fn adopted(start: &Path) -> PathBuf {
    let top = tree_of(start);
    let within = || start.ancestors().take_while(|d| top.as_ref().is_none_or(|t| d.starts_with(t)));
    let recorded = within().find(|d| d.join(CONFIG_DIR).join(BASELINE_FILE).is_file());
    let configured = || {
        let mut all = within().filter(|d| d.join(CONFIG_DIR).is_dir());
        // Outside a repository nothing bounds the walk: the nearest is the safe guess.
        if top.is_some() { all.last() } else { all.next() }
    };
    recorded.or_else(configured).unwrap_or(start).to_path_buf()
}

/// The top of the working tree `dir` is in: the nearest directory with a
/// `.git`, which in a worktree is a file.
fn tree_of(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find(|d| d.join(".git").symlink_metadata().is_ok()).map(Path::to_path_buf)
}

fn seen(project: &Path, dir: &Path) -> Seen {
    let (Some(home), Some(tree)) = (tree_of(project), tree_of(dir)) else { return Seen::Elsewhere };
    if same(&home, &tree) {
        return Seen::Here;
    }
    // Git is asked only now, so an ordinary edit costs no process.
    let shared = |d: &Path| git::common_dir(d).ok();
    if shared(&home).is_none_or(|h| shared(&tree) != Some(h)) {
        return Seen::Elsewhere;
    }
    let there = match project.strip_prefix(&home) {
        Ok(rest) if !rest.as_os_str().is_empty() => tree.join(rest),
        _ => tree,
    };
    // Its commit may be from before the project's folder.
    if there.is_dir() { Seen::Worktree(there) } else { Seen::Elsewhere }
}

/// One directory under two names: through a link, as macOS's `/tmp` is.
fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests;
