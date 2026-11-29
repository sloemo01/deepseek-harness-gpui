//! Lossless guided and Custom editor projections for typed Schedule timing,
//! ported from `editor-timing.ts`.

use jiff::tz::TimeZone;

use super::cron::Cron;
use super::model::{
    AtInput, CronInput, DailyInput, LocalAtInput, ScheduleCatalogEntry, ScheduleRecord,
    ScheduleTiming, WeeklyInput,
};
use super::rrule::RRule;
use super::task_record::{HostFrequencyKind, host_frequency_kind};
use super::text::rrule_rule_fields;

/// Periods represented by guided controls, plus a lossless advanced editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrequencyPreset {
    Once,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Advanced,
}

impl FrequencyPreset {
    /// The oracle's string discriminants.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Minutely => "minutely",
            Self::Hourly => "hourly",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Advanced => "advanced",
        }
    }
}

/// Editable values that determine one typed timing selector.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingDraft {
    pub frequency: FrequencyPreset,
    pub interval: String,
    pub start: String,
    pub time_zone: String,
    pub rrule: String,
    /// Stored typed timing, retained in Custom and used to anchor guided edits
    /// to the current period.
    pub retained_timing: Option<ScheduleTiming>,
    pub weekdays: Vec<u32>,
    /// Day of the month; a month without that day runs on its last day.
    pub month_day: u32,
    /// Daily `HH:MM` clock time.
    pub daily_time: String,
}

const WEEKDAY: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// Render an instant as the selected zone's local date and clock time.
///
/// The projection is total: an instant outside jiff's representable range —
/// including the lenient-parse sentinel for a malformed stored `scheduledAt` —
/// renders the Unix epoch rather than an empty string, so every positional
/// consumer mirrors the oracle's `slice` semantics without panicking.
pub fn start_in_zone(time_zone: &str, at: i64) -> String {
    let zone = TimeZone::get(time_zone).unwrap_or(TimeZone::UTC);
    let ts = jiff::Timestamp::from_millisecond(at).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    let dt = ts.to_zoned_datetime(zone).datetime();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        dt.year(),
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    )
}

/// Device-local zone name; the integration layer binds the platform default.
pub fn system_time_zone() -> String {
    TimeZone::system().iana_name().unwrap_or("UTC").to_owned()
}

/// ISO weekday (Monday 1 .. Sunday 7) of one `YYYY-MM-DD` date.
fn iso_weekday_of(date: &str) -> u32 {
    let Ok(parsed) = date.parse::<jiff::civil::Date>() else {
        return 1;
    };
    u32::try_from(parsed.weekday().to_monday_zero_offset()).unwrap_or(0) + 1
}

/// Initial form values for a new schedule: guided timing with a one-hour-ahead
/// one-shot default.
pub fn default_timing() -> TimingDraft {
    default_timing_at(now_ms(), &system_time_zone())
}

/// `defaultTiming` at an explicit instant and zone, for deterministic tests.
pub fn default_timing_at(now: i64, system_zone: &str) -> TimingDraft {
    // Local wall clock one hour ahead, in the device zone (the oracle uses the
    // browser zone, which the integration layer passes as `system_zone`).
    let start = start_in_zone(system_zone, now.saturating_add(60 * 60_000));
    let start = format!("{}:00", js_slice(&start, 0, 16));
    let day: u32 = js_slice(&start, 8, 10).parse().unwrap_or(1);
    let weekday = iso_weekday_of(js_slice(&start, 0, 10));
    TimingDraft {
        frequency: FrequencyPreset::Once,
        interval: "1".to_owned(),
        start: start.clone(),
        time_zone: system_zone.to_owned(),
        rrule: String::new(),
        retained_timing: None,
        weekdays: vec![weekday],
        month_day: day,
        daily_time: js_slice(&start, 11, 16).to_owned(),
    }
}

/// JavaScript `slice(start, end)` for the projection's positional reads:
/// out-of-range or unaligned bounds yield an empty slice, never a panic.
/// The strings read this way are generated ASCII clock or digit text, so byte
/// positions and UTF-16 positions coincide for every well-formed input.
fn js_slice(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or("")
}

