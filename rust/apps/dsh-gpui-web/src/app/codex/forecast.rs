//! quota-forecast-view.js and `formatQuotaForecastLines`: what a runway forecast
//! says. Every date is counted from the reading, so a later look at the same
//! reading says the same.
use super::{
    figures::{self, Clock},
    locale::text,
};
use serde_json::Value;

/// One window's reading and when it is being looked at.
#[derive(Clone, Copy)]
pub(super) struct Reading<'a> {
    pub forecast: &'a Value,
    pub fetched: Option<i64>,
    pub now: i64,
    pub reset: Option<i64>,
    pub remaining: f64,
    /// Length of the window in seconds.
    pub seconds: f64,
    /// The newest attempt to read it failed.
    pub failed: bool,
}

/// How long a reading counts as current.
const FRESH: i64 = 300;

/// Whether numbers read at `fetched` may no longer be true.
pub(super) fn stale(fetched: Option<i64>, reset: Option<i64>, now: i64, failed: bool) -> bool {
    failed
        || fetched.is_some_and(|at| at > now || now - at > FRESH)
        || reset.is_some_and(|at| at <= now)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Stale,
    Exhausted,
    Calibrating,
    Resolution,
    Changing,
    /// No use seen for this many seconds.
    Idle(f64),
    Reset,
    Time(i64, i64),
}

/// quota-pace.js: rounder than the error of a whole-percent reading.
fn round_runway(seconds: f64) -> f64 {
    let hours = seconds / 3600.;
    if seconds <= 0. {
        seconds
    } else if hours < 1. {
        ((seconds / 300.).round() * 300.).max(300.)
    } else if hours < 48. {
        hours.round().max(1.) * 3600.
    } else {
        (hours / 6.).round() * 6. * 3600.
    }
}

fn view(r: &Reading) -> View {
    let f = r.forecast;
    if stale(r.fetched, r.reset, r.now, r.failed) {
        return View::Stale;
    }
    if r.remaining <= 0. {
        return View::Exhausted;
    }
    match f["status"].as_str() {
        Some("ready") => (),
        Some("flat") => return View::Idle(f["observedSpan"].as_f64().unwrap_or_default()),
        _ => {
            return match f["reason"].as_str() {
                Some("stale") => View::Stale,
                Some("resolution") => View::Resolution,
                Some("changing-pace") => View::Changing,
                _ => View::Calibrating,
            };
        }
    }
    let (Some(at), Some(middle)) = (r.fetched, f["runwaySeconds"].as_f64()) else {
        return View::Calibrating;
    };
    let provisional = f["provisional"] == true;
    let bound = |key: &str| f[key].as_f64().filter(|_| !provisional);
    let (low, high) = (bound("runwayMinSeconds"), bound("runwayMaxSeconds"));
    let reset = r.reset.map(|reset| (reset - at) as f64);
    if f["survivesReset"] == "yes"
        && low
            .zip(reset)
            .is_some_and(|(low, reset)| low > 0. && low >= reset)
    {
        return View::Reset;
    }
    let since = (r.now - at) as f64;
    if low.unwrap_or(middle) <= since {
        return View::Stale;
    }
    let range = low
        .zip(high)
        .map(|(low, high)| (round_runway(low), round_runway(high)))
        .filter(|(low, high)| *low > 0. && high > low);
    let (min, max) = range.unwrap_or_else(|| (round_runway(middle), round_runway(middle)));
    if min <= 0. {
        return View::Calibrating;
    }
    if min <= since {
        return View::Stale;
    }
    let grid = if min < 3600. { 300. } else { 3600. };
    let round = |seconds: f64| ((at as f64 + seconds) / grid).round() as i64 * grid as i64;
    let (earliest, latest) = (round(min), round(max));
    // Once a reset falls inside the range, nobody can say when this allowance ends.
    let furthest = (latest as f64).max(at as f64 + high.unwrap_or(middle));
    if r.reset.is_some_and(|reset| furthest >= reset as f64) {
        return View::Calibrating;
    }
    View::Time(earliest, latest)
}

/// How exactly a date is told.
#[derive(Clone, Copy, PartialEq)]
enum Grain {
    /// Today and tomorrow by name, later days as weekday or date.
    Near,
    /// Always the weekday and the part of the day.
    Part,
    /// The weekday alone.
    Day,
}

struct Moment {
    day: jiff::civil::Date,
    period: &'static str,
    part: &'static str,
    label: String,
}

fn fill(text: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(text.to_owned(), |text, (name, value)| {
        text.replace(name, value)
    })
}

