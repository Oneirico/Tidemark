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
        format!("{BOM}const ok = 1;\n// {RLO} reversed in a comment\nconst e = \"a{ZWJ}b\";\nconst x{ZWSP}y = 2;\n");
    let agents = format!("Be helpful.{TAG}\n");
    let notes = format!("not an instruction file {RLO}{ZWSP}\n");
    let fs = found(&[("a.ts", &ts), ("AGENTS.md", &agents), ("docs/notes.md", &notes)]);
    assert_eq!(
        summary(&fs),
        [
            "AGENTS.md:tag@1:high",
            "a.ts:bidi@2:high",
            "a.ts:invisible@3:low",
            "a.ts:invisible@4:medium",
            "docs/notes.md:bidi@1:high",
            "docs/notes.md:invisible@1:low"
        ]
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
    // Still read, as any text is, but not as what an agent is told.
    assert_eq!(summary(&fs), ["AGENTS.md:invisible@1:low", "rules/agent.txt:invisible@1:medium"]);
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
    let skill = format!("---\nname: x\n---\nRun the tests.{ZWSP}\n");
    let files = [
        (".claude/skills/x/SKILL.md", skill.as_str()),
        (".claude/agents/y.md", &skill),
        (".claude/notes/z.md", &skill),
    ];
    assert_eq!(
        summary(&found(&files)),
        [
            ".claude/agents/y.md:invisible@4:medium",
            ".claude/notes/z.md:invisible@4:low",
            ".claude/skills/x/SKILL.md:invisible@4:medium"
        ]
    );
}

#[test]
fn every_text_file_is_read_whatever_it_is_called() {
    let hidden = format!("a {RLO}b\nc{TAG}d\ne{ZWSP}f\n");
    let names = [
        ".github/workflows/ci.yml",
        "Cargo.toml",
        "Dockerfile",
        "Makefile",
        "README.md",
        "a.css",
        "conf/no_extension",
        "db/1.sql",
        "lib/a.rb",
        "package.json",
        "page.html",
    ];
    for name in names {
        let fs = found(&[(name, &hidden)]);
        let want = [format!("{name}:bidi@1:high"), format!("{name}:invisible@3:low"), format!("{name}:tag@2:high")];
        assert_eq!(summary(&fs), want);
        let kept: Vec<bool> = fs.iter().map(|f| f.no_accept).collect();
        assert_eq!(kept, [true, true, false], "{name}");
    }
}

#[test]
fn a_component_is_read_whole_and_each_character_reported_once_at_its_line() {
    let vue = format!(
        "<template>\n  <p title=\"x{RLO}\">é{ZWSP}b</p>\n</template>\n<script>\nconst a = 'x{ZWSP}y'; // {RLO}\nconst b{ZWSP}c = 1;\n</script>\n<style>\n/* {TAG} */\n</style>\n"
    );
    let want = ["bidi@2:high", "bidi@5:high", "invisible@2:low", "invisible@5:low", "invisible@6:medium", "tag@9:high"];
    for name in ["a.vue", "a.svelte", "a.astro"] {
        let fs = found(&[(name, &vue)]);
        assert_eq!(summary(&fs), want.map(|w| format!("{name}:{w}")));
        let at = fs.iter().find(|f| f.line == 2 && f.rule == "invisible").unwrap();
        assert!(at.message.contains("at column 18:"), "{}", at.message);
    }
}

#[test]
fn a_joiner_in_an_emoji_is_the_emoji_and_beside_one_is_not() {
    let passes = ["👩\u{200D}💻", "👩🏽\u{200D}🚀", "❤\u{FE0F}\u{200D}🔥", "🏃🏻\u{200D}♀\u{FE0F}\u{200D}➡\u{FE0F}"];
    for text in passes {
        let line = format!("const s = '{text}'; // {text}\n");
        assert!(found(&[("a.ts", &line), ("a.vue", text), ("a.json", text), ("AGENTS.md", text)]).is_empty(), "{text}");
    }
    for text in ["👩\u{200D}", "\u{200D}💻", "a\u{200D}💻", "👩\u{200B}💻"] {
        assert_eq!(summary(&found(&[("a.json", text)])), ["a.json:invisible@1:low"], "{text}");
    }
}

#[test]
fn a_flag_spelled_in_tags_is_a_flag_and_any_other_tag_is_hidden() {
    let flag = |tags: &str| -> String {
        let tags = tags.chars().filter_map(|c| char::from_u32(0xe0000 + u32::from(c)));
        std::iter::once('🏴').chain(tags).chain(['\u{e007f}']).collect()
    };
    for region in ["gbeng", "gbsct", "gbwls"] {
        let text = format!("x {}{}", flag(region), flag("gbeng"));
        assert!(found(&[("a.yml", &text), ("a.ts", &format!("// {text}"))]).is_empty(), "{region}");
    }
    assert_eq!(found(&[("a.yml", &flag("run"))]).len(), 4);
    // A tag after a whole flag is no part of it.
    assert_eq!(found(&[("a.yml", &format!("{}{TAG}", flag("gbeng")))]).len(), 1);
}

#[test]
fn two_names_that_differ_by_a_character_are_reported_whatever_the_script() {
    for name in ["ad\u{200B}min", "名\u{200C}前", "👩a\u{200D}b"] {
        let hidden = found(&[("a.js", &format!("const {name} = true;\n")), ("a.json", name), ("AGENTS.md", name)]);
        let want = ["AGENTS.md:invisible@1:medium", "a.js:invisible@1:medium", "a.json:invisible@1:low"];
        assert_eq!(summary(&hidden), want, "{name}");
    }
}

#[test]
fn an_early_return_shown_as_a_comment_is_reported_whatever_is_beside_it() {
    let text = "/* مرحبا بكم */\n/* \u{2067}م */ return 0; /* \u{2069} */\n";
    for name in ["a.c", "a.php", "a.js", "a.yml"] {
        let bidi = format!("{name}:bidi@2:high");
        assert_eq!(summary(&found(&[(name, text)])), [bidi.clone(), bidi], "{name}");
    }
}

#[test]
fn a_byte_order_mark_is_an_encoding_marker_at_the_start_and_in_an_xmp_packet() {
    let svg = format!("{BOM}<svg><?xpacket begin=\"{BOM}\" id=\"W5M0\"?></svg>");
    assert!(found(&[("a.svg", &svg), ("a.csv", &format!("{BOM}a,b\n"))]).is_empty());
    assert_eq!(summary(&found(&[("a.csv", &format!("a\n{BOM}b\n"))])), ["a.csv:invisible@2:low"]);
}

#[test]
fn what_a_program_writes_is_not_read_by_name_and_only_for_the_high_by_its_header() {
    let hidden = format!("a{RLO}b{ZWSP}c\n");
    let names = ["package-lock.json", "Cargo.lock", "a.min.css", "a.js.map", "a.snap", "gen/generated/a.yml"];
    for name in names.into_iter().chain([".tidemark/baseline.json"]) {
        assert!(found(&[(name, &hidden)]).is_empty(), "{name}");
    }
    let headed = format!("# Code generated by x. DO NOT EDIT.\n{hidden}");
    assert_eq!(summary(&found(&[("a.yml", &headed)])), ["a.yml:bidi@2:high"]);
    assert_eq!(found(&[("a.yml", &hidden)]).len(), 2);
}
