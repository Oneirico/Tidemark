//! The overview (#74) as one page a CI run can keep as an artifact: drawn
//! from the `tidemark/overview@1` value whole, never recomputed, so every
//! number on it is one the JSON holds. Self-contained — inline CSS and inline
//! SVG, no script, font, image or fetch — and every string from the scanned
//! repository (a path, a name, a rule, a ref) goes through `esc`: an artifact
//! page must not run what a file name holds. A Content-Security-Policy that
//! allows nothing but the inline style is the second wall, not the first.
use serde::{Serialize, Serializer};

use crate::engine::health::number;
use crate::engine::overview::{Band, ClassRow, FileMove, FileState, FunctionRow, Overview, Round};

mod gate;
mod style;
mod svg;

#[cfg(test)]
pub(crate) mod tests;

/// Text and attribute contexts alike: `&`, `<`, `>`, both quotes. Named
/// entities only, so an escape never puts a digit on the page.
pub(crate) fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// A float as the JSON writes it: the same serializer, so the same digits.
struct Json(f64);

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        number(&self.0, s)
    }
}

pub(crate) fn num(x: f64) -> String {
    serde_json::to_string(&Json(x)).unwrap_or_default()
}

/// A JSON `null` is a dash, never a made-up 0.
fn maybe(x: Option<f64>) -> String {
    x.map_or_else(|| "–".to_owned(), num)
}

pub(crate) fn band_label(b: &Band) -> String {
    match b.to {
        Some(to) => format!("{}–{to}", b.from),
        None => format!("{}+", b.from),
    }
}

fn th_rounds(rounds: &[Round]) -> String {
    rounds.iter().map(|r| format!("<th class=\"n\">{}</th>", esc(&r.name))).collect()
}

/// A table with a label column and one column per round.
fn side_by_side(caption: &str, label: &str, rows: &[(String, Vec<String>)], rounds: &[Round]) -> String {
    let mut t = format!(
        "<table><caption>{caption}</caption><thead><tr><th>{label}</th>{}</tr></thead><tbody>",
        th_rounds(rounds)
    );
    for (name, cells) in rows {
        t.push_str(&format!("<tr><th scope=\"row\">{name}</th>"));
        t.extend(cells.iter().map(|c| format!("<td class=\"n\">{c}</td>")));
        t.push_str("</tr>");
    }
    t + "</tbody></table>"
}

fn header(o: &Overview) -> String {
    let rows: String = o
        .rounds
        .iter()
        .map(|r| {
            format!(
                "<tr><th scope=\"row\">{}</th><td><code>{}</code></td><td><code class=\"id\">{}</code></td></tr>",
                esc(&r.name),
                esc(&r.reference),
                esc(&r.commit)
            )
        })
        .collect();
    format!(
        "<header><h1>Tidemark overview</h1><p class=\"lede\">Each round's tree, read from git's objects and \
         measured by today's config. Report only: nothing here gates.</p>\
         <table class=\"rounds\"><caption>Rounds</caption><thead><tr><th>Round</th><th>Ref</th><th>Commit</th>\
         </tr></thead><tbody>{rows}</tbody></table></header>"
    )
}

/// A round's cell in the totals table.
type Cell = fn(&Round) -> String;

fn totals(o: &Overview) -> String {
    let cells: [(&str, Cell); 14] = [
        ("Files", |r| r.totals.files.to_string()),
        ("Test files", |r| r.totals.test_files.to_string()),
        ("Code lines", |r| r.totals.code_lines.to_string()),
        ("Test code lines", |r| r.totals.test_code_lines.to_string()),
        ("Functions", |r| r.totals.functions.to_string()),
        ("Methods", |r| r.totals.methods.to_string()),
        ("Classes: class", |r| r.totals.classes.class.to_string()),
        ("Classes: record", |r| r.totals.classes.record.to_string()),
        ("Classes: exception", |r| r.totals.classes.exception.to_string()),
        ("Classes: interface", |r| r.totals.classes.interface.to_string()),
        ("Classes: enum", |r| r.totals.classes.enumeration.to_string()),
        ("Findings", |r| r.findings.total.to_string()),
        ("Mean health", |r| maybe(r.totals.health)),
        ("Most complex", |r| r.most_complex.first().map_or("–".to_owned(), |f| f.complexity.to_string())),
    ];
    let rows: Vec<(String, Vec<String>)> =
        cells.iter().map(|(label, cell)| ((*label).to_owned(), o.rounds.iter().map(cell).collect())).collect();
    let charts = [
        svg::round_bars("Code lines", &bars(o, |r| Some(r.totals.code_lines as f64)), None),
        svg::round_bars("Functions", &bars(o, |r| Some(r.totals.functions as f64)), None),
        svg::round_bars("Findings", &bars(o, |r| Some(r.findings.total as f64)), None),
        svg::round_bars("Mean health", &bars(o, |r| r.totals.health), Some(10.0)),
    ];
    format!(
        "<section><h2>Totals</h2><div class=\"multiples\">{}</div>{}</section>",
        charts.concat(),
        side_by_side("Totals per round", "", &rows, &o.rounds)
    )
}

