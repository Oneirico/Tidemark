use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::engine::overview::{
    Accepted, BaselineUse, ClassCounts, Count, Findings, Moves, Since, Totals, Usage, WaiverRate,
};
use crate::report::overview_json;

/// What a file name may hold: markup, both quotes, an ampersand, the end of
/// the page's own style block.
const PLANT: &str = "<script>alert(\"x\")</script>&</style>'";

/// The text a reader sees: the style block and every tag gone, the named
/// entities read back. Geometry sits in attributes and so is not text.
fn visible(page: &str) -> String {
    let page = match (page.find("<style>"), page.find("</style>")) {
        (Some(a), Some(b)) => format!("{}{}", &page[..a], &page[b..]),
        _ => page.to_owned(),
    };
    let mut out = String::new();
    let mut tag = false;
    for c in page.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Every run of digits, with a decimal part when it has one.
fn numbers(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let decimal_point =
            *c == '.' && !cur.is_empty() && !cur.contains('.') && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if c.is_ascii_digit() || decimal_point {
            cur.push(*c);
        } else if !cur.is_empty() {
            out.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.insert(cur);
    }
    out
}

/// The numbers a page shows that its JSON does not hold.
pub(crate) fn strays(page: &str, json: &str) -> Vec<String> {
    let known = numbers(json);
    numbers(&visible(page)).into_iter().filter(|n| !known.contains(n)).collect()
}

/// Nothing the page could fetch, load or run.
pub(crate) fn assert_self_contained(page: &str) {
    for banned in ["http://", "https://", "src=", "@import", "<script", "url(", "<link", "<img", "<iframe"] {
        assert!(!page.contains(banned), "the page holds {banned}");
    }
}

fn function(file: &str, key: &str, owner: Option<&str>, complexity: u64, params: u64, score: f64) -> FunctionRow {
    FunctionRow {
        file: file.to_owned(),
        key: key.to_owned(),
        owner: owner.map(str::to_owned),
        line: 47,
        complexity,
        params,
        lines: 63,
        score,
    }
}

fn band(from: u64, to: Option<u64>, functions: usize) -> Band {
    Band { from, to, functions }
}

fn round(name: &str, commit: &str, code_lines: u64, health: Option<f64>, planted: &str) -> Round {
    let file = format!("src/{planted}.py");
    let by_rule: BTreeMap<String, usize> =
        [(format!("size/{planted}"), 3), ("complexity/parameters".to_owned(), 2)].into();
    Round {
        name: name.to_owned(),
        reference: format!("{name}-{planted}"),
        commit: commit.to_owned(),
        totals: Totals {
            files: 31,
            test_files: 9,
            code_lines,
            test_code_lines: 412,
            functions: 128,
            methods: 44,
            classes: ClassCounts { record: 2, exception: 1, interface: 0, enumeration: 3, class: 17 },
            health,
        },
        findings: Findings { total: 5, by_rule, by_directory: [(planted.to_owned(), 4), (".".to_owned(), 1)].into() },
        complexity: vec![
            band(1, Some(5), 90),
            band(6, Some(10), 25),
            band(11, Some(15), 8),
            band(16, Some(25), 4),
            band(26, None, 1),
        ],
        parameters: vec![band(0, Some(2), 100), band(3, Some(5), 22), band(6, Some(8), 6), band(9, None, 0)],
        most_complex: vec![function(&file, &format!("{planted}fn"), Some(planted), 29, 4, 3.15)],
        widest: vec![function(&file, "wide", None, 7, 11, 6.5)],
        largest_classes: vec![ClassRow {
            file,
            name: format!("{planted}Class"),
            kind: "class".to_owned(),
            methods: 14,
            code_lines: 211,
            line: 8,
        }],
        gate: gate(planted),
    }
}

/// A round's gate (#97): a waived rule named by `planted`, and a baseline
/// that took on one entry since the round before.
fn gate(planted: &str) -> Usage {
    let rate = WaiverRate { findings: 7, waived: 2, waiver_rate: 0.222 };
    let accepted = Accepted {
        key: format!("size|lines|src/{planted}.py|src/{planted}.py"),
        before: Some(Count { n: 1, m: Some(420), ms: vec![] }),
        after: Count { n: 2, m: Some(455), ms: vec![455, 130] },
    };
    let since = Since { added: 0, raised: 1, lowered: 3, removed: 2, floors_lowered: 0, accepted: vec![accepted] };
    Usage {
        waived: 2,
        waivers_by_rule: [(format!("complexity/{planted}"), rate)].into(),
        baseline: Some(BaselineUse { entries: 19, findings: 26, floors: 4, since_previous: Some(since) }),
    }
}

fn overview(planted: &str) -> Overview {
    let before = FileState { code_lines: 120, functions: 6, findings: 2, health: Some(6.42) };
    let after = FileState { code_lines: 75, functions: 4, findings: 0, health: Some(8.17) };
    let moved = FileMove {
        path: format!("lib/{planted}.rs"),
        before: Some(before),
        after: Some(after),
        code_lines: -45,
        health: Some(1.75),
    };
    let added =
        FileMove { path: "lib/new.rs".to_owned(), before: None, after: Some(after), code_lines: 75, health: None };
    Overview {
        format: crate::engine::overview::FORMAT,
        tidemark: "0.9.3".to_owned(),
        health_model: crate::engine::health::MODEL,
        top: 10,
        rounds: vec![
            round("initial", "4b1e0c9d2a7f3e5b6c8d9e0f1a2b3c4d5e6f7a8b", 1234, None, planted),
            round(&format!("round1{planted}"), "9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d", 1301, Some(7.35), planted),
        ],
        files: Moves {
            from: "initial".to_owned(),
            to: format!("round1{planted}"),
            lines: vec![moved.clone(), added],
            health: vec![moved],
        },
    }
}

#[test]
fn what_a_file_or_function_name_holds_is_escaped_never_run() {
    let page = overview_html(&overview(PLANT));
    assert!(!page.contains("<script"), "a planted tag reached the page");
    assert_eq!(page.matches("</style>").count(), 1, "only the page's own style block ends");
    assert!(page.contains("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;&amp;&lt;/style&gt;&apos;"));
    // A raw quote or ampersand from the data would break out of an attribute
    // or start an entity: every one on the page is the page's own.
    let text = visible(&page);
    for shown in [
        format!("src/{PLANT}.py"),
        format!("{PLANT}fn"),
        format!("{PLANT}Class"),
        format!("size/{PLANT}"),
        format!("round1{PLANT}"),
        format!("lib/{PLANT}.rs"),
        format!("complexity/{PLANT}"),
        format!("size|lines|src/{PLANT}.py|src/{PLANT}.py"),
    ] {
        assert!(text.contains(&shown), "{shown} does not read back as it was");
    }
    assert!(!page.contains("\"x\""));
    assert!(!page.contains("&</"));
}

#[test]
fn the_nearest_false_positive_an_ordinary_name_reads_as_written() {
    let page = overview_html(&overview("plain_name-1"));
    assert!(page.contains("src/plain_name-1.py"));
    assert!(page.contains("<code>plain_name-1fn</code>"));
}

#[test]
fn the_page_fetches_nothing() {
    let page = overview_html(&overview("plain"));
    assert_self_contained(&page);
    assert!(page.contains("default-src 'none'"));
    assert!(page.contains("<svg"), "the charts are inline");
}

#[test]
fn the_ban_list_catches_a_page_that_would_fetch() {
    for bad in ["<img src=x>", "@import 'a.css';", "see https://example.test", "http://x"] {
        let r = std::panic::catch_unwind(|| assert_self_contained(bad));
        assert!(r.is_err(), "{bad} passed");
    }
}

#[test]
fn every_number_on_the_page_is_one_from_the_json() {
    for planted in ["plain", PLANT, "v2.0.11"] {
        let o = overview(planted);
        let page = overview_html(&o);
        assert_eq!(strays(&page, &overview_json(&o)), Vec::<String>::new(), "{planted}");
    }
}

#[test]
fn the_number_check_catches_a_number_the_json_does_not_hold() {
    let o = overview("plain");
    let page = overview_html(&o).replace("</main>", "<p>98765 and 7.36</p></main>");
    assert_eq!(strays(&page, &overview_json(&o)), ["7.36", "98765"]);
}

#[test]
fn a_null_is_a_dash_and_numbers_are_written_as_the_json_writes_them() {
    let page = overview_html(&overview("plain"));
    // `initial` has no health: a dash, never a 0.
    assert!(page.contains("<th scope=\"row\">Mean health</th><td class=\"n\">–</td><td class=\"n\">7.35</td>"));
    assert_eq!(num(6.5), "6.5");
    assert_eq!(num(7.0), "7");
    assert!(page.contains("<td class=\"n\">-45</td>"));
    assert!(page.contains("<span class=\"absent\">absent</span>"), "a file new in the last round");
}

#[test]
fn the_gate_sits_beside_the_health_trend_with_its_rates_and_accepted_debt() {
    let page = overview_html(&overview("plain"));
    let gate = page.find("How the gate was used").unwrap();
    assert!(page.find("<h2>Findings</h2>").unwrap() > gate, "right after the totals");
    assert!(page[gate..].contains("<figcaption>Mean health</figcaption>"));
    assert!(page.contains("<th scope=\"row\">Entries raised</th><td class=\"n\">1</td>"));
    assert!(page.contains("<td class=\"n\">2 (0.222)</td>"), "waived, then the rate");
    assert!(page.contains("1 (measure 420)") && page.contains("2 (measures 455, 130)"));
    // The nearest false positive: no waiver and no baseline is said, never drawn as 0.
    let mut quiet = overview("plain");
    for r in &mut quiet.rounds {
        r.gate = Usage::default();
    }
    let page = overview_html(&quiet);
    assert!(page.contains("Waivers by rule: none in any round."));
    assert!(page.contains("<th scope=\"row\">Baseline entries</th><td class=\"n\">–</td><td class=\"n\">–</td>"));
    assert!(!page.contains("debt accepted"));
}

#[test]
fn the_same_overview_gives_the_same_bytes() {
    assert_eq!(overview_html(&overview("plain")), overview_html(&overview("plain")));
}
