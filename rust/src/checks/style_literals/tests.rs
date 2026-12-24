use serde_json::json;

use super::*;
use crate::checks::test_count::harness::findings;

/// `file:rule:message`, in order found.
fn found(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    findings(&StyleLiterals, settings, files).iter().map(|f| format!("{}:{}:{}", f.line, f.rule, f.message)).collect()
}

fn kinds(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    findings(&StyleLiterals, settings, files)
        .iter()
        .map(|f| format!("{} {}", f.rule, f.message.split(':').next().unwrap_or_default()))
        .collect()
}

#[test]
fn sizes_colours_and_z_index_typed_into_a_jsx_style_are_counted() {
    let tsx = r##"export const Card = () => (
  <div style={{ padding: 12, marginTop: "8px", fontSize: "0.9rem", color: "#333", background: "rgba(0,0,0,.4)", zIndex: 1000 }} />
);
"##;
    let all = findings(&StyleLiterals, json!({}), &[("src/Card.tsx", tsx)]);
    let got: Vec<(&str, &str, u32)> = all.iter().map(|f| (f.rule.as_str(), f.key.as_str(), f.line)).collect();
    assert_eq!(
        got,
        [
            ("size", "size", 2),
            ("size", "size", 2),
            ("size", "size", 2),
            ("colour", "colour", 2),
            ("colour", "colour", 2),
            ("z-index", "z-index", 2),
        ]
    );
    let z = all.iter().find(|f| f.rule == "z-index").map(|f| (f.severity, f.message.as_str()));
    assert_eq!(
        z,
        Some((
            Severity::Medium,
            "`zIndex: 1000`: a stacking order chosen by hand; take it from one shared z-index scale"
        ))
    );
    assert!(all.iter().filter(|f| f.rule != "z-index").all(|f| f.severity == Severity::Low));
}

#[test]
fn values_from_tokens_and_the_allowances_are_not() {
    // The nearest false positives: every value here is a token or no step on a scale.
    let tsx = r##"const Box = ({ dense }) => (
  <div style={{ padding: space.md, margin: 0, gap: tokens.gap(2), width: "100%", height: "auto",
    color: T.ink, background: "var(--surface)", border: `1px solid ${T.line}`, zIndex: Z.modal,
    minHeight: "100vh", display: "flex", fontWeight: 700, opacity: 0.5, flex: 1, "--gap": "8px" }} />
);
"##;
    assert_eq!(found(json!({}), &[("src/Box.tsx", tsx)]), Vec::<String>::new());
}

#[test]
fn every_form_a_style_object_takes() {
    let tsx = r##"import type { CSSProperties } from "react";
const panel: CSSProperties = { padding: 16 };
const Theme = { ink: "#111", gap: 8 };
const cardStyle = { margin: 4 };
const styles: Record<string, CSSProperties> = { root: { gap: 2, "&:hover": { color: "#fff" } } };
const chip = (on: boolean): CSSProperties => ({ borderRadius: on ? 6 : 3 });
function btn(): React.CSSProperties { if (x) { return { width: 40 }; } return { height: 41 }; }
const sheet = StyleSheet.create({ row: { paddingHorizontal: 5 } });
const x = { top: 7 } satisfies CSSProperties;
const opts = { rowStyle: { lineHeight: 1.4 }, size: 12 };
const El = () => <a labelStyle={[base, dense && { left: 9 }]} style={merge({ right: 10 }, extra)} />;
"##;
    assert_eq!(
        kinds(json!({}), &[("src/forms.tsx", tsx)]),
        [
            "size `padding",
            "size `margin",
            "size `gap",
            "colour `color",
            "size `borderRadius",
            "size `borderRadius",
            "size `width",
            "size `height",
            "size `paddingHorizontal",
            "size `top",
            "size `lineHeight",
            "size `left",
            "size `right",
        ]
    );
}

#[test]
fn a_colour_in_a_jsx_attribute_counts_and_its_geometry_does_not() {
    let tsx = r##"const Icon = () => (
  <svg width="24" height={24} viewBox="0 0 24 24" fill="none">
    <stop stopColor="rgb(255,255,255)" offset="60%" />
    <path stroke={"#333"} strokeWidth="2" fill={T.ink} className="a #fff" />
    <a href="#fade" title="#bad">x</a>
  </svg>
);
"##;
    assert_eq!(kinds(json!({}), &[("src/Icon.tsx", tsx)]), ["colour `stopColor", "colour `stroke"]);
}

