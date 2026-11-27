//! V8 coverage, one file per test (#106): what `inspector`'s
//! `Profiler.takePreciseCoverage` returns after each test (it resets the
//! counts each time it is taken), or Playwright's `stopJSCoverage`, written
//! with the test it belongs to:
//!
//!   {"test": "test/app.test.js::parses one", "result": [<ScriptCoverage>…]}
//!
//! `result` is V8's own: per script its `url` and functions, each a list of
//! ranges (UTF-16 offsets) with how often they ran; the innermost range
//! holding a line's first character says whether the line ran. Offsets are
//! into the file as V8 loaded it, so a file compiled before it ran (not
//! Node's type stripping, which keeps every offset) does not match its source;
//! offsets past a file's end are refused rather than misread.
use std::path::Path;

use serde_json::Value;

use super::per_test::Ran;
use crate::checks::context::SourceFile;

/// Every `*.json` directly in `dir`, in name order.
pub(super) fn read_dir<'a>(
    dir: &Path,
    resolve: &dyn Fn(&str) -> Option<&'a SourceFile>,
    into: &mut Ran,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err("no .json file: no test's coverage was written".to_owned());
    }
    for path in paths {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        one(&text, resolve, into).map_err(|m| format!("{name}: {m}"))?;
    }
    Ok(())
}

fn one<'a>(text: &str, resolve: &dyn Fn(&str) -> Option<&'a SourceFile>, into: &mut Ran) -> Result<(), String> {
    let data: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let test = data.get("test").and_then(Value::as_str).filter(|t| !t.trim().is_empty());
    let test = test.ok_or("names no test: write {\"test\": …, \"result\": …}")?;
    let scripts = data.get("result").and_then(Value::as_array).ok_or("no result: not V8 coverage")?;
    for script in scripts {
        let Some(file) = script.get("url").and_then(Value::as_str).and_then(resolve) else { continue };
        let ranges = ranges_of(script).ok_or(format!("{}: functions are not V8's ranges", file.rel))?;
        for line in ran_lines(&file.text, &ranges).map_err(|m| format!("{}: {m}", file.rel))? {
            into.entry(file.rel.clone()).or_default().entry(line).or_default().insert(test.to_owned());
        }
    }
    Ok(())
}

/// Every range of every function: (start, end, count).
fn ranges_of(script: &Value) -> Option<Vec<(u64, u64, u64)>> {
    let mut out = Vec::new();
    for function in script.get("functions")?.as_array()? {
        for range in function.get("ranges")?.as_array()? {
            let at = |k: &str| range.get(k).and_then(Value::as_u64);
            out.push((at("startOffset")?, at("endOffset")?, at("count")?));
        }
    }
    Some(out)
}

/// The lines (1-based) whose first character's innermost range ran.
fn ran_lines(text: &str, ranges: &[(u64, u64, u64)]) -> Result<Vec<u32>, String> {
    let units = |s: &str| s.chars().map(|c| c.len_utf16() as u64).sum::<u64>();
    let length = units(text);
    if ranges.iter().any(|r| r.1 > length) {
        return Err("offsets past the file's end: the coverage of compiled code, not of this source".to_owned());
    }
    let (mut out, mut offset) = (Vec::new(), 0u64);
    for (row, line) in text.split_inclusive('\n').enumerate() {
        let lead: u64 = line.chars().take_while(|c| c.is_whitespace()).map(|c| c.len_utf16() as u64).sum();
        let first = offset + lead;
        offset += units(line);
        if line.trim().is_empty() {
            continue;
        }
        let inner = ranges.iter().filter(|r| r.0 <= first && first < r.1).min_by_key(|r| r.1 - r.0);
        if inner.is_some_and(|r| r.2 > 0) {
            out.extend(u32::try_from(row + 1).ok());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_ran_when_its_innermost_range_did() {
        // The script ran once; f (offsets 0..32) once; its `if` block (17..30) never.
        let text = "function f() {\n  if (x) {\n  }\n}\nf();\n";
        let ranges = [(0, 37, 1), (0, 32, 1), (17, 30, 0)];
        assert_eq!(ran_lines(text, &ranges), Ok(vec![1, 4, 5]));
        assert_eq!(ran_lines(text, &[(0, 37, 1), (0, 32, 0)]), Ok(vec![5]));
    }

    #[test]
    fn offsets_count_utf16_and_none_may_pass_the_end() {
        // "é" is one UTF-16 unit, two bytes; "😀" two units, four bytes.
        let text = "é😀\nf();\n";
        assert_eq!(ran_lines(text, &[(0, 9, 1), (0, 4, 0)]), Ok(vec![2]));
        assert!(ran_lines(text, &[(0, 10, 1)]).unwrap_err().contains("past the file's end"));
    }
}