fn strip_separators(text: &str) -> String {
    text.chars().filter(|c| *c != '-' && *c != ':').collect()
}

/// Format guided timing as DTSTART and RRULE content lines; return advanced
/// text verbatim. Draft fields and future occurrences require separate validation.
pub fn rrule_from_draft(draft: &TimingDraft, interval_from_now: bool) -> String {
    if draft.frequency == FrequencyPreset::Advanced {
        return draft.rrule.clone();
    }
    let now = now_ms();
    let anchor = if interval_from_now
        && matches!(
            draft.frequency,
            FrequencyPreset::Minutely | FrequencyPreset::Hourly
        ) {
        start_in_zone(&draft.time_zone, now / 60_000 * 60_000)
    } else {
        draft.start.clone()
    };
    let time = if draft.frequency == FrequencyPreset::Daily {
        format!("{}:00", draft.daily_time)
    } else {
        anchor.get(11..).unwrap_or("00:00:00").to_owned()
    };
    let date = anchor.get(..10).unwrap_or("0000-01-01");
    let mut start = strip_separators(&format!("{date}T{time}"));
    let freq_text = match draft.frequency {
        FrequencyPreset::Minutely => "MINUTELY",
        FrequencyPreset::Hourly => "HOURLY",
        FrequencyPreset::Daily => "DAILY",
        FrequencyPreset::Weekly => "WEEKLY",
        FrequencyPreset::Monthly => "MONTHLY",
        _ => "DAILY",
    };
    let rule = match draft.frequency {
        FrequencyPreset::Once => "FREQ=DAILY;COUNT=1".to_owned(),
        FrequencyPreset::Minutely | FrequencyPreset::Hourly => {
            format!("FREQ={freq_text};INTERVAL={}", draft.interval)
        }
        FrequencyPreset::Daily => {
            let mut parts = draft.daily_time.split(':');
            let hour: u32 = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
            let minute: u32 = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
            format!(
                "FREQ=DAILY;INTERVAL={};BYHOUR={hour};BYMINUTE={minute}",
                draft.interval
            )
        }
        FrequencyPreset::Weekly => {
            let days = draft
                .weekdays
                .iter()
                .map(|day| WEEKDAY[((*day).clamp(1, 7) - 1) as usize])
                .collect::<Vec<_>>()
                .join(",");
            format!("FREQ=WEEKLY;INTERVAL={};BYDAY={days}", draft.interval)
        }
        FrequencyPreset::Monthly => {
            format!(
                "FREQ=MONTHLY;INTERVAL={};BYMONTHDAY={},-1;BYSETPOS=1",
                draft.interval, draft.month_day
            )
        }
        FrequencyPreset::Advanced => unreachable!("advanced returned above"),
    };
    if interval_from_now
        && draft.retained_timing.is_some()
        && !matches!(
            draft.frequency,
            FrequencyPreset::Once | FrequencyPreset::Minutely | FrequencyPreset::Hourly
        )
    {
        let clock = if draft.frequency == FrequencyPreset::Daily {
            String::new()
        } else {
            let mut parts = time.split(':');
            let hour: u32 = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
            let minute: u32 = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
            format!(";BYHOUR={hour};BYMINUTE={minute}")
        };
        // Anchor the interval grid to this period so an earlier edited clock
        // can still occur within it.
        let second: u32 = time
            .split(':')
            .nth(2)
            .and_then(|part| part.parse().ok())
            .unwrap_or(0);
        let probe = format!(
            "DTSTART;TZID={}:{}\nRRULE:{rule}{clock};BYSECOND={second}",
            draft.time_zone,
            strip_separators(&start_in_zone(&draft.time_zone, now))
        );
        let next = RRule::parse(&probe).ok().and_then(|rule| rule.next_ms(now));
        // Callers reject invalid drafts; the Host rejects exhaustion. BYSECOND
        // would make this probe Custom.
        let Some(next) = next else { return probe };
        start = strip_separators(&start_in_zone(&draft.time_zone, next));
    }
    format!("DTSTART;TZID={}:{start}\nRRULE:{rule}", draft.time_zone)
}

