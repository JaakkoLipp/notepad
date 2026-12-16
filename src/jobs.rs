use std::str::FromStr;

use anyhow::Result;
use chrono::{NaiveDateTime, TimeZone, Utc};
use croner::Cron;

use crate::store::Job;

pub fn next_after(schedule: &str, after: NaiveDateTime) -> Result<NaiveDateTime> {
    let next = Cron::from_str(schedule)?.find_next_occurrence(&Utc.from_utc_datetime(&after), false)?;
    Ok(next.naive_utc())
}

pub fn describe(schedule: &str) -> String {
    Cron::from_str(schedule).map_or_else(|_| schedule.to_string(), |c| c.describe().trim_end_matches('.').to_string())
}

pub fn is_due(job: &Job, now: NaiveDateTime) -> bool {
    let since = job.last_run.as_deref().unwrap_or(&job.created);
    since.parse().ok().and_then(|since| next_after(&job.schedule, since).ok()).is_some_and(|next| next <= now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Job;
    use chrono::NaiveDateTime;

    fn t(s: &str) -> NaiveDateTime {
        s.parse().unwrap()
    }

    fn job(schedule: &str, last: Option<&str>) -> Job {
        Job {
            id: 1,
            name: "j".into(),
            schedule: schedule.into(),
            prompt: "p".into(),
            last_run: last.map(Into::into),
            last_status: None,
            created: "2026-12-01T00:00:00".into(),
        }
    }

    #[test]
    fn due_after_fire_time() {
        assert!(!is_due(&job("30 6 * * *", Some("2026-12-15T06:30:00")), t("2026-12-15T12:00:00")));
        assert!(is_due(&job("30 6 * * *", Some("2026-12-14T06:30:00")), t("2026-12-15T06:30:00")));
    }

    #[test]
    fn missed_runs_fire_once() {
        assert!(is_due(&job("30 6 * * *", Some("2026-12-10T06:30:00")), t("2026-12-15T08:00:00")));
        assert!(!is_due(&job("30 6 * * *", Some("2026-12-15T08:00:00")), t("2026-12-15T09:00:00")));
    }

    #[test]
    fn describes_schedules() {
        assert_eq!(describe("30 6 * * *"), "At 06:30");
        assert_eq!(describe("nonsense"), "nonsense");
    }

    #[test]
    fn invalid_schedule_errors() {
        assert!(next_after("every morning", t("2026-12-15T00:00:00")).is_err());
        assert!(!is_due(&job("every morning", None), t("2026-12-15T00:00:00")));
    }
}