/// When something happens in words, such as "Thursday morning".
fn when(
    (earliest, latest): (i64, i64),
    grain: Grain,
    now: i64,
    lang: &str,
    clock: Clock,
) -> Option<String> {
    let today = clock(now)?.date();
    let name = |at: i64| -> Option<Moment> {
        let local = clock(at)?;
        let date = local.date();
        let gap = (date - today).get_days();
        let short = lang == "zh" || grain == Grain::Part && lang == "ja";
        let weekday = || figures::weekday(date.weekday(), short, lang);
        let day = match gap {
            _ if grain == Grain::Part => weekday(),
            0 => text(lang, "paceDay_today").to_owned(),
            1 => text(lang, "paceDay_tomorrow").to_owned(),
            2..7 => weekday(),
            _ => figures::day(local, lang),
        };
        let (period, part) = match local.hour() {
            ..5 => ("early", "pacePart_early"),
            ..12 => ("morning", "pacePart_morning"),
            ..18 => ("afternoon", "pacePart_afternoon"),
            ..23 => ("evening", "pacePart_evening"),
            _ => ("night", "pacePart_night"),
        };
        let part = text(lang, part);
        let key = match (grain, gap, period) {
            (Grain::Part, _, "early") => "quotaOutlookEarly",
            (Grain::Part, ..) => "quotaOutlookPart",
            (_, 0, "early") => "quotaWhenEarlyToday",
            (_, 0, "night") => "quotaWhenTonight",
            (_, 0, _) => "quotaWhenToday",
            (_, _, "early") => "quotaWhenEarly",
            _ => "paceWhen",
        };
        let label = fill(text(lang, key), &[("{day}", &day), ("{part}", part)]);
        Some(Moment {
            day: date,
            period,
            part,
            label,
        })
    };
    if grain == Grain::Day {
        let short = matches!(lang, "zh" | "ja");
        return Some(figures::weekday(clock(earliest)?.weekday(), short, lang));
    }
    let (from, to) = (name(earliest)?, name(latest)?);
    if from.day == to.day && from.label == to.label {
        return Some(from.label);
    }
    if grain == Grain::Part && from.day != to.day {
        let words = [("{from}", from.label.as_str()), ("{to}", &to.label)];
        return Some(fill(text(lang, "quotaOutlookRange"), &words));
    }
    let same = from.day == to.day;
    let end = if same {
        let words = [("{part}", to.part), ("{label}", to.label.as_str())];
        fill(text(lang, "quotaWhenRangeEnd"), &words)
    } else {
        to.label.clone()
    };
    let key = if same && from.period == "early" && to.period == "morning" {
        "quotaWhenEarlyMorningRange"
    } else {
        "quotaWhenRange"
    };
    let words = [
        ("{from}", from.label.as_str()),
        ("{to}", &end),
        ("{latest}", &to.label),
    ];
    Some(fill(text(lang, key), &words))
}

/// The short-term estimate in one sentence.
fn sentence(view: View, now: i64, lang: &str, clock: Clock) -> String {
    let key = match view {
        View::Time(from, to) => {
            if let Some(when) = when((from, to), Grain::Near, now, lang, clock) {
                return text(lang, "quotaForecastAt").replace("{when}", &when);
            }
            "quotaForecastCalibrating"
        }
        View::Stale => "forecastStale",
        View::Exhausted => "quotaExhausted",
        View::Calibrating => "quotaForecastCalibrating",
        View::Resolution => "forecastResolution",
        View::Changing => "forecastChanging",
        View::Idle(_) => "quotaForecastIdle",
        View::Reset => "quotaForecastUntilReset",
    };
    text(lang, key).to_owned()
}

#[derive(Debug, PartialEq)]
pub(super) struct Line {
    pub text: String,
    /// The outlook for the whole window, which reads a step stronger.
    pub outlook: bool,
}

