//! LCOV's tracefile, as far as Tidemark reads it: `SF` opens a file's
//! record, `DA:<line>,<hits>` says how often a line ran, `end_of_record`
//! closes it. Every other record (`TN`, `FN`, `BRDA`, the totals) is left:
//! which lines ran is the one fact every collector writes the same way.
use std::collections::BTreeMap;

/// Per source path as written in `SF`: line (1-based) → hits.
pub type Hits = BTreeMap<String, BTreeMap<u32, u64>>;

/// Add `text`'s records to `into`; the same file twice (one per test run)
/// adds its hits up. A `DA` outside a record or not two numbers is an error:
/// a half-read file would pass code no layer ran.
pub fn read(text: &str, into: &mut Hits) -> Result<usize, String> {
    let mut current: Option<String> = None;
    let mut records = 0;
    for (i, line) in text.lines().enumerate() {
        let at = |m: &str| format!("line {}: {m}", i + 1);
        let line = line.trim();
        if let Some(path) = line.strip_prefix("SF:") {
            if path.trim().is_empty() {
                return Err(at("SF names no file"));
            }
            current = Some(path.trim().to_owned());
            into.entry(path.trim().to_owned()).or_default();
            records += 1;
        } else if line == "end_of_record" {
            current = None;
        } else if let Some(rest) = line.strip_prefix("DA:") {
            let file = current.as_ref().ok_or_else(|| at("DA outside an SF record"))?;
            let (n, hits) = da(rest).ok_or_else(|| at("DA is not <line>,<hits>"))?;
            let lines = into.entry(file.clone()).or_default();
            let was = lines.entry(n).or_insert(0);
            *was = was.saturating_add(hits);
        }
    }
    Ok(records)
}

/// `<line>,<hits>[,<checksum>]`. Some collectors write a negative count for
/// a line they could not attribute; it ran no more than zero times.
fn da(rest: &str) -> Option<(u32, u64)> {
    let mut parts = rest.split(',');
    let line: u32 = parts.next()?.trim().parse().ok().filter(|n| *n > 0)?;
    let hits: i64 = parts.next()?.trim().parse().ok()?;
    Some((line, u64::try_from(hits).unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lines_and_adds_up_a_file_named_twice() {
        let mut hits = Hits::new();
        let text =
            "TN:\nSF:src/a.js\nFN:1,a\nDA:1,2\nDA:2,0\nend_of_record\nSF:src/a.js\nDA:2,3\nDA:3,-1\nend_of_record\n";
        assert_eq!(read(text, &mut hits), Ok(2));
        assert_eq!(hits["src/a.js"], BTreeMap::from([(1, 2), (2, 3), (3, 0)]));
    }

    #[test]
    fn a_line_outside_a_record_or_malformed_is_refused() {
        let mut hits = Hits::new();
        assert_eq!(read("DA:1,1\n", &mut hits), Err("line 1: DA outside an SF record".to_owned()));
        assert_eq!(read("SF:a\nDA:x,1\n", &mut hits), Err("line 2: DA is not <line>,<hits>".to_owned()));
        assert_eq!(read("SF:a\nDA:0,1\n", &mut hits), Err("line 2: DA is not <line>,<hits>".to_owned()));
        assert_eq!(read("SF: \n", &mut hits), Err("line 1: SF names no file".to_owned()));
        // The nearest that passes: a checksum after the count, CRLF endings.
        assert_eq!(read("SF:b\r\nDA:4,1,abc\r\nend_of_record\r\n", &mut hits), Ok(1));
        assert_eq!(hits["b"], BTreeMap::from([(4, 1)]));
    }
}
