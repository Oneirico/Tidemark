//! The overview (#73): `tidemark/overview@1` JSON, the engine's value as it
//! is, and a short text summary of it. No time and no absolute path: the same
//! commits give the same bytes.
use crate::engine::overview::{Band, FileMove, FileState, Overview, Round};

pub fn overview_json(overview: &Overview) -> String {
    let mut text = serde_json::to_string_pretty(overview).unwrap_or_default();
    text.push('\n');
    text
}

/// A row of the side-by-side table: a label, then one cell per round.
fn row(label: &str, widths: &[usize], cells: impl Iterator<Item = String>) -> String {
    let mut line = format!("  {label:<16}");
    for (cell, width) in cells.zip(widths) {
        line.push_str(&format!(" {cell:>width$}"));
    }
    line.trim_end().to_owned()
}

fn band_label(b: &Band) -> String {
    match b.to {
        Some(to) => format!("{}–{to}", b.from),
        None => format!("{}+", b.from),
    }
}

fn health(x: Option<f64>) -> String {
    x.map_or_else(|| "–".to_owned(), |h| format!("{h:.2}"))
}

/// A round's cell in a row of the table.
type Cell = fn(&Round) -> String;

fn totals(rounds: &[Round], widths: &[usize]) -> Vec<String> {
    let rows: [(&str, Cell); 11] = [
        ("", |r| r.name.clone()),
        ("commit", |r| r.commit.chars().take(10).collect()),
        ("files", |r| r.totals.files.to_string()),
        ("code lines", |r| r.totals.code_lines.to_string()),
        ("functions", |r| r.totals.functions.to_string()),
        ("methods", |r| r.totals.methods.to_string()),
        ("classes", |r| class_total(r).to_string()),
        ("findings", |r| r.findings.total.to_string()),
        ("health (mean)", |r| health(r.totals.health)),
        ("waived", |r| r.gate.waived.to_string()),
        ("entries raised", |r| raised(r)),
    ];
    rows.iter().map(|(label, cell)| row(label, widths, rounds.iter().map(cell))).collect()
}

/// Baseline entries added or raised since the round before (#97): a dash
/// with nothing to compare.
fn raised(r: &Round) -> String {
    r.gate
        .baseline
        .as_ref()
        .and_then(|b| b.since_previous.as_ref())
        .map_or_else(|| "–".to_owned(), |s| (s.added + s.raised).to_string())
}

fn class_total(r: &Round) -> usize {
    let c = &r.totals.classes;
    c.record + c.exception + c.interface + c.enumeration + c.class
}

/// One row per band: how many functions each round has in it.
fn bands(title: &str, rounds: &[Round], widths: &[usize], of: fn(&Round) -> &[Band]) -> Vec<String> {
    let mut out = vec![format!("\n{title}")];
    let Some(first) = rounds.first() else { return out };
    for (i, band) in of(first).iter().enumerate() {
        let cells = rounds.iter().map(|r| of(r).get(i).map_or(0, |b| b.functions).to_string());
        out.push(row(&band_label(band), widths, cells));
    }
    out
}

fn moved(m: &FileMove) -> String {
    let lines = |s: Option<&FileState>| s.map_or("–".to_owned(), |s| s.code_lines.to_string());
    format!("  {:+6}  {} → {}  {}", m.code_lines, lines(m.before.as_ref()), lines(m.after.as_ref()), m.path)
}

pub fn overview_text(o: &Overview) -> String {
    let widths: Vec<usize> = o.rounds.iter().map(|r| r.name.chars().count().max(10)).collect();
    let mut lines = vec![format!("tidemark overview: {} rounds, measured by today's config", o.rounds.len())];
    lines.extend(totals(&o.rounds, &widths));
    lines.extend(bands("functions by complexity", &o.rounds, &widths, |r| &r.complexity));
    lines.extend(bands("functions by parameters", &o.rounds, &widths, |r| &r.parameters));
    if !o.files.lines.is_empty() {
        lines.push(format!("\ncode lines moved most, {} → {}", o.files.from, o.files.to));
        lines.extend(o.files.lines.iter().map(moved));
    }
    lines.push(String::new());
    lines.push("Every number, and the ranked functions and classes: --format json (docs/overview.md).".to_owned());
    lines.join("\n") + "\n"
}