#[test]
fn a_string_counts_by_its_parts_and_a_custom_property_is_a_token() {
    let tsx = r##"const s: CSSProperties = {
  padding: "0 8px", margin: "0 auto", width: "calc(100% - 24px)", height: "calc(var(--h) - 4px)",
  "padding-top": 3, zIndex: "10", boxShadow: "0 2px 4px hsl(0 0% 0% / .2)",
};
"##;
    assert_eq!(
        found(json!({}), &[("src/s.ts", tsx)]),
        [
            "2:size:`padding: \"0 8px\"`: a size typed by hand; take it from the spacing and type scale (a token)",
            "2:size:`width: \"calc(100% - 24px)\"`: a size typed by hand; take it from the spacing and type scale (a token)",
            "3:size:`paddingTop: 3`: a size typed by hand; take it from the spacing and type scale (a token)",
            "3:z-index:`zIndex: \"10\"`: a stacking order chosen by hand; take it from one shared z-index scale",
            "3:colour:`boxShadow: \"0 2px 4px hsl(0 0% 0% / .2)\"`: a colour typed by hand; take it from the theme's colour tokens",
        ]
    );
}

#[test]
fn objects_that_are_not_styles_and_tests_are_not_read() {
    let ts = r##"const config = { padding: 12, color: "#333", zIndex: 5 };
const theme = { brand: "#0af" };
call({ width: 40 });
const { style } = props;
"##;
    let test = "it('renders', () => { render(<div style={{ padding: 3 }} />); });\n";
    let files = [("src/config.ts", ts), ("src/a.test.tsx", test), ("src/a.py", "style = {'padding': 3}\n")];
    assert_eq!(found(json!({}), &files), Vec::<String>::new());
}

#[test]
fn the_settings_change_what_counts() {
    let tsx = r##"const s: CSSProperties = { padding: 0, margin: 1, width: "50%", letterSpacing: 2, color: "#000", zIndex: 1 };
"##;
    let files = [("src/s.tsx", tsx), ("src/theme/tokens.ts", "export const style = { padding: 8 };\n")];
    // Without `tokens`, the file that defines them is read like any other.
    assert_eq!(kinds(json!({}), &files), ["size `margin", "colour `color", "z-index `zIndex", "size `padding"]);
    let settings = json!({
        "sizes": ["width", "letter*"],
        "allow": ["1"],
        "percentages": false,
        "ignore": ["colour", "z-index"],
        "tokens": ["src/theme/**"],
    });
    assert_eq!(kinds(settings, &files), ["size `width", "size `letterSpacing"]);
}

#[test]
fn a_misspelt_or_mistyped_setting_is_refused() {
    let refused = |s: Value| StyleLiterals.validate(s.as_object().unwrap_or(&Map::new()));
    assert_eq!(refused(json!({"size": []})), Err("size: unknown setting".into()));
    assert_eq!(refused(json!({"allow": [0]})), Err("allow: expected an array of strings".into()));
    assert_eq!(refused(json!({"percentages": "yes"})), Err("percentages: expected true or false".into()));
    assert_eq!(
        refused(json!({"ignore": ["sizes"]})),
        Err("ignore: sizes is not a kind (size, colour, z-index, undefined-token)".into())
    );
}

#[test]
fn a_property_pattern_matches_with_its_wildcards() {
    use rules::wildcard;
    let cases = [
        ("padding*", "padding", true),
        ("padding*", "paddingTop", true),
        ("padding*", "margin", false),
        ("border*Radius", "borderTopLeftRadius", true),
        ("border*Radius", "borderRadius", true),
        ("border*Radius", "borderWidth", false),
        ("gap", "gap", true),
        ("gap", "rowGap", false),
    ];
    for (pattern, name, expected) in cases {
        assert_eq!(wildcard(pattern, name), expected, "{pattern} ~ {name}");
    }
}
