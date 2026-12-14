//! `checks.<id>.mode` and `until` (#91): any check can be put in report-only
//! mode while an adopter looks at what it finds. Its findings are shown and
//! carry `advisory`, so they never fail `check`; after `until` the check
//! enforces again, as a waiver's expiry does (#34). The mode only ever makes a
//! finding advisory: a check that reports only by design stays so, and its
//! `ceiling` still decides when it gates.
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::checks::finding::Finding;
use crate::engine::waivers::day_of;

pub const MODE: &str = "mode";
pub const UNTIL: &str = "until";
pub const REPORT_ONLY: &str = "report-only";

const DAY: i64 = 86_400;

/// A check the config puts in report-only mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportOnly {
    /// The last day it reports only, in days since 1970-01-01, and as written.
    pub until: Option<(i64, String)>,
}

impl ReportOnly {
    /// Days left at `now` (seconds since the epoch): 0 on the last day,
    /// negative once it enforces. `None` without an end date or a `now`.
    pub fn days_left(&self, now: Option<i64>) -> Option<i64> {
        let (day, _) = self.until.as_ref()?;
        now.map(|now| day - now.div_euclid(DAY))
    }

    /// Still report-only at `now`. Without a `now` (no commit to date the run
    /// by) it is: nothing can say the end date passed.
    pub fn active(&self, now: Option<i64>) -> bool {
        self.days_left(now).is_none_or(|left| left >= 0)
    }
}

/// A check that ran in report-only mode, or would have but its end date passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportOnlyCheck {
    pub check: String,
    /// The end date as written, if there is one.
    pub until: Option<String>,
    /// Days left at the run's `now`; negative once it enforces.
    pub days_left: Option<i64>,
}

impl ReportOnlyCheck {
    pub fn enforcing(&self) -> bool {
        self.days_left.is_some_and(|left| left < 0)
    }
}

/// Mark the findings of every check still report-only at `now` advisory, and
/// say which of the checks that `ran` are, or were, report-only.
pub fn apply_report_only(
    findings: &mut [Finding],
    report_only: &BTreeMap<String, ReportOnly>,
    ran: &[String],
    now: Option<i64>,
) -> Vec<ReportOnlyCheck> {
    for f in findings.iter_mut() {
        if report_only.get(&f.check).is_some_and(|r| r.active(now)) {
            f.advisory = true;
        }
    }
    report_only
        .iter()
        .filter(|(id, _)| ran.contains(id))
        .map(|(id, r)| ReportOnlyCheck {
            check: id.clone(),
            until: r.until.as_ref().map(|(_, date)| date.clone()),
            days_left: r.days_left(now),
        })
        .collect()
}

/// Take `mode` and `until` out of a check's settings, which its own
/// `validate` then never sees. `None` when the check is not report-only.
pub(super) fn take_report_only(
    settings: &mut Map<String, Value>,
    at: &str,
    errors: &mut Vec<String>,
) -> Option<ReportOnly> {
    let mode = settings.remove(MODE);
    let until = settings.remove(UNTIL);
    match mode.as_ref().map(|m| m.as_str()) {
        None if until.is_some() => {
            errors.push(format!("{at}.{UNTIL}: needs \"{MODE}\": \"{REPORT_ONLY}\""));
            return None;
        }
        None => return None,
        Some(Some(REPORT_ONLY)) => {}
        Some(_) => {
            errors.push(format!("{at}.{MODE}: must be \"{REPORT_ONLY}\""));
            return None;
        }
    }
    let Some(until) = until else { return Some(ReportOnly { until: None }) };
    // A date that is no day of the calendar is refused, rather than leave the
    // check report-only for ever by a typo.
    match until.as_str().and_then(|date| Some((day_of(date)?, date.to_owned()))) {
        Some(day) => Some(ReportOnly { until: Some(day) }),
        None => {
            errors.push(format!("{at}.{UNTIL}: must be a date, YYYY-MM-DD"));
            None
        }
    }
}

/// The schema of `mode` and `until`, beside each check's own settings.
pub fn report_only_schema() -> Map<String, Value> {
    let mut out = Map::new();
    out.insert(
        MODE.to_owned(),
        serde_json::json!({
            "const": REPORT_ONLY,
            "description": "Show this check's findings, marked advisory, but never fail `check` on them (#91).",
        }),
    );
    out.insert(
        UNTIL.to_owned(),
        serde_json::json!({
            "type": "string",
            "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$",
            "description": "With mode report-only: the last day it reports only (YYYY-MM-DD); after it the check enforces.",
        }),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(settings: Value) -> (Option<ReportOnly>, Vec<String>, Map<String, Value>) {
        let mut errors = Vec::new();
        let mut settings = settings.as_object().cloned().unwrap_or_default();
        let got = take_report_only(&mut settings, "checks.size", &mut errors);
        (got, errors, settings)
    }

    #[test]
    fn mode_and_until_are_read_and_taken_out_of_the_settings() {
        let (got, errors, rest) = take(serde_json::json!({"mode": "report-only", "until": "2027-03-01", "max": 3}));
        assert_eq!(got, Some(ReportOnly { until: Some((day_of("2027-03-01").unwrap_or(0), "2027-03-01".to_owned())) }));
        assert!(errors.is_empty());
        assert_eq!(rest, serde_json::json!({"max": 3}).as_object().cloned().unwrap_or_default());
        assert_eq!(take(serde_json::json!({"mode": "report-only"})).0, Some(ReportOnly { until: None }));
        assert_eq!(take(serde_json::json!({"max": 3})).0, None);
    }

    #[test]
    fn a_wrong_mode_a_bad_date_or_an_until_alone_is_refused() {
        assert_eq!(take(serde_json::json!({"mode": "advisory"})).1, ["checks.size.mode: must be \"report-only\""]);
        assert_eq!(
            take(serde_json::json!({"mode": "report-only", "until": "2027-02-30"})).1,
            ["checks.size.until: must be a date, YYYY-MM-DD"]
        );
        assert_eq!(
            take(serde_json::json!({"until": "2027-03-01"})).1,
            ["checks.size.until: needs \"mode\": \"report-only\""]
        );
    }

    #[test]
    fn it_reports_only_through_its_last_day() {
        let day = day_of("2027-03-01").unwrap_or(0);
        let r = ReportOnly { until: Some((day, "2027-03-01".to_owned())) };
        assert_eq!(r.days_left(Some((day - 2) * DAY)), Some(2));
        assert!(r.active(Some(day * DAY + DAY - 1)), "all of the last day");
        assert!(!r.active(Some((day + 1) * DAY)));
        assert!(r.active(None), "no commit to date the run by");
        assert!(ReportOnly { until: None }.active(Some(i64::MAX / 2)));
    }
}
