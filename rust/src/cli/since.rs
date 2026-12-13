//! `--since <window>` (#72): hotspots counted over a stretch of time rather
//! than since a commit. A window ends at HEAD's commit, as a waiver's "today"
//! does (#34): the same commit ranks the same on every machine, any day.
use crate::engine::waivers::day_of;

const DAY: i64 = 86_400;
/// A century back is all of any history; past it a count is a typo.
const MAX_DAYS: i64 = 36_525;

const ACCEPTED: &str = "a number of days or weeks back from HEAD's commit (30d, 12w) or a date (2026-01-31)";

/// Where a window starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// This many seconds before HEAD's commit.
    Back(i64),
    /// The first second of this day (UTC), in days since 1970-01-01.
    Day(i64),
}

/// A window as the person wrote it, and where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub text: String,
    pub start: Start,
}

/// `30d`, `12w` or `YYYY-MM-DD`; anything else is refused, saying what is accepted.
pub fn parse_window(v: &str) -> Result<Window, String> {
    let refused = || format!("--since takes {ACCEPTED}; \"{v}\" is none of these");
    let start = if let Some(n) = v.strip_suffix('d') {
        Start::Back(count(n).ok_or_else(refused)? * DAY)
    } else if let Some(n) = v.strip_suffix('w') {
        Start::Back(count(n).filter(|w| w * 7 <= MAX_DAYS).ok_or_else(refused)? * 7 * DAY)
    } else {
        Start::Day(date(v).ok_or_else(refused)?)
    };
    Ok(Window { text: v.to_owned(), start })
}

/// A whole number of days or weeks, 1 to `MAX_DAYS`: no sign, no zero.
fn count(n: &str) -> Option<i64> {
    if n.is_empty() || n.len() > 5 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok().filter(|n| (1..=MAX_DAYS).contains(n))
}

/// Exactly `YYYY-MM-DD`, a day of the calendar.
fn date(v: &str) -> Option<i64> {
    let shape = v.len() == 10
        && v.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    if shape { day_of(v) } else { None }
}

impl Window {
    /// The window's first second, given HEAD's commit time `now`. A date
    /// after HEAD's commit is in the run's future: refused, not an empty list.
    pub fn from(&self, now: i64) -> Result<i64, String> {
        match self.start {
            Start::Back(seconds) => Ok(now - seconds),
            Start::Day(day) if day * DAY <= now => Ok(day * DAY),
            Start::Day(_) => Err(format!(
                "--since {} is after HEAD's commit ({}): a window ends at HEAD, so give a date before it or {ACCEPTED}",
                self.text,
                date_of(now.div_euclid(DAY))
            )),
        }
    }
}

/// Days since 1970-01-01 as `YYYY-MM-DD`: civil from days (H. Hinnant), the
/// inverse of `day_of`.
pub fn date_of(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let d = day_of_year - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = year_of_era + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// An instant as `YYYY-MM-DDThh:mm:ssZ`.
pub fn instant_of(seconds: i64) -> String {
    let s = seconds.rem_euclid(DAY);
    format!("{}T{:02}:{:02}:{:02}Z", date_of(seconds.div_euclid(DAY)), s / 3600, s % 3600 / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_days_weeks_and_a_date() {
        assert_eq!(parse_window("30d").unwrap().start, Start::Back(30 * DAY));
        assert_eq!(parse_window("12w").unwrap().start, Start::Back(84 * DAY));
        assert_eq!(parse_window("1970-01-02").unwrap().start, Start::Day(1));
        assert_eq!(parse_window("2024-02-29").unwrap().text, "2024-02-29");
    }

    #[test]
    fn a_malformed_window_is_refused_saying_what_is_accepted() {
        for bad in ["30", "30x", "d", "0d", "-3d", "+3d", "3.5w", "99999d", "6000w", "2023-02-29", "2026-1-05", "30D"] {
            let e = parse_window(bad).unwrap_err();
            assert!(e.contains("30d, 12w") && e.contains(&format!("\"{bad}\"")), "{bad}: {e}");
        }
    }

    #[test]
    fn a_window_starts_back_from_head_and_a_date_after_head_is_refused() {
        let now = 20_000 * DAY + 3600;
        assert_eq!(parse_window("2d").unwrap().from(now), Ok(now - 2 * DAY));
        assert_eq!(parse_window(&date_of(20_000)).unwrap().from(now), Ok(20_000 * DAY));
        let e = parse_window(&date_of(20_001)).unwrap().from(now).unwrap_err();
        assert!(e.contains("after HEAD's commit") && e.contains(&date_of(20_000)) && e.contains("30d"), "{e}");
    }

    #[test]
    fn dates_round_trip_across_leap_years() {
        for day in [-1, 0, 59, 60, 10_957, 11_016, 19_782, 20_000, 2_932_896] {
            assert_eq!(day_of(&date_of(day)), Some(day), "{day}");
        }
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(instant_of(DAY + 3661), "1970-01-02T01:01:01Z");
    }
}
