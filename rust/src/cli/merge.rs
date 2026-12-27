//! `tidemark merge-baseline %O %A %B` (#90): git's merge driver for
//! `.tidemark/baseline.json`. Git hands it three temporary files — the common
//! ancestor, ours, theirs — and takes what it leaves in ours. It writes the
//! merge there; on a conflict it writes conflict markers and exits 1, which
//! git reports as a conflicted path. It never writes git config: `tidemark
//! init` prints the two lines that wire it up.
use std::path::Path;
use std::process::ExitCode;

use crate::engine::Error;
use crate::engine::baseline::merge::{conflicted, merge};
use crate::engine::baseline::{Baseline, parse_baseline, write_baseline};

const USAGE: &str = "\
tidemark merge-baseline <ancestor> <ours> <theirs>

git's merge driver for .tidemark/baseline.json: merges the three versions
entry by entry and writes the result over <ours>. Per key: changed on one
side only, that side; lowered or removed on both, the lower, measure by
measure; a floor raised on both, the higher. Anything else — both sides raised an entry to
different values, or one raised what the other lowered — is left as
conflict markers, exit 1.

Wire it up once per clone:
  .gitattributes:  .tidemark/baseline.json merge=tidemark
  git config merge.tidemark.driver \"tidemark merge-baseline %O %A %B\"
";

/// The lines `tidemark init` prints, the same as `USAGE` gives.
pub const WIRING: &str = "\
  To merge parallel baselines entry by entry, add to .gitattributes
    .tidemark/baseline.json merge=tidemark
  and run once per clone
    git config merge.tidemark.driver \"tidemark merge-baseline %O %A %B\"";

pub fn main(argv: &[String]) -> ExitCode {
    if argv.iter().any(|a| super::help::is_help(a)) {
        return super::said(USAGE);
    }
    let [o, a, b] = argv else {
        eprintln!("tidemark: merge-baseline takes three files: <ancestor> <ours> <theirs>");
        return ExitCode::from(2);
    };
    match run(Path::new(o), Path::new(a), Path::new(b)) {
        Ok((said, code)) => {
            eprintln!("{said}");
            ExitCode::from(code)
        }
        Err(e) => {
            // Ours is left as git wrote it, so git reports a conflict.
            eprintln!("{}", super::error_text(&e));
            ExitCode::from(2)
        }
    }
}

/// What it says, and the exit code: 0 merged, 1 conflicts left in `ours`.
fn run(o: &Path, a: &Path, b: &Path) -> Result<(String, u8), Error> {
    let (ours, theirs) = (read(a)?, read(b)?);
    let mut merged = merge(&read(o)?, &ours, &theirs);
    if !ours.lists_measures() && !theirs.lists_measures() {
        merged.baseline = merged.baseline.without_measures().0;
    }
    let n = merged.conflicts();
    if n == 0 {
        write_baseline(a, &merged.baseline)?;
        let mut out = "tidemark: baseline merged".to_owned();
        if merged.lowered_on_both > 0 {
            out.push_str(&format!(
                "; {} entr{} lowered on both sides took the lower, and the merged code may hold fewer still: \
                 `tidemark baseline` lowers {} (strict mode fails until it does)",
                merged.lowered_on_both,
                if merged.lowered_on_both == 1 { "y" } else { "ies" },
                if merged.lowered_on_both == 1 { "it" } else { "them" },
            ));
        }
        return Ok((out, 0));
    }
    let text = conflicted(&merged).map_err(|e| Error::Io(format!("{}: {e}", a.display())))?;
    std::fs::write(a, text).map_err(|e| Error::Io(format!("{}: {e}", a.display())))?;
    Ok((
        format!(
            "tidemark: {n} baseline entr{} moved on both sides in ways that cannot both hold \
             (two --accept-new, or one raised what the other lowered); left as conflict markers. \
             Take the base branch's side and run `tidemark baseline` (docs/adopting.md, When the baseline conflicts)",
            if n == 1 { "y" } else { "ies" }
        ),
        1,
    ))
}

/// A version of the file; git hands an empty one for a file new on both sides.
fn read(path: &Path) -> Result<Baseline, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    if text.trim().is_empty() {
        return Ok(Baseline::default());
    }
    parse_baseline(&text, &path.display().to_string())
}
