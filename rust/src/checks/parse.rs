//! `parse` (ADR-0003 §2.2): a file that does not parse, or overruns its parse
//! budget, is a finding, not a pass. One per file; the key names the rule, so
//! fixing one error and making another elsewhere in the file is not new debt.
use super::context::Ctx;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::Parsed;

pub struct Parse;

const SYNTAX: &str =
    "Fix the syntax error: every other check reads this file's tree, and a tree with errors is a guess.";
const TIMEOUT: &str = "The file took longer than its parse budget; split it: every other check reads this file's tree, and none could be built.";

impl Check for Parse {
    fn id(&self) -> &'static str {
        "parse"
    }
    fn title(&self) -> &'static str {
        "Files that do not parse"
    }
    fn description(&self) -> &'static str {
        "A file with syntax errors, or one that takes too long to parse, is reported: every other check reads its tree, and a tree with errors is a guess."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting")),
            None => Ok(()),
        }
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn run(&self, ctx: &Ctx, _settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        ctx.files.iter().filter_map(|f| finding(&f.rel, f.parsed())).map(Output::Finding).collect()
    }
}

fn finding(rel: &str, parsed: &Parsed) -> Option<Finding> {
    let (rule, line, message) =
        if parsed.timed_out { ("timeout", 0, TIMEOUT) } else { ("syntax", parsed.issues.first()?.line, SYNTAX) };
    Some(Finding::new("parse", rule, Severity::Medium, rel, line, rule, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::context::SourceFile;
    use crate::checks::finding::Scope;
    use crate::lang::JAVASCRIPT;
    use std::path::{Path, PathBuf};

    fn findings(rel: &str, text: &str) -> Vec<Finding> {
        let file =
            SourceFile::new(PathBuf::from(rel), rel.to_owned(), &JAVASCRIPT, false, Scope::Runtime, text.to_owned());
        let files = [file];
        let ctx = Ctx::new(Path::new("."), &files);
        Parse
            .run(&ctx, &serde_json::Map::new())
            .into_iter()
            .filter_map(|o| match o {
                Output::Finding(f) => Some(f),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn broken_javascript_is_one_finding_at_its_first_error() {
        let f = findings("a.js", "const a = 1;\nfunction f( {\n  return 1;\n}\nlet = = 2;\n");
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].check.as_str(), f[0].rule.as_str(), f[0].key.as_str()), ("parse", "syntax", "syntax"));
        assert_eq!(f[0].line, 2);
        assert_eq!(f[0].severity, Severity::Medium);
        assert_eq!(f[0].file, "a.js");
    }

    #[test]
    fn broken_typescript_is_one_finding() {
        let f = findings("a.ts", "const a: number = 1;\n\nconst b: = ;\n");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].line, 3);
    }

    #[test]
    fn the_nearest_false_positives_parse_clean() {
        let cases = [
            ("re.js", "const re = /\\/\\/ and \\/\\*/g;\nconst s = '//'.match(/a\\/*b/);\n"),
            ("tpl.js", "const t = `/* not a comment ${'//'} still not */`;\n"),
            ("view.jsx", "const v = <div className=\"a\">// text {x}</div>;\n"),
            ("view.tsx", "const v = <T,>(x: T): JSX.Element => <span>{String(x)}</span>;\n"),
            (
                "gen.ts",
                "function id<T>(x: T): T { return x; }\nconst f = <T>(x: T): T => x;\nconst m = new Map<string, Array<number>>();\n",
            ),
            ("cli.mjs", "#!/usr/bin/env node\nconsole.log(1);\n"),
            ("waive.js", "// tidemark: allow x reason\nconst a = 1; /* one\n two */ const b = 2;\n"),
        ];
        for (rel, text) in cases {
            assert!(findings(rel, text).is_empty(), "{rel} should parse clean");
        }
    }

    #[test]
    fn a_timeout_is_its_own_rule_at_line_zero() {
        // The engine's budget is too long to overrun in a test; lang's tests
        // show a tiny budget times out, this shows what the check makes of it.
        let parsed = Parsed { tree: None, issues: Vec::new(), timed_out: true, comments: Vec::new() };
        let f = finding("big.js", &parsed).unwrap();
        assert_eq!((f.rule.as_str(), f.key.as_str(), f.line), ("timeout", "timeout", 0));
    }

    #[test]
    fn settings_are_refused_by_name() {
        let mut s = serde_json::Map::new();
        assert_eq!(Parse.validate(&s), Ok(()));
        s.insert("budget".into(), serde_json::json!(5));
        assert_eq!(Parse.validate(&s), Err("budget: unknown setting".to_owned()));
    }
}
