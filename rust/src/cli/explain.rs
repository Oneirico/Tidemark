//! `tidemark explain <check>` (#156): what a check finds, its settings and how
//! to waive a finding, from what the binary holds. It reads no repository, so
//! it says the defaults, not what this repository's config sets.
use std::process::ExitCode;

use super::help::{is_help, unknown_option};
use super::nearest::{did_you_mean, nearest};
use super::{VERSION, said};
use crate::engine::explain::{self, Explained};
use crate::report::explained_text;

const USAGE: &str = "\
tidemark explain <check>

  Prints what a check finds, the languages it reads, its settings with their
  defaults, how to waive a finding, and whether the baseline may take one.
  <check> is an id (`tidemark checks` lists them) or a finding's
  `check/rule`; also `coverage`, `mutation`, `waivers`, and `sarif:<tool>`
  for an imported tool's findings. Reads no repository.

Exit: 0 it was explained · 2 no such check, or a usage error.
";

/// The names it knows, in the order `tidemark checks` lists them, then those
/// that are not checks of its own.
pub(super) fn ids() -> Vec<&'static str> {
    crate::checks::all().iter().map(|c| c.id()).chain(explain::OTHERS.iter().copied()).collect()
}

/// The check `asked` names, or what to say when none does. What was typed may
/// be a part of an id: `unicode` is near `hidden-unicode`.
pub(super) fn find(asked: &str) -> Result<Explained, String> {
    explain::explain(asked).ok_or_else(|| {
        let (id, ids) = (asked.split('/').next().unwrap_or(asked), ids());
        let mut near = nearest(id, &ids);
        if near.is_empty() {
            near = ids.into_iter().filter(|known| known.split('-').any(|part| part == id)).collect();
        }
        format!("no check \"{id}\"{}", did_you_mean(&near))
    })
}

#[derive(Debug, PartialEq)]
enum Asked {
    Help,
    Check(String),
}

fn parse(argv: &[String]) -> Result<Asked, String> {
    let mut check = None;
    for word in argv {
        if is_help(word) {
            return Ok(Asked::Help);
        }
        if word.starts_with('-') {
            return Err(unknown_option(word, &["--help"], "tidemark explain --help"));
        }
        if check.replace(word.clone()).is_some() {
            return Err("explain takes one check at a time".to_owned());
        }
    }
    check.map(Asked::Check).ok_or_else(|| "explain needs a check: `tidemark checks` lists them".to_owned())
}

pub(super) fn main(argv: &[String]) -> ExitCode {
    let answer = parse(argv).and_then(|asked| match asked {
        Asked::Help => Ok(USAGE.to_owned()),
        Asked::Check(id) => find(&id)
            .map(|e| explained_text(&e, VERSION))
            .map_err(|unknown| format!("{unknown} `tidemark checks` lists them")),
    });
    match answer {
        Ok(text) => said(&text),
        Err(e) => {
            eprintln!("tidemark: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(words: &[&str]) -> Result<Asked, String> {
        parse(&words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn takes_one_check_and_help_is_an_option_not_a_name() {
        assert_eq!(asked(&["size"]), Ok(Asked::Check("size".to_owned())));
        assert_eq!(asked(&["help"]), Ok(Asked::Check("help".to_owned())));
        assert_eq!((asked(&["-h"]), asked(&["size", "--help"])), (Ok(Asked::Help), Ok(Asked::Help)));
        assert!(asked(&[]).unwrap_err().starts_with("explain needs a check"));
        assert!(asked(&["size", "env"]).unwrap_err().contains("one check at a time"));
        assert!(asked(&["size", "--format"]).unwrap_err().starts_with("unknown option \"--format\""));
    }

    #[test]
    fn an_unknown_check_names_the_nearest() {
        let no = |id: &str| find(id).err().unwrap_or_default();
        assert_eq!(no("siez/function"), "no check \"siez\"; did you mean size?");
        assert_eq!(no("unicode"), "no check \"unicode\"; did you mean hidden-unicode?");
        assert_eq!(no("covrage"), "no check \"covrage\"; did you mean coverage?");
        assert_eq!(no("help"), "no check \"help\";");
        assert!(ids().iter().all(|id| find(id).is_ok()));
    }
}