/// One bar per round: its name and value, the value as the JSON writes it.
fn bars(o: &Overview, of: fn(&Round) -> Option<f64>) -> Vec<svg::Bar<'_>> {
    o.rounds.iter().map(|r| svg::Bar { name: &r.name, value: of(r), label: maybe(of(r)) }).collect()
}

/// Rows keyed by `rule` or directory: every key any round has, sorted; a
/// round without it has a dash, as the JSON has no entry.
fn keyed(o: &Overview, of: fn(&Round) -> &std::collections::BTreeMap<String, usize>) -> Vec<(String, Vec<String>)> {
    let keys: std::collections::BTreeSet<&String> = o.rounds.iter().flat_map(|r| of(r).keys()).collect();
    keys.into_iter()
        .map(|k| {
            let cells = o.rounds.iter().map(|r| of(r).get(k).map_or("–".to_owned(), usize::to_string)).collect();
            (format!("<code>{}</code>", esc(k)), cells)
        })
        .collect()
}

fn findings(o: &Overview) -> String {
    format!(
        "<section><h2>Findings</h2><p>Every finding of each round's run, waived ones aside; a dash is none.</p>\
         <div class=\"pair\">{}{}</div></section>",
        side_by_side("By rule", "Rule", &keyed(o, |r| &r.findings.by_rule), &o.rounds),
        side_by_side("By top-level directory", "Directory", &keyed(o, |r| &r.findings.by_directory), &o.rounds),
    )
}

fn band_section(title: &str, o: &Overview, of: fn(&Round) -> &[Band]) -> String {
    let labels: Vec<String> = o.rounds.first().map(|r| of(r).iter().map(band_label).collect()).unwrap_or_default();
    let rows: Vec<(String, Vec<String>)> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let cells = o.rounds.iter().map(|r| of(r).get(i).map_or("–".to_owned(), |b| b.functions.to_string()));
            (l.clone(), cells.collect())
        })
        .collect();
    let stacks: Vec<svg::Stack> = o.rounds.iter().map(|r| svg::Stack { name: &r.name, bands: of(r) }).collect();
    format!(
        "<div class=\"band\"><h3>{title}</h3>{}{}{}</div>",
        svg::legend(&labels),
        svg::stacked(&stacks),
        side_by_side(&format!("Functions by {}", title.to_lowercase()), "Band", &rows, &o.rounds)
    )
}

fn bands(o: &Overview) -> String {
    format!(
        "<section><h2>Functions by band</h2><p>Fixed bands, so rounds compare.</p><div class=\"pair\">{}{}</div>\
         </section>",
        band_section("Complexity", o, |r| &r.complexity),
        band_section("Parameters", o, |r| &r.parameters)
    )
}

fn function_rows(caption: &str, rows: &[FunctionRow]) -> String {
    if rows.is_empty() {
        return format!("<p class=\"none\">{caption}: none.</p>");
    }
    let body: String = rows
        .iter()
        .map(|f| {
            format!(
                "<tr><td><code>{}</code></td><td><code>{}</code></td><td>{}</td><td class=\"n\">{}</td>\
                 <td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                esc(&f.key),
                esc(f.owner.as_deref().unwrap_or("")),
                esc(&f.file),
                f.line,
                f.complexity,
                f.params,
                f.lines,
                num(f.score)
            )
        })
        .collect();
    format!(
        "<table><caption>{caption}</caption><thead><tr><th>Function</th><th>Owner</th><th>File</th>\
         <th class=\"n\">Line</th><th class=\"n\">Complexity</th><th class=\"n\">Params</th>\
         <th class=\"n\">Lines</th><th class=\"n\">Score</th></tr></thead><tbody>{body}</tbody></table>"
    )
}

