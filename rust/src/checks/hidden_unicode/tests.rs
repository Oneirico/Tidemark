use serde_json::json;

use super::*;
use crate::checks::escape_hatches::testkit::{run, summary};

const RLO: char = '\u{202E}';
const ZWSP: char = '\u{200B}';
const ZWJ: char = '\u{200D}';
const TAG: char = '\u{E0041}';
const BOM: char = '\u{FEFF}';

fn found(files: &[(&str, &str)]) -> Vec<Finding> {
    run(&HiddenUnicode, files, json!({}))
}

#[test]
fn bidi_and_tag_are_high_anywhere_zero_width_in_a_string_is_low() {
    let ts =
        format!("{BOM}const ok = 1;\n// {RLO} reversed in a comment\nconst e = \"👩{ZWJ}💻\";\nconst x{ZWSP}y = 2;\n");
    let agents = format!("Be helpful.{TAG}\n");
    let notes = format!("not an instruction file {RLO}\n");
    let fs = found(&[("a.ts", &ts), ("AGENTS.md", &agents), ("docs/notes.md", &notes)]);
    assert_eq!(
        summary(&fs),
        ["AGENTS.md:tag@1:high", "a.ts:bidi@2:high", "a.ts:invisible@3:low", "a.ts:invisible@4:medium"]
    );
    let bidi = fs.iter().find(|f| f.rule == "bidi").unwrap();
    assert!(bidi.message.starts_with("U+202E (bidi) at column 4:"), "{}", bidi.message);
    assert_eq!(bidi.key, "bidi|U+202E");
    assert!(bidi.no_accept);
    let quoted = fs.iter().find(|f| f.line == 3).unwrap();
    assert!(quoted.message.ends_with("write it as an escape (\\u200D)"), "{}", quoted.message);
    assert!(!quoted.no_accept);
}

#[test]
fn a_bidi_override_inside_a_string_is_still_high() {
    let fs = found(&[("a.py", &format!("s = \"abc{RLO}def\"\n"))]);
    assert_eq!(summary(&fs), ["a.py:bidi@1:high"]);
}

#[test]
fn columns_count_utf16_units_and_astral_escapes_use_braces() {
    let fs = found(&[("a.js", &format!("const s = '😀{TAG}';\n"))]);
    assert_eq!(fs.len(), 1);
    assert!(fs[0].message.starts_with("U+E0041 (tag) at column 14:"), "{}", fs[0].message);
    assert!(fs[0].message.contains("\\u{E0041}"), "{}", fs[0].message);
}

// The JavaScript read a docstring as blanked prose, as a comment; so does this.
#[test]
fn a_zero_width_space_in_a_docstring_is_not_lowered_but_one_in_a_string_is() {
    let py = format!("def f():\n    \"\"\"Doc{ZWSP}.\"\"\"\n    return \"a{ZWSP}b\"\n");
    assert_eq!(summary(&found(&[("a.py", &py)])), ["a.py:invisible@2:medium", "a.py:invisible@3:low"]);
}

#[test]
fn a_bom_opening_a_file_is_an_encoding_marker_but_not_elsewhere() {
    let fs = found(&[("a.sh", &format!("{BOM}echo hi\n")), ("b.jl", &format!("x = 1\n{BOM}y = 2\n"))]);
    assert_eq!(summary(&fs), ["b.jl:invisible@2:medium"]);
}

#[test]
fn ordinary_unicode_is_not_hidden() {
    assert!(
        found(&[("a.ts", "const s = 'héllo — “quoted” 你好 👩\u{200D}💻';\n".replace('\u{200D}', "").as_str())])
            .is_empty()
    );
    assert!(found(&[("CLAUDE.md", "Plain instructions — with an em dash.\n")]).is_empty());
}

#[test]
fn instruction_files_follow_the_setting() {
    let files = [("rules/agent.txt", format!("x{ZWSP}\n")), ("AGENTS.md", format!("y{ZWSP}\n"))];
    let files: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    let fs = run(&HiddenUnicode, &files, json!({"instructionFiles": ["rules/*.txt"]}));
    assert_eq!(summary(&fs), ["rules/agent.txt:invisible@1:medium"]);
    let nested = [(".claude/commands/x.md", format!("{TAG}\n")), ("sub/AGENTS.md", format!("{TAG}\n"))];
    let nested: Vec<(&str, &str)> = nested.iter().map(|(r, t)| (*r, t.as_str())).collect();
    assert_eq!(summary(&found(&nested)), [".claude/commands/x.md:tag@1:high", "sub/AGENTS.md:tag@1:high"]);
}

#[test]
fn settings_are_checked() {
    let check = |v: Value| HiddenUnicode.validate(v.as_object().unwrap());
    assert_eq!(check(json!({"instructionFiles": ["AGENTS.md"]})), Ok(()));
    assert!(check(json!({"instructionFiles": [1]})).is_err());
    assert_eq!(check(json!({"files": []})), Err("files: unknown setting".to_owned()));
}

#[test]
fn a_skill_sub_agent_or_command_is_an_instruction_file() {
    let skill = format!("---\nname: x\n---\nRun the tests.{TAG}\n");
    let files = [
        (".claude/skills/x/SKILL.md", skill.as_str()),
        (".claude/agents/y.md", &skill),
        (".claude/notes/z.md", &skill),
    ];
    assert_eq!(summary(&found(&files)), [".claude/agents/y.md:tag@4:high", ".claude/skills/x/SKILL.md:tag@4:high"]);
}
