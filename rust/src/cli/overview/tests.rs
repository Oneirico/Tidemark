use std::process::Command;

use serde_json::Value;

use super::*;

/// A throwaway repository, gone when dropped.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Repo {
        let root = std::env::temp_dir().join(format!("tidemark-overview-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let r = Repo(root);
        r.git(&["init", "-q", "-b", "main"]);
        r
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgSign=false"])
            .args(args)
            .current_dir(&self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, write: &[(&str, &str)], remove: &[&str]) {
        for (rel, body) in write {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        for rel in remove {
            self.git(&["rm", "-q", rel]);
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    }
}

fn args(root: &Path, rounds: &str, top: usize) -> Args {
    Args {
        root: root.to_path_buf(),
        rounds: parse_rounds(rounds).unwrap(),
        format: Format::Json,
        top,
        output: None,
        help: false,
    }
}

/// Six parameters and five branches: over the default `maxParameters` (5).
const BUSY: &str = "def busy(a, b, c, d, e, f):
    if a:
        return 1
    if b:
        return 2
    if c:
        return 3
    if d:
        return 4
    return e + f
";

const HANDLER: &str = "class Handler:
    def setup(self, x):
        return x

    def close(self):
        self.open = False
";

/// Round one: `busy` in `src/a.py`, a file that the second round deletes.
/// Round two: `busy` moved into `lib/util.py`, a file that is new.
fn fixture(name: &str) -> Repo {
    let r = Repo::new(name);
    let a = format!("{BUSY}\n\ndef small(x):\n    return x + 1\n");
    r.commit(&[("src/a.py", &a), ("src/gone.py", "def gone(x):\n    return x * 2\n"), ("README.md", "# x\n")], &[]);
    r.git(&["tag", "first"]);
    let util = format!("{HANDLER}\n\n{BUSY}");
    r.commit(
        &[
            ("src/a.py", "def small(x):\n    return x + 1\n"),
            ("lib/util.py", &util),
            ("tests/test_a.py", "import json\n\n\ndef test_json():\n    assert json.loads(\"1\") == 1\n"),
        ],
        &["src/gone.py"],
    );
    r
}

fn overview_of(r: &Repo, rounds: &str, top: usize) -> Value {
    serde_json::from_str(&run(&args(&r.0, rounds, top)).unwrap()).unwrap()
}

#[test]
fn two_rounds_side_by_side_in_every_section() {
    let r = fixture("every-section");
    let o = overview_of(&r, "initial=first,round1=HEAD", 10);
    assert_eq!(o["format"], "tidemark/overview@1");
    // Every round is scored by one model, named once: what tells two overviews apart (#95).
    assert_eq!(o["healthModel"], "tidemark/health@2");
    assert_eq!(o["top"], 10);
    let (first, last) = (&o["rounds"][0], &o["rounds"][1]);
    assert_eq!((first["name"].as_str(), first["ref"].as_str()), (Some("initial"), Some("first")));
    assert_eq!(first["commit"].as_str().map(str::len), Some(40));
    assert_eq!(last["name"], "round1");

    // Totals: a test file and a class's methods appear in the second round.
    assert_eq!((first["totals"]["files"].as_u64(), last["totals"]["files"].as_u64()), (Some(2), Some(3)));
    assert_eq!(last["totals"]["testFiles"], 1);
    assert_eq!(first["totals"]["functions"], 3);
    assert_eq!(first["totals"]["methods"], 0);
    assert_eq!(last["totals"]["methods"], 2);
    assert!(last["totals"]["codeLines"].as_u64() > first["totals"]["codeLines"].as_u64());
    assert_eq!(first["totals"]["classes"]["class"], 0);
    assert_eq!(last["totals"]["classes"]["class"], 1);
    assert_eq!(last["totals"]["classes"]["record"], 0);

    // Findings follow `busy` from one directory to the other.
    assert_eq!(first["findings"]["byRule"]["complexity/parameters"], 1);
    assert_eq!(first["findings"]["byDirectory"]["src"], 1);
    assert_eq!(last["findings"]["byDirectory"]["lib"], 1);
    assert!(last["findings"]["byDirectory"].get("src").is_none());

    // Bands: `busy` (complexity 5, 6 parameters) in both rounds.
    assert_eq!(first["complexity"][0], serde_json::json!({ "from": 1, "to": 5, "functions": 3 }));
    assert_eq!(first["complexity"][4]["to"], Value::Null);
    assert_eq!(first["parameters"][2]["functions"], 1);
    assert_eq!(last["parameters"][2]["functions"], 1);

    // Ranked: the moved function names its new file.
    assert_eq!(
        (first["mostComplex"][0]["key"].as_str(), first["mostComplex"][0]["file"].as_str()),
        (Some("busy"), Some("src/a.py"))
    );
    assert_eq!(last["mostComplex"][0]["file"], "lib/util.py");
    assert_eq!(last["widest"][0]["params"], 6);
    assert!(last["widest"].as_array().unwrap().iter().any(|f| f["owner"] == "Handler"));
    assert_eq!(first["largestClasses"], serde_json::json!([]));
    let handler = &last["largestClasses"][0];
    assert_eq!((handler["name"].as_str(), handler["file"].as_str()), (Some("Handler"), Some("lib/util.py")));
    assert_eq!(
        (handler["kind"].as_str(), handler["methods"].as_u64(), handler["line"].as_u64()),
        (Some("class"), Some(2), Some(1))
    );
}

#[test]
fn the_files_that_moved_most_include_one_present_in_a_single_round() {
    let r = fixture("moved");
    let o = overview_of(&r, "initial=first,round1=HEAD", 10);
    let files = &o["files"];
    assert_eq!((files["from"].as_str(), files["to"].as_str()), (Some("initial"), Some("round1")));
    let lines = files["lines"].as_array().unwrap();
    let by = |path: &str| lines.iter().find(|m| m["path"] == path).unwrap().clone();
    let gone = by("src/gone.py");
    assert_eq!((gone["after"].clone(), gone["codeLines"].as_i64()), (Value::Null, Some(-2)));
    let util = by("lib/util.py");
    assert_eq!(util["before"], Value::Null);
    assert_eq!(util["after"]["functions"], 3);
    let a = by("src/a.py");
    assert!(a["codeLines"].as_i64().unwrap() < 0);
    assert_eq!(a["before"]["findings"], 1);
    assert_eq!(a["after"]["findings"], 0);
    // The largest move first; a file in one round only has no health move.
    assert_eq!(lines[0]["path"], "lib/util.py");
    assert!(
        files["health"].as_array().unwrap().iter().all(|m| m["before"] != Value::Null && m["after"] != Value::Null)
    );
    // `--top` cuts every ranked list.
    let one = overview_of(&r, "initial=first,round1=HEAD", 1);
    assert_eq!(one["files"]["lines"].as_array().map(Vec::len), Some(1));
    assert_eq!(one["rounds"][1]["mostComplex"].as_array().map(Vec::len), Some(1));
}

#[test]
fn the_text_is_a_short_summary_with_the_rounds_as_columns() {
    let r = fixture("text");
    let a = Args { format: Format::Text, ..args(&r.0, "initial=first,round1=HEAD", 10) };
    let text = run(&a).unwrap();
    assert!(text.starts_with("tidemark overview: 2 rounds"), "{text}");
    assert!(text.lines().any(|l| l.split_whitespace().eq(["functions", "3", "4"])), "{text}");
    assert!(text.contains("code lines moved most, initial → round1"), "{text}");
}

#[test]
fn a_ref_that_does_not_resolve_is_refused_by_round_name() {
    let r = fixture("unresolved");
    let e = run(&args(&r.0, "initial=first,round1=nowhere", 10)).unwrap_err();
    assert_eq!(e.to_string(), "--rounds: round \"round1\": \"nowhere\" is not a commit in this repository");
}

#[test]
fn fewer_than_two_rounds_or_a_name_twice_is_refused() {
    assert!(parse_rounds("only=HEAD").unwrap_err().contains("at least two rounds"));
    assert!(parse_rounds("a=HEAD,a=HEAD~1").unwrap_err().contains("\"a\" is given twice"));
    assert!(parse_rounds("a=HEAD,HEAD~1").unwrap_err().contains("is not <name>=<ref>"));
    assert!(parse_rounds("a=HEAD,b=").unwrap_err().contains("is not <name>=<ref>"));
    assert_eq!(parse_rounds(" a = v1 , b=HEAD ,").unwrap(), [("a".into(), "v1".into()), ("b".into(), "HEAD".into())]);
}

#[test]
fn the_options_are_read_and_their_mistakes_named() {
    let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let cwd = Path::new("/work");
    let a = parse(&words(&["--rounds", "a=x,b=y", "--top", "3", "--format", "json", "--root", "r"]), cwd).unwrap();
    assert_eq!((a.top, a.format, a.root.as_path()), (3, Format::Json, Path::new("/work/r")));
    assert_eq!(parse(&words(&["--rounds", "a=x,b=y", "--format", "html"]), cwd).unwrap().format, Format::Html);
    assert_eq!(parse(&words(&[]), cwd).unwrap_err(), "overview needs --rounds <name>=<ref>,<name>=<ref>");
    assert!(parse(&words(&["--help"]), cwd).unwrap().help);
    assert_eq!(
        parse(&words(&["--rounds", "a=x,b=y", "--top", "0"]), cwd).unwrap_err(),
        "--top must be a whole number above 0"
    );
    assert_eq!(
        parse(&words(&["--rounds", "a=x,b=y", "--format", "sarif"]), cwd).unwrap_err(),
        "overview: --format must be text, json or html"
    );
}

#[test]
fn the_page_is_drawn_from_the_json_and_fetches_nothing() {
    use crate::report::overview_html_tests::{assert_self_contained, strays};
    let r = fixture("html");
    let json = run(&args(&r.0, "initial=first,round1=HEAD", 10)).unwrap();
    let page = run(&Args { format: Format::Html, ..args(&r.0, "initial=first,round1=HEAD", 10) }).unwrap();
    assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
    assert_self_contained(&page);
    assert_eq!(strays(&page, &json), Vec::<String>::new());
    assert!(page.contains("<code>busy</code>") && page.contains("lib/util.py"), "{page}");
    // #71's classes: the largest class's row, and the kind's count in the totals.
    assert!(page.contains("<tr><td><code>Handler</code></td><td>class</td><td>lib/util.py</td>"), "{page}");
    assert!(page.contains("<th scope=\"row\">Classes: class</th><td class=\"n\">0</td><td class=\"n\">1</td>"));
}

fn baseline_json(entries: &str) -> String {
    format!("{{\n  \"version\": 2,\n  \"entries\": {{{entries}}}\n}}\n")
}

/// Three rounds (#97): a baseline recorded, then a waiver, then the mark raised.
fn gate_fixture(name: &str) -> Repo {
    let r = Repo::new(name);
    let entry = |n: u32| format!("\"complexity|parameters|src/a.py|busy\": {{ \"n\": {n} }}");
    r.commit(&[("src/a.py", BUSY), (".tidemark/baseline.json", &baseline_json(&entry(1)))], &[]);
    r.git(&["tag", "one"]);
    let waived = BUSY
        .replace("def busy(", "def wide(")
        .replace("def wide", "# tidemark: allow complexity kept wide by design\ndef wide");
    r.commit(&[("src/b.py", &waived)], &[]);
    r.git(&["tag", "two"]);
    let raised = format!("{}, \"size|lines|src/b.py|src/b.py\": {{ \"n\": 1, \"m\": 500 }}", entry(2));
    r.commit(&[(".tidemark/baseline.json", &baseline_json(&raised))], &[]);
    r
}

#[test]
fn each_round_says_how_the_gate_was_used() {
    let r = gate_fixture("gate");
    let o = overview_of(&r, "one=one,two=two,three=HEAD", 10);
    let gate = |i: usize| o["rounds"][i]["gate"].clone();
    // The first round: a baseline, nothing to compare it with, no waiver.
    assert_eq!(gate(0)["waived"], 0);
    assert_eq!(gate(0)["baseline"]["entries"], 1);
    assert_eq!(gate(0)["baseline"]["sincePrevious"], Value::Null);
    // The second: one waiver, the rule's rate beside its findings; the mark held.
    assert_eq!(gate(1)["waived"], 1);
    assert_eq!(
        gate(1)["waiversByRule"]["complexity/parameters"],
        serde_json::json!({ "findings": 1, "waived": 1, "waiverRate": 0.5 })
    );
    assert_eq!(gate(1)["baseline"]["sincePrevious"]["raised"], 0);
    assert_eq!(gate(1)["baseline"]["sincePrevious"]["accepted"], serde_json::json!([]));
    // The third: one entry raised, one added — debt accepted, not paid.
    let since = &gate(2)["baseline"]["sincePrevious"];
    assert_eq!(
        (since["raised"].as_u64(), since["added"].as_u64(), since["lowered"].as_u64()),
        (Some(1), Some(1), Some(0))
    );
    assert_eq!(since["accepted"][0]["key"], "complexity|parameters|src/a.py|busy");
    assert_eq!(since["accepted"][0]["before"], serde_json::json!({ "n": 1 }));
    assert_eq!(since["accepted"][0]["after"], serde_json::json!({ "n": 2 }));
    assert_eq!(gate(2)["baseline"]["findings"], 3);
    let text = run(&Args { format: Format::Text, ..args(&r.0, "one=one,two=two,three=HEAD", 10) }).unwrap();
    assert!(text.lines().any(|l| l.split_whitespace().eq(["waived", "0", "1", "1"])), "{text}");
    assert!(text.lines().any(|l| l.split_whitespace().eq(["entries", "raised", "–", "0", "2"])), "{text}");
}

#[test]
fn a_round_without_a_readable_baseline_has_none_and_nothing_since() {
    let r = gate_fixture("no-baseline");
    r.commit(&[(".tidemark/baseline.json", "{ \"version\": 1, \"entries\": {} }\n")], &[]);
    let o = overview_of(&r, "three=HEAD~1,old=HEAD", 10);
    assert_eq!(o["rounds"][1]["gate"]["baseline"], Value::Null);
    assert_eq!(o["rounds"][0]["gate"]["baseline"]["sincePrevious"], Value::Null);
}

fn parsed(words: &[&str]) -> Result<Args, String> {
    parse(&words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>(), Path::new("/work"))
}

#[test]
fn every_option_listed_is_taken_and_a_mistyped_one_names_the_nearest() {
    for option in OPTIONS {
        assert!(parsed(&[option]).err().is_none_or(|e| !e.contains("unknown")), "{option}");
    }
    let e = parsed(&["--rot", "x"]).unwrap_err();
    assert_eq!(e, "unknown option \"--rot\"; did you mean --root? `tidemark overview --help` lists the options");
    assert!(parsed(&["--help", "--rot"]).unwrap().help);
    assert!(parsed(&["--root", "--help"]).unwrap_err().contains("needs a value"));
}