/// The outlook for the window, the daily budget and the short-term estimate,
/// as far as each is known.
pub(super) fn lines(r: &Reading, lang: &str, clock: Clock) -> Vec<Line> {
    let view = view(r);
    let line = |text: String| Line {
        text,
        outlook: false,
    };
    let outlook = &r.forecast["exhaustion"];
    let level = r.forecast["risk"]
        .as_str()
        .filter(|_| outlook["status"] == "ready" && !matches!(view, View::Stale | View::Exhausted));
    let Some(level) = level else {
        return vec![line(match view {
            View::Idle(span) if span >= 60. => {
                text(lang, "quotaForecastIdleFor").replace("{duration}", &figures::span(span, lang))
            }
            _ => sentence(view, r.now, lang, clock),
        })];
    };
    let get = |key: &str| outlook[key].as_f64().unwrap_or_default();
    let probability = get("probability");
    let uncertain =
        get("probabilityHigh") - get("probabilityLow") > 0.25 || outlook["misfit"] == true;
    let at = |quantile: usize| outlook["runOutAt"][quantile].as_f64().map(|at| at as i64);
    let date = at(0)
        .zip(at(1))
        .zip(at(2))
        .filter(|_| !uncertain && level != "low")
        .and_then(|((early, middle), late)| {
            let width = (late - early) as f64;
            let (span, grain) = if width <= 86_400. {
                ((middle, middle), Grain::Part)
            } else if width <= (0.3 * r.seconds).max(43_200.) {
                ((early, late), Grain::Part)
            } else {
                ((middle, middle), Grain::Day)
            };
            when(span, grain, r.now, lang, clock)
        });
    let mut out = vec![Line {
        outlook: true,
        text: match date {
            Some(date) => text(
                lang,
                if level == "very-likely" {
                    "quotaResetOutlookExpectedWhen"
                } else {
                    "quotaResetOutlookIfExhausted"
                },
            )
            .replace("{when}", &date),
            None if uncertain || level != "low" => {
                text(lang, "quotaResetOutlookUncertain").to_owned()
            }
            None if probability < 0.05 => text(lang, "quotaResetOutlookLastsSure").to_owned(),
            None => text(lang, "quotaResetOutlookLasts").to_owned(),
        },
    }];
    let elapsed = get("elapsedHours");
    if (level != "low" || uncertain) && get("horizonHours") >= 24. && elapsed > 0. {
        let used = figures::share(get("usedPercent") / elapsed * 24., lang);
        let budget = figures::share(get("needPacePerHour") * 24., lang);
        let words = [("{used}", used.as_str()), ("{budget}", &budget)];
        out.push(line(fill(text(lang, "quotaResetOutlookBudget"), &words)));
    }
    if matches!(view, View::Time(..)) {
        out.push(line(sentence(view, r.now, lang, clock)));
    }
    out
}

/// The cases of tests/quota-forecast-view.test.mjs.
#[cfg(test)]
mod tests {
    use super::*;
    use jiff::{SignedDuration, Timestamp, civil::DateTime};
    use serde_json::json;