/// Recover only supported form rules; unknown rules remain verbatim in Advanced mode.
pub fn timing_from_record(record: &ScheduleCatalogEntry) -> TimingDraft {
    timing_from_record_at(record, now_ms(), &system_time_zone())
}

/// `timingFromRecord` at an explicit instant and device zone, for deterministic tests.
pub fn timing_from_record_at(
    entry: &ScheduleCatalogEntry,
    now: i64,
    system_zone: &str,
) -> TimingDraft {
    let initial = default_timing_at(now, system_zone);
    let record = &entry.record;
    if let ScheduleRecord::Cron(cron) = record {
        return TimingDraft {
            frequency: FrequencyPreset::Advanced,
            rrule: cron.expression.clone(),
            time_zone: cron.time_zone.clone(),
            ..initial
        };
    }
    if !matches!(record, ScheduleRecord::RRule(_)) {
        let scheduled_at_ms = super::cron::parse_instant_ms_lenient(record.scheduled_at());
        let (retained_timing, stored_zone): (ScheduleTiming, Option<String>) = match record {
            ScheduleRecord::After(_) | ScheduleRecord::At(_) => (
                ScheduleTiming::At {
                    at: AtInput::Instant(record.scheduled_at().to_owned()),
                },
                None,
            ),
            ScheduleRecord::Every(every) => (
                ScheduleTiming::Every {
                    every_seconds: every.every_seconds,
                },
                Some("UTC".to_owned()),
            ),
            ScheduleRecord::Daily(daily) => (
                ScheduleTiming::Daily {
                    daily: DailyInput {
                        time: daily.time.clone(),
                        time_zone: daily.time_zone.clone(),
                    },
                },
                Some(daily.time_zone.clone()),
            ),
            ScheduleRecord::Weekly(weekly) => (
                ScheduleTiming::Weekly {
                    weekly: WeeklyInput {
                        time: weekly.time.clone(),
                        time_zone: weekly.time_zone.clone(),
                        weekdays: weekly.weekdays.clone(),
                    },
                },
                Some(weekly.time_zone.clone()),
            ),
            ScheduleRecord::Cron(_) | ScheduleRecord::RRule(_) => unreachable!(),
        };
        let mut time_zone = stored_zone.unwrap_or_else(|| initial.time_zone.clone());
        let mut start = start_in_zone(&time_zone, scheduled_at_ms);
        if matches!(record, ScheduleRecord::After(_) | ScheduleRecord::At(_)) {
            // A local time that cannot round-trip to the stored instant needs
            // an unambiguous UTC display.
            let round_trip = {
                let zone = TimeZone::get(&time_zone).unwrap_or(TimeZone::UTC);
                parse_local_instant(&start, &zone) == Some(scheduled_at_ms / 1_000 * 1_000)
            };
            if !round_trip {
                time_zone = "UTC".to_owned();
                start = start_in_zone(&time_zone, scheduled_at_ms);
            }
        }
        let guided = TimingDraft {
            start: start.clone(),
            time_zone: time_zone.clone(),
            retained_timing: Some(retained_timing),
            daily_time: js_slice(&start, 11, 16).to_owned(),
            month_day: js_slice(&start, 8, 10).parse().unwrap_or(1),
            weekdays: vec![iso_weekday_of(js_slice(&start, 0, 10))],
            ..default_timing_at(now, system_zone)
        };
        match record {
            ScheduleRecord::After(_) | ScheduleRecord::At(_) => {
                return TimingDraft {
                    frequency: FrequencyPreset::Once,
                    ..guided
                };
            }
            ScheduleRecord::Every(every) => {
                if every.every_seconds % 60 == 0 {
                    let hourly = every.every_seconds % 3_600 == 0;
                    return TimingDraft {
                        frequency: if hourly {
                            FrequencyPreset::Hourly
                        } else {
                            FrequencyPreset::Minutely
                        },
                        interval: (every.every_seconds / if hourly { 3_600 } else { 60 })
                            .to_string(),
                        ..guided
                    };
                }
            }
            ScheduleRecord::Daily(daily) => {
                if is_integral_clock(&daily.time) {
                    return TimingDraft {
                        frequency: FrequencyPreset::Daily,
                        daily_time: daily.time.get(..5).unwrap_or(&daily.time).to_owned(),
                        ..guided
                    };
                }
            }
            ScheduleRecord::Weekly(weekly) => {
                if is_clock_with_seconds(&weekly.time) {
                    return TimingDraft {
                        frequency: FrequencyPreset::Weekly,
                        start: format!(
                            "{}T{}",
                            start.get(..10).unwrap_or(&start),
                            weekly.time.get(..8).unwrap_or(&weekly.time)
                        ),
                        weekdays: weekly.weekdays.clone(),
                        ..guided
                    };
                }
            }
            ScheduleRecord::Cron(_) | ScheduleRecord::RRule(_) => unreachable!(),
        }
        return TimingDraft {
            frequency: FrequencyPreset::Advanced,
            rrule: String::new(),
            ..guided
        };
    }
    let ScheduleRecord::RRule(rrule_record) = record else {
        unreachable!()
    };
    let kind = host_frequency_kind(&rrule_record.rrule);
    let fields = rrule_rule_fields(&rrule_record.rrule);
    let start_match = parse_dtstart(&rrule_record.rrule);
    let start = match &start_match {
        None => initial.start.clone(),
        Some((_, digits)) => format!(
            "{}-{}-{}T{}:{}:{}",
            &digits[0..4],
            &digits[4..6],
            &digits[6..8],
            &digits[9..11],
            &digits[11..13],
            &digits[13..15]
        ),
    };
    let by_day: Vec<u32> = fields
        .get("BYDAY")
        .map(|value| {
            value
                .split(',')
                .filter_map(|day| WEEKDAY.iter().position(|d| *d == day).map(|i| i as u32 + 1))
                .collect()
        })
        .unwrap_or_default();
    // A guided daily rule names one hour and one minute, or neither and keeps
    // the DTSTART clock.
    let hour = fields
        .get("BYHOUR")
        .cloned()
        .unwrap_or_else(|| js_slice(&start, 11, 13).to_owned());
    let minute = fields
        .get("BYMINUTE")
        .cloned()
        .unwrap_or_else(|| js_slice(&start, 14, 16).to_owned());
    let month_day = if kind == HostFrequencyKind::Monthly {
        fields
            .get("BYMONTHDAY")
            .and_then(|v| v.split(',').next().and_then(|d| d.parse().ok()))
    } else {
        None
    };
    let start_weekday = iso_weekday_of(js_slice(&start, 0, 10));
    TimingDraft {
        frequency: if kind == HostFrequencyKind::Custom {
            FrequencyPreset::Advanced
        } else {
            match kind {
                HostFrequencyKind::Once => FrequencyPreset::Once,
                HostFrequencyKind::Minutely => FrequencyPreset::Minutely,
                HostFrequencyKind::Hourly => FrequencyPreset::Hourly,
                HostFrequencyKind::Daily => FrequencyPreset::Daily,
                HostFrequencyKind::Weekly => FrequencyPreset::Weekly,
                HostFrequencyKind::Monthly => FrequencyPreset::Monthly,
                HostFrequencyKind::Custom => unreachable!(),
            }
        },
        interval: fields
            .get("INTERVAL")
            .cloned()
            .unwrap_or_else(|| "1".to_owned()),
        start: start.clone(),
        time_zone: start_match
            .and_then(|(zone, _)| zone)
            .unwrap_or_else(|| "UTC".to_owned()),
        rrule: rrule_record.rrule.clone(),
        retained_timing: None,
        weekdays: if by_day.is_empty() {
            vec![start_weekday]
        } else {
            by_day
        },
        month_day: month_day.unwrap_or_else(|| js_slice(&start, 8, 10).parse().unwrap_or(1)),
        daily_time: if kind == HostFrequencyKind::Daily {
            let hour_num: u32 = hour.parse().unwrap_or(0);
            let minute_num: u32 = minute.parse().unwrap_or(0);
            format!("{hour_num:02}:{minute_num:02}")
        } else {
            js_slice(&start, 11, 16).to_owned()
        },
    }
}

