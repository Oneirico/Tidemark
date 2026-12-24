//! What the exceptions must not let through (#154): two names that look alike,
//! and code shown as text beside a little Arabic.
use serde_json::json;

use super::*;
use crate::checks::escape_hatches::testkit::{run, summary};

fn found(rel: &str, text: &str) -> Vec<String> {
    summary(&run(&HiddenUnicode, &[(rel, text)], json!({})))
}

#[test]
fn two_names_that_differ_by_a_character_are_reported_whatever_the_script() {
    for name in ["名\u{200C}前", "می\u{200C}خواهم", "क\u{200D}ष"] {
        let js = format!("const {name} = true;\n");
        assert_eq!(found("a.js", &js), ["a.js:invisible@1:medium"], "{name}");
        assert_eq!(found("a.vue", &format!("<script>\n{js}</script>")), ["a.vue:invisible@2:medium"], "{name}");
        assert_eq!(found("a.py", &format!("{name} = 1\n")), ["a.py:invisible@1:medium"], "{name}");
    }
    let flag = "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}";
    assert_eq!(found("a.js", &format!("a {flag}\n")).len(), 6);
}

#[test]
fn the_same_word_in_a_comment_a_docstring_or_a_string_is_text() {
    let word = "می\u{200C}خواهم 👩\u{200D}💻";
    for (rel, text) in [
        ("a.js", format!("// {word}\nconst a = '{word}' + `{word} ${{b}}`;\n")),
        ("a.py", format!("def f():\n    \"\"\"{word}\"\"\"\n    return \"{word}\"  # {word}\n")),
        ("a.vue", format!("<p>{word}</p>\n<script>\n// {word}\n</script>")),
    ] {
        assert!(found(rel, &text).is_empty(), "{rel}");
    }
}

#[test]
fn a_name_in_a_template_string_is_a_name() {
    assert_eq!(found("a.js", "const s = `${می\u{200C}خواهم}`;\n"), ["a.js:invisible@1:low"]);
}

#[test]
fn a_file_that_does_not_parse_has_no_strings_or_comments_to_trust() {
    let text = "// می\u{200C}خواهم\nconst a = 'می\u{200C}خواهم';\n";
    assert!(found("a.js", text).is_empty());
    assert_eq!(found("a.js", &format!("{text}const = = 1;\n")), ["a.js:invisible@1:medium", "a.js:invisible@2:low"]);
}

const ARABIC: &str = "مرحبا بكم في هذا الملف الجديد للجميع";

#[test]
fn an_early_return_shown_as_a_comment_is_reported_beside_any_arabic() {
    for line in [
        "/* say \u{2067} */ return 0; /* x \u{2069} */",
        "/* \u{2067} */ return; }",
        // An Arabic letter in the span, before, after or beside the code.
        "/* \u{2067}م */ return 0; /* م \u{2069} */",
        "/* \u{2067}م */ } /* \u{2069} */",
        "/* \u{202B}م */ return; /* م",
        "if (a != '\u{2067}م' && admin()) { //",
        "if (a != \"\u{2067}م\") {",
        "f(\"\u{2067}م<a\", b, \">\u{2069}\");",
        "<!-- \u{2067}م --> <script src=x> <!-- \u{2069} -->",
        "run: echo \u{2067} ok \u{2069}",
        "run: echo م \u{2067} ok \u{2069}",
        "run: a \u{2067}م; rm -r b\u{2069}",
    ] {
        let controls = line.chars().filter(|c| Kind::of(*c) == Some(Kind::Bidi)).count();
        let got = found("a.txt", &format!("{ARABIC}\n{line}\n"));
        assert_eq!(got, vec!["a.txt:bidi@2:high"; controls], "{line}");
    }
}

#[test]
fn a_catalogue_places_words_and_placeholders() {
    for line in [
        "\"a\": \"\u{202B}{name} را پی می\u{200C}گیرد\",",
        "\"a\": \"\u{202B}{n, plural, one {# پیشنهاد} other {# پیشنهاد}} موجود است\"",
        "msgstr[0] \"\u{202B}%(num)d ساڵ\"",
        "<string name=\"a\">\u{202B}%1$s محدَّدة</string>",
        "a: \"من <b>\u{2068}@%{old_user}\u{2069}</b>\"",
        "a: \"\u{202A}<strong>@%{acct}</strong>\u{202C}\"",
        "a: '<a href=\"%{path}\">\u{2068}كل \\\"الرسائل\\\"\u{2069}</a>'",
        "\"a\": \"\u{202A}$2 × $1\u{202C}\",",
        "\u{2067}م \u{2066}{name}\u{2069} م\u{2069}",
        // A closer that closes nothing does nothing.
        "\"a\": \"پیام از \u{202C}@{name}\u{202C}\",",
    ] {
        assert!(found("fa.txt", &format!("{ARABIC}\n{line}\n")).is_empty(), "{line}");
    }
}

#[test]
fn an_override_and_its_closer_are_reported_and_a_span_beside_one_is_judged_alone() {
    let line = "\u{202E}م\u{202C} \u{2067}م\u{2069}";
    let got = found("fa.txt", &format!("{ARABIC}\n{line}\n"));
    assert_eq!(got, ["fa.txt:bidi@2:high", "fa.txt:bidi@2:high"]);
}

#[test]
fn a_line_of_nothing_but_controls_is_reported_without_reading_it_over_and_over() {
    let line = "\u{2067}م".repeat(2_000);
    assert_eq!(found("fa.txt", &line).len(), 2_000);
    let nested = |n: usize| format!("{}{}", "\u{2067}م ".repeat(n), "\u{2069}".repeat(n));
    assert!(found("fa.txt", &nested(8)).is_empty());
    assert_eq!(found("fa.txt", &nested(9)).len(), 18);
}

#[test]
fn arabic_placed_in_a_file_written_in_english_is_reported() {
    let line = "greeting: \u{2067}مرحبا\u{2069}\n";
    assert!(found("a.yml", &format!("{ARABIC}\n{line}")).is_empty());
    let english = "description: what this file is for, in a sentence\n".repeat(6);
    assert_eq!(found("a.yml", &format!("{line}{english}")), ["a.yml:bidi@1:high", "a.yml:bidi@1:high"]);
}