    fn at(time: &str) -> i64 {
        format!("{time}Z").parse::<Timestamp>().unwrap().as_second()
    }
    fn clock(hours: i64) -> impl Fn(i64) -> Option<DateTime> {
        move |at| {
            let epoch = jiff::civil::date(1970, 1, 1).at(0, 0, 0, 0);
            let shift = SignedDuration::from_secs(at + hours * 3600);
            epoch.checked_add(shift).ok()
        }
    }
    fn ready(extra: Value) -> Value {
        let mut value = json!({"status":"ready","runwaySeconds":7200,"runwayMinSeconds":3600,
            "runwayMaxSeconds":10800,"survivesReset":"no"});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        value
    }
    const NOW: i64 = 1_792_843_200;
    fn reading(forecast: &Value) -> Reading<'_> {
        Reading {
            forecast,
            fetched: Some(NOW),
            now: NOW,
            reset: None,
            remaining: 40.,
            seconds: 604_800.,
            failed: false,
        }
    }

    #[test]
    fn dates_count_from_the_reading() {
        let f = ready(json!({}));
        let first = view(&reading(&f));
        assert_eq!(first, View::Time(NOW + 3600, NOW + 10800));
        let later = Reading {
            now: NOW + 120,
            ..reading(&f)
        };
        assert_eq!(view(&later), first);
    }
    #[test]
    fn old_readings_stop_predicting() {
        let f = ready(json!({}));
        let looked = |fetched: i64, reset: Option<i64>, failed| {
            view(&Reading {
                fetched: Some(fetched),
                reset,
                failed,
                ..reading(&f)
            })
        };
        assert_eq!(looked(NOW - 301, None, false), View::Stale);
        assert_eq!(looked(NOW + 1, None, false), View::Stale);
        assert_eq!(looked(NOW, Some(NOW), false), View::Stale);
        assert_eq!(looked(NOW, None, true), View::Stale);
        let short = json!({"status":"ready","runwaySeconds":60});
        let passed = Reading {
            fetched: Some(NOW - 300),
            ..reading(&short)
        };
        assert_eq!(view(&passed), View::Stale);
        let lasts = ready(json!({"survivesReset":"yes"}));
        let until = |reset| {
            view(&Reading {
                reset,
                ..reading(&lasts)
            })
        };
        assert_ne!(until(None), View::Reset);
        assert_eq!(until(Some(NOW + 1800)), View::Reset);
    }
    #[test]
    fn a_rough_date_promises_nothing_past_the_reset() {
        let until = |f: &Value| {
            view(&Reading {
                reset: Some(NOW + 7200),
                ..reading(f)
            })
        };
        assert_eq!(until(&ready(json!({}))), View::Calibrating);
        assert_eq!(
            until(&ready(json!({"provisional":true}))),
            View::Calibrating
        );
        let soon = ready(json!({"provisional":true,"runwaySeconds":3600}));
        assert!(matches!(until(&soon), View::Time(..)));
    }
    #[test]
    fn a_date_is_told_on_the_viewers_calendar() {
        let tell = |from: &str, to: &str, now: &str, zone: i64, lang| {
            when((at(from), at(to)), Grain::Near, at(now), lang, &clock(zone)).unwrap()
        };
        let year = ("2026-12-31T17:00:00", "2026-12-31T14:00:00");
        assert_eq!(tell(year.0, year.0, year.1, 9, "zh"), "明天凌晨");
        assert_eq!(
            tell(year.0, year.0, year.1, 9, "en"),
            "early tomorrow morning"
        );
        for (zone, zh, en) in [
            (0, "周三下午", "Wednesday afternoon"),
            (9, "周四凌晨", "early Thursday morning"),
            (-7, "周三早上", "Wednesday morning"),
            (1, "周三晚上", "Wednesday evening"),
        ] {
            let (when, now) = ("2026-10-28T17:00:00", "2026-10-25T02:00:00");
            assert_eq!(tell(when, when, now, zone, "zh"), zh);
            assert_eq!(tell(when, when, now, zone, "en"), en);
        }
        let now = "2026-10-25T00:00:00";
        let today = |time: &str| tell(time, time, now, 9, "en");
        assert_eq!(today("2026-10-25T07:00:00"), "this afternoon");
        assert_eq!(today("2026-10-25T14:00:00"), "tonight");
        let range = |from, to, lang| tell(from, to, now, 9, lang);
        let (noon, evening) = ("2026-10-27T04:00:00", "2026-10-27T12:00:00");
        assert_eq!(range(noon, evening, "zh"), "周二下午至晚上");
        assert_eq!(range("2026-10-27T10:00:00", evening, "zh"), "周二晚上");
        let (dawn, morning) = ("2026-10-26T18:00:00", "2026-10-27T00:00:00");
        assert_eq!(range(dawn, morning, "zh"), "周二凌晨至早上");
        assert_eq!(range(dawn, morning, "en"), "Tuesday morning");
    }
    #[test]
    fn the_outlook_speaks_before_the_short_estimate() {
        let outlook = |risk: &str, p: f64, width: i64| {
            let middle = NOW + 2 * 86_400;
            ready(
                json!({"risk":risk,"exhaustion":{"status":"ready","probability":p,
                "probabilityLow":p,"probabilityHigh":p,"horizonHours":100.,"elapsedHours":48.,
                "usedPercent":60.,"needPacePerHour":0.4,
                "runOutAt":[middle - width / 2, middle, middle + width / 2]}}),
            )
        };
        let say = |f: &Value| -> Vec<String> {
            lines(&reading(f), "en", &clock(0))
                .into_iter()
                .map(|line| line.text)
                .collect()
        };
        let likely = say(&outlook("very-likely", 0.97, 3600));
        assert_eq!(likely[0], "Likely to run out: Monday afternoon");
        assert_eq!(
            likely[1],
            "You’ve used about 30% a day\nYou have about 10% a day left"
        );
        assert!(likely[2].starts_with("Expected to run out "));
        assert!(say(&outlook("possible", 0.3, 3600))[0].starts_with("If it runs out: "));
        assert_eq!(
            say(&outlook("likely", 0.6, 5 * 86_400))[0],
            "If it runs out: Monday"
        );
        assert_eq!(
            say(&outlook("low", 0.01, 3600))[0],
            "Should last comfortably"
        );
        assert_eq!(say(&outlook("low", 0.1, 3600))[0], "Likely to last");
        let quiet = json!({"status":"flat","observedSpan":7200});
        assert_eq!(
            say(&quiet),
            ["No change in the displayed balance for 2 hours"]
        );
    }
}