/// `(zone, digits)` of a DTSTART line, where digits is the full `YYYYMMDDTHHMMSS`.
fn parse_dtstart(rrule_text: &str) -> Option<(Option<String>, String)> {
    for line in rrule_text.lines() {
        if let Some(rest) = line.strip_prefix("DTSTART") {
            let (zone, value) = if let Some(v) = rest.strip_prefix(':') {
                (None, v.trim_end_matches('Z'))
            } else if let Some(zoned) = rest.strip_prefix(";TZID=") {
                let (z, v) = zoned.split_once(':')?;
                (Some(z.to_owned()), v)
            } else {
                continue;
            };
            let bytes = value.as_bytes();
            if bytes.len() == 15
                && bytes[..8].iter().all(|b| b.is_ascii_digit())
                && bytes[8] == b'T'
                && bytes[9..].iter().all(|b| b.is_ascii_digit())
            {
                return Some((zone, value.to_owned()));
            }
        }
    }
    None
}

fn clock_parts(time: &str) -> Option<(&str, &str, &str, Option<&str>)> {
    let (hour, rest) = time.split_once(':')?;
    let (minute, rest) = rest.split_once(':')?;
    let (second, fraction) = rest
        .split_once('.')
        .map_or((rest, None), |(second, fraction)| (second, Some(fraction)));
    (hour.len() == 2
        && minute.len() == 2
        && second.len() == 2
        && hour.bytes().all(|byte| byte.is_ascii_digit())
        && minute.bytes().all(|byte| byte.is_ascii_digit())
        && second.bytes().all(|byte| byte.is_ascii_digit()))
    .then_some((hour, minute, second, fraction))
}

