//! The text report's lines on the checks in report-only mode (#91).
use super::plural;
use crate::engine::config::ReportOnlyCheck;

/// The checks in report-only mode and the days left on each (#91), and those
/// whose end date passed: a check that starts gating is said, not discovered.
pub(super) fn report_only_text(checks: &[ReportOnlyCheck]) -> Vec<String> {
    let (enforcing, reporting): (Vec<&ReportOnlyCheck>, Vec<&ReportOnlyCheck>) =
        checks.iter().partition(|c| c.enforcing());
    let mut lines = Vec::new();
    if !reporting.is_empty() {
        let each: Vec<String> = reporting
            .iter()
            .map(|c| match (&c.until, c.days_left) {
                (Some(until), Some(left)) => {
                    format!("{} ({left} day{} left, until {until})", c.check, if left == 1 { "" } else { "s" })
                }
                (Some(until), None) => format!("{} (until {until})", c.check),
                (None, _) => format!("{} (no end date)", c.check),
            })
            .collect();
        let n = reporting.len();
        lines.push(format!("  {n} check{} report-only, never failing: {}", plural(n), each.join(", ")));
    }
    if !enforcing.is_empty() {
        let each: Vec<String> =
            enforcing.iter().map(|c| format!("{} (until {})", c.check, c.until.as_deref().unwrap_or("?"))).collect();
        lines.push(format!("  report-only ended, enforcing: {}", each.join(", ")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(id: &str, until: Option<&str>, days_left: Option<i64>) -> ReportOnlyCheck {
        ReportOnlyCheck { check: id.to_owned(), until: until.map(str::to_owned), days_left }
    }

    #[test]
    fn counts_the_report_only_checks_with_the_days_left_and_names_those_that_ended() {
        let checks = [
            check("duplication", Some("2027-03-01"), Some(1)),
            check("literals", None, None),
            check("size", Some("2026-01-01"), Some(-3)),
            check("shapes", Some("2027-01-01"), None),
        ];
        assert_eq!(
            report_only_text(&checks),
            [
                "  3 checks report-only, never failing: duplication (1 day left, until 2027-03-01), literals (no end date), shapes (until 2027-01-01)",
                "  report-only ended, enforcing: size (until 2026-01-01)",
            ]
        );
        assert!(report_only_text(&[]).is_empty());
    }
}