fn class_rows(rows: &[ClassRow]) -> String {
    if rows.is_empty() {
        return "<p class=\"none\">Largest classes: none.</p>".to_owned();
    }
    let body: String = rows
        .iter()
        .map(|c| {
            format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td>\
                 <td class=\"n\">{}</td></tr>",
                esc(&c.name),
                esc(&c.kind),
                esc(&c.file),
                c.line,
                c.methods,
                c.code_lines
            )
        })
        .collect();
    format!(
        "<table><caption>Largest classes</caption><thead><tr><th>Class</th><th>Kind</th><th>File</th>\
         <th class=\"n\">Line</th><th class=\"n\">Methods</th><th class=\"n\">Code lines</th></tr></thead>\
         <tbody>{body}</tbody></table>"
    )
}

/// Each round's ranked lists, folded; the last round open.
fn ranked(o: &Overview) -> String {
    let last = o.rounds.len().saturating_sub(1);
    let rounds: String = o
        .rounds
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!(
                "<details{}><summary>{}</summary>{}{}{}</details>",
                if i == last { " open" } else { "" },
                esc(&r.name),
                function_rows("Most complex functions", &r.most_complex),
                function_rows("Widest functions", &r.widest),
                class_rows(&r.largest_classes)
            )
        })
        .collect();
    format!("<section><h2>Ranked</h2><p>At most {} rows each.</p>{rounds}</section>", o.top)
}

fn state(s: Option<&FileState>, of: fn(&FileState) -> String) -> String {
    s.map_or_else(|| "<span class=\"absent\">absent</span>".to_owned(), of)
}

/// The files that moved most, with a bar for each move.
fn moved(caption: &str, rows: &[FileMove], health: bool) -> String {
    if rows.is_empty() {
        return format!("<p class=\"none\">{caption}: none moved.</p>");
    }
    let of: fn(&FileMove) -> Option<f64> = if health { |m| m.health } else { |m| Some(m.code_lines as f64) };
    let reach = rows.iter().filter_map(of).fold(0.0_f64, |a, v| a.max(v.abs()));
    let body: String = rows
        .iter()
        .map(|m| {
            let (before, after, change) = if health {
                (
                    state(m.before.as_ref(), |s| maybe(s.health)),
                    state(m.after.as_ref(), |s| maybe(s.health)),
                    maybe(m.health),
                )
            } else {
                let lines = |s: &FileState| s.code_lines.to_string();
                (state(m.before.as_ref(), lines), state(m.after.as_ref(), lines), m.code_lines.to_string())
            };
            format!(
                "<tr><td>{}</td><td class=\"n\">{before}</td><td class=\"n\">{after}</td><td class=\"n\">{change}</td>\
                 <td>{}</td></tr>",
                esc(&m.path),
                svg::diverging(of(m).unwrap_or(0.0), reach, health)
            )
        })
        .collect();
    format!(
        "<table><caption>{caption}</caption><thead><tr><th>File</th><th class=\"n\">Before</th>\
         <th class=\"n\">After</th><th class=\"n\">Change</th><th></th></tr></thead><tbody>{body}</tbody></table>"
    )
}

fn files(o: &Overview) -> String {
    format!(
        "<section><h2>Files that moved most, {} → {}</h2>{}{}</section>",
        esc(&o.files.from),
        esc(&o.files.to),
        moved("Code lines", &o.files.lines, false),
        moved("Mean health", &o.files.health, true)
    )
}

/// The page: one string, the same bytes for the same overview.
pub fn overview_html(o: &Overview) -> String {
    let span = match (o.rounds.first(), o.rounds.last()) {
        (Some(a), Some(b)) => format!(": {} → {}", esc(&a.name), esc(&b.name)),
        _ => String::new(),
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>Tidemark overview{span}</title>\n<style>{}</style>\n</head>\n<body>\n<main>\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n\
         <footer>Drawn from <code>{}</code>, written by Tidemark {}: every number here is one \
         <code>--format json</code> gives (docs/overview.md).</footer>\n</main>\n</body>\n</html>\n",
        style::CSS,
        header(o),
        totals(o),
        gate::section(o),
        findings(o),
        bands(o),
        ranked(o),
        files(o),
        esc(o.format),
        esc(&o.tidemark)
    )
}
