//! How the gate was used, per round (#97), beside the health trend: the
//! waivers in force and the baseline's moves since the round before. Every
//! number is one the round's `gate` holds; a JSON null is a dash.
use super::{bars, esc, maybe, num, side_by_side, svg};
use crate::engine::overview::{Accepted, BaselineUse, Overview, Round, Since};

fn of_baseline(r: &Round, of: fn(&BaselineUse) -> usize) -> Option<f64> {
    r.gate.baseline.as_ref().map(|b| of(b) as f64)
}

fn of_since(r: &Round, of: fn(&Since) -> usize) -> Option<f64> {
    r.gate.baseline.as_ref().and_then(|b| b.since_previous.as_ref()).map(|s| of(s) as f64)
}

/// A round's cell in the table.
type Cell = fn(&Round) -> Option<f64>;

fn counts(o: &Overview) -> String {
    let cells: [(&str, Cell); 9] = [
        ("Findings waived", |r| Some(f64::from(r.gate.waived))),
        ("Baseline entries", |r| of_baseline(r, |b| b.entries)),
        ("Baseline findings", |r| r.gate.baseline.as_ref().map(|b| b.findings as f64)),
        ("Floors", |r| of_baseline(r, |b| b.floors)),
        ("Entries added", |r| of_since(r, |s| s.added)),
        ("Entries raised", |r| of_since(r, |s| s.raised)),
        ("Entries lowered", |r| of_since(r, |s| s.lowered)),
        ("Entries removed", |r| of_since(r, |s| s.removed)),
        ("Floors lowered", |r| of_since(r, |s| s.floors_lowered)),
    ];
    let rows: Vec<(String, Vec<String>)> = cells
        .iter()
        .map(|(label, cell)| ((*label).to_owned(), o.rounds.iter().map(|r| maybe(cell(r))).collect()))
        .collect();
    side_by_side("The gate per round", "", &rows, &o.rounds)
}

/// Per rule: findings waived, and the waiver rate in brackets; a dash is none.
fn rates(o: &Overview) -> String {
    let keys: std::collections::BTreeSet<&String> =
        o.rounds.iter().flat_map(|r| r.gate.waivers_by_rule.keys()).collect();
    if keys.is_empty() {
        return "<p class=\"none\">Waivers by rule: none in any round.</p>".to_owned();
    }
    let rows: Vec<(String, Vec<String>)> = keys
        .into_iter()
        .map(|k| {
            let cells = o.rounds.iter().map(|r| {
                r.gate
                    .waivers_by_rule
                    .get(k)
                    .map_or("–".to_owned(), |w| format!("{} ({})", w.waived, num(w.waiver_rate)))
            });
            (format!("<code>{}</code>", esc(k)), cells.collect())
        })
        .collect();
    side_by_side("Waivers by rule: waived (rate)", "Rule", &rows, &o.rounds)
}

fn count(c: Option<&crate::engine::overview::Count>) -> String {
    c.map_or_else(
        || "<span class=\"absent\">new</span>".to_owned(),
        |c| match (c.m, c.ms.as_slice()) {
            (None, _) => c.n.to_string(),
            (Some(m), []) => format!("{} (measure {m})", c.n),
            (Some(_), ms) => {
                let ms: Vec<String> = ms.iter().map(u64::to_string).collect();
                format!("{} (measures {})", c.n, ms.join(", "))
            }
        },
    )
}

fn accepted_rows(r: &Round, rows: &[Accepted]) -> String {
    let body: String = rows
        .iter()
        .map(|a| {
            format!(
                "<tr><td><code>{}</code></td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                esc(&a.key),
                count(a.before.as_ref()),
                count(Some(&a.after))
            )
        })
        .collect();
    format!(
        "<details><summary>{}: debt accepted</summary><table><caption>Entries added or raised</caption><thead><tr>\
         <th>Key</th><th class=\"n\">Before</th><th class=\"n\">After</th></tr></thead><tbody>{body}</tbody></table>\
         </details>",
        esc(&r.name)
    )
}

fn accepted(o: &Overview) -> String {
    o.rounds
        .iter()
        .filter_map(|r| {
            let rows = &r.gate.baseline.as_ref()?.since_previous.as_ref()?.accepted;
            (!rows.is_empty()).then(|| accepted_rows(r, rows))
        })
        .collect()
}

pub(super) fn section(o: &Overview) -> String {
    let charts = [
        svg::round_bars("Mean health", &bars(o, |r| r.totals.health), Some(10.0)),
        svg::round_bars("Findings waived", &bars(o, |r| Some(f64::from(r.gate.waived))), None),
        svg::round_bars("Entries raised", &bars(o, |r| of_since(r, |s| s.raised)), None),
    ];
    format!(
        "<section><h2>How the gate was used</h2><p>Read from each round's tree: the waivers in it and its \
         committed baseline, against the round before. Whether <code>main</code> went red needs CI history, \
         which Tidemark does not read.</p><div class=\"multiples\">{}</div><div class=\"pair\">{}{}</div>{}</section>",
        charts.concat(),
        counts(o),
        rates(o),
        accepted(o)
    )
}
