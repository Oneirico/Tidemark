//! The files agents load as instructions, whatever their extension: not
//! source, so no pack reads them: the engine lists them as the run's others.
use crate::checks::context::Ctx;

pub const DEFAULT: &[&str] = &[
    "AGENTS.md",
    "**/AGENTS.md",
    "CLAUDE.md",
    "**/CLAUDE.md",
    ".cursor/rules/**",
    ".cursorrules",
    ".github/copilot-instructions.md",
    ".claude/**",
    "**/*.mdc",
];

/// `(rel, text)` of every other file of the run matching `globs`.
pub fn read(ctx: &Ctx, globs: &[String]) -> Vec<(String, String)> {
    ctx.read_others(globs)
}