fn zero_fraction(fraction: Option<&str>) -> bool {
    fraction
        .is_none_or(|fraction| !fraction.is_empty() && fraction.bytes().all(|byte| byte == b'0'))
}

/// `HH:MM:00` or with a zero fraction.
fn is_integral_clock(time: &str) -> bool {
    // /^\d{2}:\d{2}:00(?:\.0+)?$/
    let Some((_, _, second, fraction)) = clock_parts(time) else {
        return false;
    };
    second == "00" && zero_fraction(fraction)
}

/// `HH:MM:SS` with optional zero fraction.
fn is_clock_with_seconds(time: &str) -> bool {
    // /^\d{2}:\d{2}:\d{2}(?:\.0+)?$/
    clock_parts(time).is_some_and(|(_, _, _, fraction)| zero_fraction(fraction))
}

/// Resolve `YYYY-MM-DDTHH:MM:SS` in one zone to epoch milliseconds.
fn parse_local_instant(local: &str, zone: &TimeZone) -> Option<i64> {
    let dt: jiff::civil::DateTime = local.parse().ok()?;
    super::cron::resolve_local_instant(dt, zone)
}

/// Resolve Custom Cron or RRULE text into its distinct management type.
pub fn timing_from_draft(draft: &TimingDraft, interval_from_now: bool) -> ScheduleTiming {
    if draft.frequency == FrequencyPreset::Advanced {
        if draft.rrule.trim().is_empty() {
            if let Some(retained) = &draft.retained_timing {
                return retained.clone();
            }
        }
        if !draft.rrule.trim_start().starts_with("DTSTART") {
            let expression = draft.rrule.trim();
            let canonical = Cron::parse(expression, &draft.time_zone)
                .map(|cron| cron.expression().to_owned())
                .unwrap_or_else(|_| expression.to_owned());
            return ScheduleTiming::Cron {
                cron: CronInput {
                    expression: canonical,
                    time_zone: draft.time_zone.clone(),
                },
            };
        }
    }
    let rrule = rrule_from_draft(draft, interval_from_now);
    let canonical = if draft.frequency == FrequencyPreset::Advanced {
        RRule::parse(&rrule)
            .ok()
            .map(|rule| rule.expression().to_owned())
    } else {
        None
    };
    ScheduleTiming::RRule {
        rrule: canonical.unwrap_or(rrule),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_rule_from_default_draft() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let draft = default_timing_at(now, "UTC");
        assert_eq!(draft.frequency, FrequencyPreset::Once);
        let text = rrule_from_draft(&draft, false);
        assert!(text.starts_with("DTSTART;TZID=UTC:"), "{text}");
        assert!(text.ends_with("RRULE:FREQ=DAILY;COUNT=1"), "{text}");
    }

    #[test]
    fn weekly_rule_names_weekdays() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let mut draft = default_timing_at(now, "UTC");
        draft.frequency = FrequencyPreset::Weekly;
        draft.weekdays = vec![1, 5];
        let text = rrule_from_draft(&draft, false);
        assert!(text.contains("BYDAY=MO,FR"), "{text}");
    }

    #[test]
    fn monthly_rule_carries_fallback_day() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let mut draft = default_timing_at(now, "UTC");
        draft.frequency = FrequencyPreset::Monthly;
        draft.month_day = 31;
        let text = rrule_from_draft(&draft, false);
        assert!(text.contains("BYMONTHDAY=31,-1;BYSETPOS=1"), "{text}");
    }

    #[test]
    fn advanced_cron_resolves_to_cron_timing() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let mut draft = default_timing_at(now, "UTC");
        draft.frequency = FrequencyPreset::Advanced;
        draft.rrule = "0 9 * * 1-5".to_owned();
        draft.time_zone = "Europe/Berlin".to_owned();
        let timing = timing_from_draft(&draft, false);
        assert_eq!(
            timing,
            ScheduleTiming::Cron {
                cron: CronInput {
                    expression: "0 9 * * 1-5".to_owned(),
                    time_zone: "Europe/Berlin".to_owned()
                }
            }
        );
    }

    #[test]
    fn malformed_guided_clock_text_never_panics() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let mut draft = default_timing_at(now, "UTC");
        draft.frequency = FrequencyPreset::Daily;
        draft.daily_time = "é".to_owned();
        let text = rrule_from_draft(&draft, false);
        assert!(text.contains("BYHOUR=0;BYMINUTE=0"), "{text}");

        let mut weekly = default_timing_at(now, "UTC");
        weekly.frequency = FrequencyPreset::Weekly;
        weekly.start = "é".to_owned();
        let text = rrule_from_draft(&weekly, false);
        assert!(text.starts_with("DTSTART;TZID=UTC:"), "{text}");
    }

    #[test]
    fn stored_clock_validation_matches_oracle_shapes() {
        assert!(is_integral_clock("09:30:00"));
        assert!(is_integral_clock("09:30:00.000"));
        assert!(!is_integral_clock("09:30:01"));
        assert!(!is_integral_clock("é9:30:00"));
        assert!(is_clock_with_seconds("09:30:15"));
        assert!(is_clock_with_seconds("09:30:15.000"));
        assert!(!is_clock_with_seconds("09:30:15."));
        assert!(!is_clock_with_seconds("09:30:15.010"));
    }

    #[test]
    fn guided_monthly_round_trips() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let text = {
            let mut draft = default_timing_at(now, "UTC");
            draft.frequency = FrequencyPreset::Monthly;
            draft.month_day = 15;
            rrule_from_draft(&draft, false)
        };
        let entry = ScheduleCatalogEntry {
            record: ScheduleRecord::RRule(super::super::model::RRuleScheduleRecord {
                id: "t".into(),
                title: "t".into(),
                prompt: "p".into(),
                rrule: text.clone(),
                scheduled_at: "2026-07-15T09:00:00.000Z".into(),
            }),
            target: super::super::model::ScheduleTarget::Session {
                session_id: "s".into(),
            },
            involved_session_ids: vec![],
            status: super::super::model::CatalogStatus::Active,
            created_at: None,
            updated_at: None,
            execution_active: None,
            delivery_floor_ends_at: None,
            last_delivery: None,
            ended_reason: None,
        };
        let recovered = timing_from_record_at(&entry, now, "UTC");
        assert_eq!(recovered.frequency, FrequencyPreset::Monthly);
        assert_eq!(recovered.month_day, 15);
    }

    fn daily_entry(scheduled_at: &str, time: &str) -> ScheduleCatalogEntry {
        ScheduleCatalogEntry {
            record: ScheduleRecord::Daily(super::super::model::DailyScheduleRecord {
                id: "t".into(),
                title: "t".into(),
                prompt: "p".into(),
                time: time.into(),
                time_zone: "UTC".into(),
                scheduled_at: scheduled_at.into(),
            }),
            target: super::super::model::ScheduleTarget::Session {
                session_id: "s".into(),
            },
            involved_session_ids: vec![],
            status: super::super::model::CatalogStatus::Active,
            created_at: None,
            updated_at: None,
            execution_active: None,
            delivery_floor_ends_at: None,
            last_delivery: None,
            ended_reason: None,
        }
    }

    fn weekly_entry(scheduled_at: &str, time: &str) -> ScheduleCatalogEntry {
        ScheduleCatalogEntry {
            record: ScheduleRecord::Weekly(super::super::model::WeeklyScheduleRecord {
                id: "t".into(),
                title: "t".into(),
                prompt: "p".into(),
                time: time.into(),
                time_zone: "UTC".into(),
                weekdays: vec![1, 5],
                scheduled_at: scheduled_at.into(),
            }),
            target: super::super::model::ScheduleTarget::Session {
                session_id: "s".into(),
            },
            involved_session_ids: vec![],
            status: super::super::model::CatalogStatus::Active,
            created_at: None,
            updated_at: None,
            execution_active: None,
            delivery_floor_ends_at: None,
            last_delivery: None,
            ended_reason: None,
        }
    }

    #[test]
    fn valid_daily_and_weekly_records_project_guided_timing() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let daily = timing_from_record_at(
            &daily_entry("2026-07-01T09:30:00.000Z", "09:30:00.000"),
            now,
            "UTC",
        );
        assert_eq!(daily.frequency, FrequencyPreset::Daily);
        assert_eq!(daily.daily_time, "09:30");
        let weekly = timing_from_record_at(
            &weekly_entry("2026-07-01T09:30:00.000Z", "09:30:15.000"),
            now,
            "UTC",
        );
        assert_eq!(weekly.frequency, FrequencyPreset::Weekly);
        assert_eq!(weekly.weekdays, vec![1, 5]);
    }

    #[test]
    fn malformed_scheduled_at_never_panics_for_any_record_kind() {
        // Regression: a lenient-parse failure yields the i64::MIN sentinel,
        // which used to render an empty local start that panicked the guided
        // projection's positional slices for daily and weekly records (and
        // every other typed kind sharing the guided construction).
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        for scheduled_at in [
            "not-an-instant",
            "",
            "2026-07-01",
            "99999-01-01T00:00:00.000Z",
            "é",
        ] {
            let daily =
                timing_from_record_at(&daily_entry(scheduled_at, "09:30:00.000"), now, "UTC");
            assert_eq!(daily.frequency, FrequencyPreset::Daily, "{scheduled_at}");
            let weekly =
                timing_from_record_at(&weekly_entry(scheduled_at, "09:30:15.000"), now, "UTC");
            assert_eq!(weekly.frequency, FrequencyPreset::Weekly, "{scheduled_at}");
            // The projection stays well formed even for corrupt input.
            assert_eq!(daily.start.len(), 19, "{scheduled_at}");
            assert!(weekly.start.len() >= 19, "{scheduled_at}");
        }
    }

    #[test]
    fn extreme_instants_never_panic_the_default_projection() {
        for now in [i64::MAX, i64::MIN, 0, -1] {
            let draft = default_timing_at(now, "UTC");
            let text = rrule_from_draft(&draft, false);
            assert!(text.starts_with("DTSTART;TZID=UTC:"), "{text}");
            let draft = default_timing_at(now, "America/New_York");
            let _ = rrule_from_draft(&draft, true);
        }
    }

    /// Byte-length-15 DTSTART values with one two-byte scalar sweeping every
    /// position, so each positional digit boundary is straddled once.
    fn multibyte_dtstart_values() -> Vec<String> {
        let valid = "20260701T093000";
        let mut values = Vec::new();
        for i in 0..valid.len() - 2 {
            // Replacing two ASCII digits with one two-byte `\u{e9}` keeps the
            // byte length at exactly 15 while moving the scalar across every
            // char boundary the shape validators slice at.
            values.push(format!("{}\u{e9}{}", &valid[..i], &valid[i + 2..]));
        }
        values
    }

    #[test]
    fn multibyte_hostile_text_never_panics_any_projection() {
        // Regression: byte-length shape guards sliced at fixed byte positions,
        // panicking when a multibyte scalar straddled the boundary.
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        let mut draft = default_timing_at(now, "UTC");
        draft.frequency = FrequencyPreset::Advanced;
        for value in multibyte_dtstart_values() {
            for hostile in [
                format!("DTSTART;TZID=UTC:{value}\nRRULE:FREQ=DAILY"),
                format!("DTSTART:{value}Z\nRRULE:FREQ=DAILY"),
            ] {
                draft.rrule = hostile.clone();
                let _ = rrule_from_draft(&draft, false);
                let _ = timing_from_draft(&draft, false);
                let _ = super::super::task_record::host_frequency_kind(&hostile);
                let entry = ScheduleCatalogEntry {
                    record: ScheduleRecord::RRule(super::super::model::RRuleScheduleRecord {
                        id: "t".into(),
                        title: "t".into(),
                        prompt: "p".into(),
                        rrule: hostile.clone(),
                        scheduled_at: "2026-07-15T09:00:00.000Z".into(),
                    }),
                    target: super::super::model::ScheduleTarget::Session {
                        session_id: "s".into(),
                    },
                    involved_session_ids: vec![],
                    status: super::super::model::CatalogStatus::Active,
                    created_at: None,
                    updated_at: None,
                    execution_active: None,
                    delivery_floor_ends_at: None,
                    last_delivery: None,
                    ended_reason: None,
                };
                let _ = timing_from_record_at(&entry, now, "UTC");
                let parsed = super::super::rrule::RRule::parse(&hostile);
                assert!(
                    parsed.is_err(),
                    "multibyte digit text must reject: {hostile}"
                );
            }
        }
    }

    #[test]
    fn dst_gap_clock_time_projects_without_panic() {
        // America/New_York sprang forward on 2026-03-08: 02:30 never existed.
        let now = super::super::cron::parse_instant_ms("2026-03-08T00:00:00.000Z").unwrap();
        let entry = ScheduleCatalogEntry {
            record: ScheduleRecord::Daily(super::super::model::DailyScheduleRecord {
                id: "t".into(),
                title: "t".into(),
                prompt: "p".into(),
                time: "02:30:00.000".into(),
                time_zone: "America/New_York".into(),
                scheduled_at: "2026-03-08T07:30:00.000Z".into(),
            }),
            target: super::super::model::ScheduleTarget::Session {
                session_id: "s".into(),
            },
            involved_session_ids: vec![],
            status: super::super::model::CatalogStatus::Active,
            created_at: None,
            updated_at: None,
            execution_active: None,
            delivery_floor_ends_at: None,
            last_delivery: None,
            ended_reason: None,
        };
        let draft = timing_from_record_at(&entry, now, "UTC");
        assert_eq!(draft.frequency, FrequencyPreset::Daily);
        assert_eq!(draft.daily_time, "02:30");
        let text = rrule_from_draft(&draft, true);
        assert!(text.contains("FREQ=DAILY"), "{text}");
        // Fall-back overlap: 01:30 happens twice; the projection still resolves.
        let mut fall = draft.clone();
        fall.daily_time = "01:30".to_owned();
        let _ = rrule_from_draft(&fall, true);
    }

    #[test]
    fn guided_monthly_and_interval_recurrences_round_trip_without_panic() {
        let now = super::super::cron::parse_instant_ms("2026-07-01T08:00:00.000Z").unwrap();
        for (frequency, month_day) in [
            (FrequencyPreset::Monthly, 31),
            (FrequencyPreset::Monthly, 1),
            (FrequencyPreset::Weekly, 15),
            (FrequencyPreset::Daily, 15),
        ] {
            let mut draft = default_timing_at(now, "UTC");
            draft.frequency = frequency;
            draft.month_day = month_day;
            draft.retained_timing = Some(ScheduleTiming::Daily {
                daily: DailyInput {
                    time: "09:30:00.000".into(),
                    time_zone: "UTC".into(),
                },
            });
            let text = rrule_from_draft(&draft, true);
            assert!(text.starts_with("DTSTART;TZID=UTC:"), "{text}");
            let timing = timing_from_draft(&draft, true);
            assert!(matches!(timing, ScheduleTiming::RRule { .. }));
        }
    }
}
