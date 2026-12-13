use serde_json::Value;

use super::*;

#[test]
fn comments_and_trailing_commas_are_read_and_slashes_in_strings_are_kept() {
    let text = "{\n  // a comment\n  \"compilerOptions\": { /* block */\n    \"paths\": { \"@/*\": [\"./src/*\",], },\n    \"x\": \"http://a/*b*/\",\n  },\n}\n";
    let json: Value = serde_json::from_str(&strict(text)).unwrap();
    assert_eq!(json["compilerOptions"]["paths"]["@/*"][0], "./src/*");
    assert_eq!(json["compilerOptions"]["x"], "http://a/*b*/");
    assert_eq!(strict(r#"{"a": "\"//", "b": [1, 2]}"#), r#"{"a": "\"//", "b": [1, 2]}"#);
}

#[test]
fn a_byte_order_mark_and_a_doubled_comma_are_handled() {
    assert_eq!(object("\u{feff}{\"a\": 1,}").and_then(|o| o.get("a").cloned()), Some(Value::from(1)));
    assert_eq!(value("[1,,2]"), None, "a doubled comma is kept, and refused");
    assert_eq!(object("[1]"), None);
}
