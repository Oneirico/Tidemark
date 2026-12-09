//! `tidemark mutate`'s text: the plan, and the run.
use super::{Report, is_new};
use crate::mutate::{Plan, name};
use crate::report::plural;

pub(super) fn plan_text(plan: &Plan) -> String {
    let mut out = String::new();
    for m in &plan.mutants {
        out.push_str(&format!("  {:<10} {}:{}  ← {}\n      {}\n", m.op, m.target, m.line, m.test, m.text.trim()));
    }
    out.push_str(&format!("{} of {} mutants\n", plan.mutants.len(), plan.planned));
    out
}

pub(super) fn text(report: &Report) -> String {
    let mut lines = Vec::new();
    for d in report.mutants {
        let m = &d.mutant;
        let tag = if is_new(d) { "  [new]" } else { "" };
        lines.push(format!("  {:<8} {:<10} {}:{}  ← {}{tag}", name(d.result), m.op, m.target, m.line, m.test));
    }
    for s in report.skipped {
        lines.push(format!("  skipped  {}: {}", s.test, s.reason));
    }
    let s = &report.summary;
    let invalid = if s.invalid > 0 { format!(", invalid {}", s.invalid) } else { String::new() };
    let percent = (s.survival_rate * 100.0).round();
    lines.push(format!(
        "\ntidemark mutate: {} of {} planned mutants run; killed {}, survived {}{invalid}; survival {percent} %; {} new survivor{}",
        report.mutants.len(),
        report.planned,
        s.killed,
        s.survived,
        report.fresh,
        plural(report.fresh)
    ));
    lines.push(
        "  (biased sample: mutants sit under tests that read source text — the rate describes those tests, not the suite)"
            .to_owned(),
    );
    if report.fresh > 0 {
        lines.push(
            "  FAIL: fix the test (call the code), or record the survivor with `tidemark mutate --record --accept-new` in a reviewed diff."
                .to_owned(),
        );
    }
    lines.join("\n") + "\n"
}
