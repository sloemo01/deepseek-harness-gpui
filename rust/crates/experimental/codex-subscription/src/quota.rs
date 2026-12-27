//! Official usage (usage.js:16–49,121–199). No browser-visible raw payloads.
#[path = "forecast.rs"]
mod forecast;
use crate::locale::text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub pool: String,
    pub name: Option<String>,
    pub seconds: i64,
    pub used: f64,
    pub reset: Option<i64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub plan: Option<String>,
    pub windows: Vec<Window>,
    pub fetched_at: i64,
    pub reset_credits: Option<u64>,
    /// Name and expiry of each available reset, as far as this reply has them.
    pub resets: Vec<Reset>,
    pub credits: Option<Credits>,
    pub spend_limit: Option<SpendLimit>,
    pub spend_reached: bool,
    pub blocked: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reset {
    pub name: Option<String>,
    pub expires_at: Option<i64>,
}
/// Extra credits bought or granted beside the plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credits {
    pub unlimited: bool,
    pub balance: Option<String>,
    pub expires_at: Option<i64>,
    /// The expiry is the published date of a grant, not something the service said.
    pub estimated: bool,
    pub local_messages: Option<[u64; 2]>,
    pub cloud_messages: Option<[u64; 2]>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendLimit {
    pub limit: String,
    pub used: String,
    pub remaining: f64,
    pub reset: Option<i64>,
}
fn parse_window(pool: &str, name: Option<&str>, v: &Value, now: i64) -> Option<Window> {
    let used = v["used_percent"]
        .as_f64()
        .filter(|n| (0.0..=100.0).contains(n))?;
    let seconds = v["limit_window_seconds"].as_i64().filter(|v| *v > 0)?;
    let reset = match &v["reset_at"] {
        n if n.is_null() || n.as_i64() == Some(0) => v["reset_after_seconds"]
            .as_i64()
            .filter(|n| *n > 0)
            .and_then(|n| now.checked_add(n)),
        n => Some(n.as_i64().filter(|t| *t > 0 && *t <= 9007199254740991)?),
    };
    Some(Window {
        pool: pool.to_owned(),
        name: name.map(str::to_owned),
        seconds,
        used,
        reset,
    })
}
/// Seconds since 1970, from a number or a date.
fn moment(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| timestamp(v))
        .filter(|at| *at > 0 && *at <= 9_007_199_254_740_991)
}
impl Credits {
    /// `None` without credits; `Err` for a reply that cannot be trusted.
    fn parse(v: &Value, plan: Option<&str>, now: i64) -> Result<Option<Self>, ()> {
        if v.is_null() {
            return Ok(None);
        }
        let flag = |key: &str| v[key].as_bool().ok_or(());
        let (has, unlimited) = (flag("has_credits")?, flag("unlimited")?);
        if !has {
            return Ok(None);
        }
        let balance = match &v["balance"] {
            Value::Null => None,
            balance => Some(
                balance
                    .as_str()
                    .filter(|s| decimal(s))
                    .ok_or(())?
                    .to_owned(),
            ),
        };
        let (mut expires_at, mut estimated) = (None, false);
        if !unlimited {
            expires_at = moment(&v["expires_at"]).filter(|at| *at > now);
            if expires_at.is_none() {
                expires_at = granted(plan, balance.as_deref(), now);
                estimated = expires_at.is_some();
            }
        }
        let range = |key: &str| {
            let pair = v[key].as_array().filter(|pair| pair.len() == 2)?;
            Some([pair[0].as_u64()?, pair[1].as_u64()?])
        };
        Ok(Some(Self {
            unlimited,
            balance,
            expires_at,
            estimated,
            local_messages: range("approx_local_messages"),
            cloud_messages: range("approx_cloud_messages"),
        }))
    }
}
/// credit-expiry.js: the credits Pro accounts were granted for the Pro 200 cut
/// end on 2026-12-31 (OpenAI notice). A much larger balance includes bought
/// credits, which do not end, so it gets no date. Noon UTC is the 31st everywhere.
fn granted(plan: Option<&str>, balance: Option<&str>, now: i64) -> Option<i64> {
    const GRANT: f64 = 62_500.;
    const END: i64 = 1_798_718_400;
    let amount = balance?.parse::<f64>().ok()?;
    (plan == Some("pro") && (GRANT..=GRANT * 1.1).contains(&amount) && now < END).then_some(END)
}
fn decimal(s: &str) -> bool {
    let raw = s.strip_prefix('-').unwrap_or(s);
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit());
    s.len() <= 64
        && raw.split_once('.').map_or_else(
            || digits(raw),
            |(whole, fraction)| digits(whole) && digits(fraction),
        )
}
impl Usage {
    pub fn parse(raw: &Value, now: i64) -> Option<Self> {
        raw.as_object()?;
        let mut windows = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |id: &str, name: Option<&str>, pool: &Value| -> Option<()> {
            if pool.is_null() {
                return Some(());
            }
            pool.as_object()?;
            let mut items = Vec::new();
            for field in ["primary_window", "secondary_window"] {
                if !pool[field].is_null() {
                    items.push(parse_window(id, name, &pool[field], now)?);
                }
            }
            if !items.is_empty() && seen.insert(id.to_owned()) {
                windows.extend(items);
            }
            Some(())
        };
        add("codex", None, &raw["rate_limit"])?;
        if !raw["additional_rate_limits"].is_null() {
            for row in raw["additional_rate_limits"].as_array()? {
                let name = match &row["limit_name"] {
                    Value::Null => None,
                    s => Some(s.as_str()?).filter(|s| !s.is_empty()),
                };
                add(
                    row["metered_feature"].as_str().filter(|s| !s.is_empty())?,
                    name,
                    &row["rate_limit"],
                )?;
            }
        }
        add(
            "code_review",
            Some("Code review"),
            &raw["code_review_rate_limit"],
        )?;
        if let Some(chat) = raw["chatpass"]["windows"].as_array() {
            for v in chat.iter().filter(|v| !v.is_null()) {
                windows.push(parse_window("chatpass", None, v, now)?);
            }
        }
        let plan = raw["plan_type"]
            .as_str()
            .filter(|s| {
                (1..=32).contains(&s.len())
                    && s.bytes()
                        .enumerate()
                        .all(|(i, c)| c.is_ascii_lowercase() || i > 0 && c == b'_')
            })
            .map(str::to_owned);
        let mut resets = Vec::new();
        let reset_credits = match &raw["rate_limit_reset_credits"] {
            Value::Null => None,
            v => {
                if !v["credits"].is_null() {
                    resets = v["credits"]
                        .as_array()?
                        .iter()
                        .filter(|credit| {
                            credit["status"]
                                .as_str()
                                .is_some_and(|s| s.eq_ignore_ascii_case("available"))
                        })
                        .take(64)
                        .map(|credit| Reset {
                            name: credit["title"]
                                .as_str()
                                .map(str::trim)
                                .filter(|title| !title.is_empty())
                                .map(|title| title.chars().take(120).collect()),
                            expires_at: moment(&credit["expires_at"]),
                        })
                        .collect();
                }
                Some(v["available_count"].as_u64()?)
            }
        };
        let credits = Credits::parse(&raw["credits"], plan.as_deref(), now).ok()?;
        let spend_limit = match &raw["spend_control"]["individual_limit"] {
            Value::Null => None,
            v => Some(SpendLimit {
                limit: v["limit"].as_str().filter(|s| decimal(s))?.into(),
                used: v["used"].as_str().filter(|s| decimal(s))?.into(),
                remaining: v["remaining_percent"]
                    .as_f64()
                    .filter(|n| (0.0..=100.0).contains(n))?,
                reset: match &v["reset_at"] {
                    at if at.is_null() || *at == 0 => None,
                    at => Some(at.as_i64().filter(|at| *at > 0)?),
                },
            }),
        };
        let spend_reached = raw["spend_control"]["reached"] == true;
        Some(Self {
            plan,
            windows,
            fetched_at: now,
            reset_credits,
            resets,
            credits,
            spend_limit,
            spend_reached,
            blocked: spend_reached
                || raw["rate_limit_reached_type"]
                    .as_str()
                    .or_else(|| raw.pointer("/rate_limit_reached_type/type")?.as_str())
                    .is_some_and(|s| {
                        s.starts_with("workspace_") && s.ends_with("usage_limit_reached")
                    }),
        })
    }
    // quota-retry.js:60–84. Never wake for a feature meter or only a subset of exhausted windows.
    pub(crate) fn reset_wait(&self, now: i64) -> Option<u64> {
        if self.blocked {
            return None;
        }
        let mut latest = None;
        for w in self
            .windows
            .iter()
            .filter(|w| w.pool == "codex" && w.used >= 99.9)
        {
            let delay = w.reset?.checked_sub(now)?;
            if !(1..=21600).contains(&w.seconds) || !(1..=21590).contains(&delay) {
                return None;
            }
            latest = Some(delay.max(latest.unwrap_or_default()));
        }
        latest.map(|s| (s as u64 + 10) * 1000)
    }
    /// Seconds until this reading should be renewed.
    pub fn cadence(&self) -> i64 {
        cadence(self.windows.iter().filter(|w| w.pool == "codex"))
    }
}
/// quota-cadence.js: the fuller a window, the sooner the next look.
fn cadence<'a>(windows: impl Iterator<Item = &'a Window>) -> i64 {
    match windows.map(|w| w.used).fold(0., f64::max) {
        high if high >= 99. => 5,
        high if high >= 90. => 15,
        high if high >= 75. => 30,
        _ => 60,
    }
}
impl Window {
    // capability-settings.js:67–75; code-review and ChatPass never drive the warning.
    fn alerts(&self, now: i64, mode: &str, short: f64, long: f64) -> bool {
        let limit = match (mode, self.seconds <= 21600) {
            ("off", _) => return false,
            ("early", true) => 50.,
            ("custom", true) => short,
            ("custom", false) => long,
            _ => 20.,
        };
        self.meter() && self.reset.is_none_or(|at| at > now) && 100. - self.used <= limit
    }
    fn meter(&self) -> bool {
        !matches!(self.pool.as_str(), "code_review" | "chatpass")
    }
    pub fn label(&self, lang: &str) -> String {
        // client-shared.js:39–50 permits small provider duration variations.
        let s = self.seconds as f64;
        for (duration, key) in [
            (18000., "windowFiveHours"),
            (86400., "windowDaily"),
            (604800., "windowWeekly"),
            (2592000., "windowMonthly"),
            (31536000., "windowAnnual"),
        ] {
            if (duration * 0.95..=duration * 1.05).contains(&s) {
                return text(lang, key).to_owned();
            }
        }
        let (key, value) = if self.seconds % 86400 == 0 || s >= 172800. {
            ("windowDays", s / 86400.)
        } else {
            ("windowHours", s / 3600.)
        };
        text(lang, key).replace("{value}", &((value * 10.).round() / 10.).to_string())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exhausted_short_primary_windows_can_wake() {
        let mut raw = json!({"rate_limit":{"primary_window":{"used_percent":99.9,"limit_window_seconds":18000,"reset_at":500}},"code_review_rate_limit":{"primary_window":{"used_percent":100,"limit_window_seconds":604800}}});
        let delay = |raw: &Value| Usage::parse(raw, 100)?.reset_wait(100);
        assert_eq!(delay(&raw), Some(410000));
        raw["rate_limit_reached_type"] = json!({"type":"workspace_monthly_usage_limit_reached"});
        assert_eq!(delay(&raw), None);
        raw["rate_limit_reached_type"] = Value::Null;
        raw["rate_limit"]["secondary_window"] =
            json!({"used_percent":100,"limit_window_seconds":604800,"reset_at":600});
        assert_eq!(delay(&raw), None);
        raw["rate_limit"]["secondary_window"]["limit_window_seconds"] = json!(3600);
        assert_eq!(delay(&raw), Some(510000));
        for end in [0, 100, 21691] {
            raw["rate_limit"]["secondary_window"]["reset_at"] = json!(end);
            assert_eq!(delay(&raw), None);
        }
    }
    #[test]
    fn windows_alert_and_staleness() {
        let mut input = json!({"plan_type":"plus","rate_limit":{"primary_window":{"used_percent":55.5,"limit_window_seconds":18000,"reset_after_seconds":600},"secondary_window":{"used_percent":73,"limit_window_seconds":604800,"reset_at":9000}},"code_review_rate_limit":{"primary_window":{"used_percent":100,"limit_window_seconds":60}},"chatpass":{"windows":[{"used_percent":99,"limit_window_seconds":86400}]}});
        let usage = Usage::parse(&input, 100).unwrap();
        assert_eq!(usage.windows.len(), 4);
        assert_eq!(usage.cadence(), 60);
        assert_eq!(usage.windows[0].reset, Some(700));
        assert_eq!(usage.windows[1].label("en"), text("en", "windowWeekly"));
        let alerts = |mode: &str| -> Vec<_> {
            usage
                .windows
                .iter()
                .filter(|w| w.alerts(120, mode, 50., 30.))
                .map(|w| w.seconds)
                .collect()
        };
        assert!(alerts("off").is_empty());
        assert!(alerts("important").is_empty());
        assert_eq!(alerts("early"), [18000]);
        assert_eq!(alerts("custom"), [18000, 604800]);
        assert!(!usage.windows[0].alerts(700, "early", 0., 0.));
        assert_eq!(usage.windows[2].name.as_deref(), Some("Code review"));
        input["rate_limit"]["primary_window"]["used_percent"] = json!(101);
        assert!(Usage::parse(&input, 0).is_none());
    }
}

use crate::{
    accounts::{Access, Accounts},
    failure::{Failure, Kind},
};
use dsh_llm_llm_pi_ai::units::u084b::codex_handle;
use reqwest::header::HeaderMap;
use std::{collections::HashMap, time::Duration};
use tokio::sync::Mutex;
// plan-history.js:23–56; usage-profile.js:12–29. Explicit allowlist, no profile identity.
fn timestamp(v: &Value) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|n| n.timestamp())
}
fn report(raw: &Value, history: bool) -> Option<Value> {
    if history {
        let mut periods: Vec<_> = raw["periods"]
            .as_array()?
            .iter()
            .take(64)
            .filter_map(|v| {
                let from = timestamp(&v["starts_at"])?;
                let to = timestamp(&v["ends_at"])?;
                if to <= from {
                    return None;
                }
                let mut groups = json!({});
                for g in v["breakdowns"].as_array().into_iter().flatten() {
                    let Some(key @ ("model" | "surface" | "thread_source" | "turn_trigger")) =
                        g["dimension"].as_str()
                    else {
                        continue;
                    };
                    let mut rows: Vec<_> = g["rows"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|r| {
                            let name = r["key"]
                                .as_str()
                                .filter(|s| !s.is_empty() && s.len() <= 96)?;
                            let percent = r["basis_points"].as_f64().filter(|n| *n > 0.)? / 100.;
                            Some((name, percent))
                        })
                        .take(24)
                        .collect();
                    if !rows.is_empty() {
                        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
                        groups[key] = Value::Array(
                            rows.into_iter()
                                .map(|(key, percent)| json!({"key":key,"percent":percent}))
                                .collect(),
                        );
                    }
                }
                Some(json!({"startsAt":from,"endsAt":to,
                "windowMinutes":v["window_minutes"].as_u64().filter(|n|*n>0),
                "usedPercent":v["used_basis_points"].as_f64().filter(|n|*n>=0.).map(|n|n/100.),
                "complete":v["accounting_complete"]==true,"breakdowns":groups}))
            })
            .collect();
        // history-pending.js:3–16: empty boundaries are not a usage report.
        periods.retain(|p| {
            p["usedPercent"].is_number()
                || p["breakdowns"].as_object().is_some_and(|g| !g.is_empty())
        });
        periods.sort_by_key(|p| std::cmp::Reverse(p["startsAt"].as_i64()));
        return Some(
            json!({"periods":periods,"asOf":timestamp(&raw["data_as_of"]),"coverageComplete":raw["coverage_complete"]==true,"coverageStart":timestamp(&raw["coverage_start"]),"approximate":raw["approximate"]!=false}),
        );
    }
    let stats = &raw["stats"];
    stats.as_object()?;
    let mut days: Vec<_> = stats["daily_usage_buckets"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter_map(|v| {
            let d =
                chrono::NaiveDate::parse_from_str(v["start_date"].as_str()?, "%Y-%m-%d").ok()?;
            Some(json!({"date":d.to_string(),"tokens":v["tokens"].as_u64()?}))
        })
        .take(800)
        .collect();
    days.reverse();
    let whole = |key: &str| stats[key].as_u64().filter(|n| *n <= 9_007_199_254_740_991);
    let ratio = |key: &str| {
        stats[key]
            .as_f64()
            .filter(|n| (0.0..=100.0).contains(n))
            .map(|n| (n * 10.).round() / 10.)
    };
    let effort = stats["most_used_reasoning_effort"].as_str().filter(|s| {
        (1..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
    });
    Some(
        json!({"days":days,"lifetimeTokens":whole("lifetime_tokens"),"totalThreads":whole("total_threads"),
    "currentStreakDays":whole("current_streak_days"),"peakDailyTokens":whole("peak_daily_tokens"),
    "longestStreakDays":whole("longest_streak_days"),"longestRunningTurnSeconds":whole("longest_running_turn_sec"),
    "fastModePercent":ratio("fast_mode_usage_percentage"),"totalSkillsUsed":whole("total_skills_used"),"uniqueSkillsUsed":whole("unique_skills_used"),
    "mostUsedReasoningEffort":effort,"mostUsedReasoningEffortPercent":effort.and_then(|_|ratio("most_used_reasoning_effort_percentage"))}),
    )
}
// usage-heatmap.js:27–45. Materialize the cells once per report, not per frame.
fn grid(report: &mut Value, lang: &str) {
    use chrono::{Datelike, Days, NaiveDate};
    let mut end = chrono::Local::now().date_naive();
    let today = end;
    let mut values = HashMap::new();
    for day in report["days"].as_array().into_iter().flatten() {
        if let Some(d) = day["date"]
            .as_str()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        {
            if d > end && (d - today).num_days() <= 2 {
                end = d;
            }
            values.insert(d, day["tokens"].as_u64().unwrap_or(0));
        }
    }
    let offset = if matches!(lang, "en" | "pt" | "ja") {
        end.weekday().num_days_from_sunday()
    } else {
        end.weekday().num_days_from_monday()
    };
    let cells: Vec<_> = (0..=175 + offset)
        .rev()
        .map(|n| {
            let d = end - Days::new(n.into());
            json!({"date":d.to_string(),"tokens":values.get(&d).copied().unwrap_or(0)})
        })
        .collect();
    report["cells"] = json!(cells.chunks(7).collect::<Vec<_>>());
}
// reset-credits.js:46–89,188–312. The confirmation and redemption IDs differ.
struct Challenge {
    owner: String,
    id: String,
    title: Option<String>,
    description: Option<String>,
    credit_end: Option<i64>,
    credit: String,
    redeem: String,
    ready: i64,
    expires: i64,
    uncertain: bool,
}
struct Credit<'a> {
    id: &'a str,
    end: i64,
    title: Option<String>,
    description: Option<String>,
}
/// The usable resets, the first to expire first.
fn credits(raw: &Value, now: i64) -> Result<Vec<Credit<'_>>, &'static str> {
    const UNREADABLE: &str = "resetFailed";
    let count = raw["available_count"].as_u64().ok_or(UNREADABLE)?;
    let list = raw["credits"].as_array().ok_or(UNREADABLE)?;
    let mut rows = Vec::new();
    for row in list {
        let Some(id) = row["id"]
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .filter(|_| {
                row["status"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case("available"))
            })
        else {
            continue;
        };
        let end = match &row["expires_at"] {
            Value::Null => i64::MAX,
            v => moment(v).ok_or(UNREADABLE)?,
        };
        let copy = |key: &str| {
            row[key]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(240).collect())
        };
        if end > now {
            rows.push(Credit {
                id,
                end,
                title: copy("title"),
                description: copy("description"),
            });
        }
    }
    rows.sort_by_key(|c| c.end);
    rows.truncate(64);
    if count == 0 || rows.is_empty() {
        return Err("resetNoCredit");
    }
    Ok(rows)
}

#[derive(Default)]
struct Resets {
    refs: HashMap<String, (String, String)>,
    pending: HashMap<String, Challenge>,
}
impl Resets {
    fn inspect(&mut self, raw: &Value, owner: &str, now: i64) -> Result<Value, &'static str> {
        let rows = credits(raw, now)?;
        let mut public = vec![];
        self.refs.clear();
        for c in rows {
            let key = codex_handle();
            self.refs
                .insert(key.clone(), (owner.to_owned(), c.id.to_owned()));
            public.push(
                json!({"ref":key,"name":c.title,"expiresAt":(c.end!=i64::MAX).then_some(c.end)}),
            );
        }
        Ok(json!({"availableCount":raw["available_count"],"credits":public}))
    }
    fn selection(&self, p: &Value, owner: &str) -> Result<Option<&str>, &'static str> {
        let Some(key) = p.get("creditRef") else {
            return Ok(None);
        };
        self.refs
            .get(key.as_str().ok_or("resetExpired")?)
            .filter(|(id, _)| id == owner)
            .map(|(_, s)| Some(s.as_str()))
            .ok_or("resetExpired")
    }
}
impl Challenge {
    fn prepare(
        raw: &Value,
        owner: &str,
        now: i64,
        selected: Option<&str>,
    ) -> Result<Self, &'static str> {
        let Credit {
            id: credit,
            end,
            title,
            description,
        } = credits(raw, now)?
            .into_iter()
            .find(|c| selected.is_none_or(|id| id == c.id))
            .filter(|c| c.end > now + 5)
            .ok_or("resetExpired")?;
        Ok(Self {
            owner: owner.to_owned(),
            id: codex_handle(),
            title,
            description,
            credit_end: (end != i64::MAX).then_some(end),
            credit: credit.into(),
            redeem: codex_handle(),
            ready: now + 5,
            expires: end.min(now + 60),
            uncertain: false,
        })
    }
    fn view(&self) -> Value {
        json!({"challengeId":self.id,"title":self.title,"description":self.description,"creditExpiresAt":self.credit_end,"readyAt":self.ready,"expiresAt":self.expires,"uncertain":self.uncertain})
    }
    fn authorize(&mut self, user: &str, payload: &Value, now: i64) -> Result<Value, &'static str> {
        if user != self.owner {
            return Err("resetAccountChanged");
        }
        if payload["challengeId"] != self.id || now > self.expires {
            return Err("resetExpired");
        }
        if now < self.ready {
            return Err("resetTooEarly");
        }
        if payload["acknowledged"] != true {
            return Err("resetAcknowledgeRequired");
        }
        // Set BEFORE dispatch: cancellation drops the future, not the idempotency key.
        self.uncertain = true;
        Ok(json!({"redeem_request_id":self.redeem,"credit_id":self.credit}))
    }
}
const FAIL: &str = "usageRefreshFailed";
/// Seconds a failed reading is remembered.
const HOLD: i64 = 5;

/// Why a request gave no reply.
#[derive(Debug, PartialEq)]
struct Refusal {
    key: &'static str,
    /// The HTTP status; `None` when nobody knows whether the request arrived.
    status: Option<u16>,
    /// Seconds before asking again.
    hold: i64,
}
impl Refusal {
    const LOST: Self = Self {
        key: FAIL,
        status: None,
        hold: HOLD,
    };
    /// http-failure.js:74–83 and `retryAfterMs` of usage.js.
    fn read(status: u16, headers: &HeaderMap, body: &[u8], now_ms: i64) -> Self {
        let key = match Failure::http(status, headers, body, now_ms).kind {
            Kind::DeviceLimit => "deviceLimit",
            Kind::PurchaseLimit => "purchaseLimit",
            Kind::SignIn => "resetRenewLogin",
            Kind::AccessDenied => "accessDenied",
            Kind::Blocked => "resetBlocked",
            _ => FAIL,
        };
        let after = headers
            .get("retry-after")
            .filter(|_| status == 429)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .and_then(|value| {
                let seconds = value.parse::<f64>().ok().or_else(|| {
                    let at = chrono::DateTime::parse_from_rfc2822(value).ok()?;
                    Some((at.timestamp_millis() - now_ms) as f64 / 1000.)
                })?;
                (seconds >= 0.).then(|| seconds.min(300.).ceil() as i64)
            });
        Self {
            key,
            status: Some(status),
            hold: after.unwrap_or(HOLD),
        }
    }
    /// The text of a reset that did not happen.
    fn reset(&self) -> &'static str {
        if self.key == FAIL {
            "resetFailed"
        } else {
            self.key
        }
    }
    /// The text of a reading that failed. A network block says nothing here.
    fn usage(&self) -> &'static str {
        if self.key == "resetBlocked" {
            FAIL
        } else {
            self.key
        }
    }
}
async fn send(
    client: &reqwest::Client,
    a: &Access,
    path: &str,
    body: Option<Value>,
) -> Result<Value, Refusal> {
    let url = format!("https://chatgpt.com/backend-api/wham/{path}");
    let req = if let Some(b) = body {
        client.post(url).json(&b)
    } else {
        client.get(url)
    };
    let mut response = req
        .bearer_auth(&a.token)
        .header("chatgpt-account-id", &a.account_id)
        .header("accept", "application/json")
        .header("cache-control", "no-store")
        .header("user-agent", crate::provider::USER_AGENT)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| Refusal::LOST)?;
    let status = response.status();
    let limit = if status.is_success() { 2_097_152 } else { 8192 };
    let mut data = Vec::new();
    while let Ok(chunk) = response.chunk().await.map_err(|_| Refusal::LOST) {
        let Some(chunk) = chunk else { break };
        data.extend_from_slice(&chunk);
        if data.len() > limit {
            break;
        }
    }
    if !status.is_success() {
        let now = chrono::Utc::now().timestamp_millis();
        return Err(Refusal::read(
            status.as_u16(),
            response.headers(),
            &data,
            now,
        ));
    }
    serde_json::from_slice(&data).map_err(|_| Refusal::LOST)
}
#[derive(Default)]
struct Cache {
    owner: String,
    history: Option<forecast::History>,
    entries: HashMap<String, (i64, Result<Value, &'static str>)>,
}
#[derive(Default)]
pub struct Quota {
    slots: Mutex<HashMap<String, (i64, Result<Usage, &'static str>)>>,
    directory: Option<std::path::PathBuf>,
    cache: Mutex<Cache>,
    challenge: Mutex<Resets>,
}
impl Quota {
    pub(crate) fn at(root: &std::path::Path) -> Self {
        Self {
            directory: Some(root.join("codex-subscription/quota-forecast")),
            ..Self::default()
        }
    }
    pub(crate) async fn invalidate_usage(&self) {
        self.cache.lock().await.entries.remove("usage");
    }
    /// Another account, or none: drop what belongs to the last one. A removed
    /// account's readings go from the disk too, and a sign-out takes them all.
    pub(crate) async fn account_changed(&self, method: &str, removed: Option<&str>) {
        *self.challenge.lock().await = Resets::default();
        *self.cache.lock().await = Cache::default();
        if matches!(method, "logout" | "login/status") {
            self.slots.lock().await.clear();
        }
        let owner = match (method, removed) {
            ("logout", _) => None,
            ("account/remove", Some(id)) => Some(id),
            _ => return,
        };
        if let Some(dir) = &self.directory {
            let _ = forecast::History::clear(dir, owner).await;
        }
    }
    /// The readings behind the forecast, as client-storage.jsx shows them.
    async fn storage(&self, clear: bool) -> Result<Value, &'static str> {
        let Some(dir) = &self.directory else {
            return Err("storageFailed");
        };
        let mut cache = self.cache.lock().await;
        if clear {
            forecast::History::clear(dir, None)
                .await
                .map_err(|_| "storageFailed")?;
            cache.history = None;
            cache.entries.remove("usage");
        }
        forecast::History::storage(dir)
            .await
            .map_err(|_| "storageFailed")
    }
    // account-usage.js:58–87. Serialize snapshots; cap network concurrency and preserve vault order.
    async fn all(
        &self,
        accounts: &Accounts,
        client: &reqwest::Client,
        lang: &str,
        force: bool,
    ) -> Result<Value, &'static str> {
        use futures::{StreamExt, stream};
        let mut slots = self.slots.lock().await;
        let ids = accounts.slot_ids().await.map_err(|e| e.key())?;
        let now = chrono::Utc::now().timestamp();
        {
            // The account in use is read anyway; two readings could disagree.
            let cache = self.cache.lock().await;
            if let Some((until, Ok(usage))) = cache.entries.get("usage")
                && let Ok(usage) = serde_json::from_value(usage.clone())
            {
                slots.insert(cache.owner.clone(), (*until, Ok(usage)));
            }
        }
        slots.retain(|id, (until, result)| {
            ids.contains(id) && *until > now && (!force || result.is_err())
        });
        let missing = ids
            .iter()
            .filter(|id| !slots.contains_key(*id))
            .cloned()
            .collect::<Vec<_>>();
        let reads = stream::iter(missing)
            .map(|id| async move {
                let entry = match accounts.for_slot(Some(&id)).await {
                    Ok(access) => match send(client, &access, "usage", None).await {
                        Ok(raw) => match Usage::parse(&raw, now) {
                            Some(usage) => (now + usage.cadence(), Ok(usage)),
                            None => (now + HOLD, Err(FAIL)),
                        },
                        Err(refusal) => (now + refusal.hold, Err(refusal.usage())),
                    },
                    Err(e) => (now + HOLD, Err(e.key())),
                };
                (id, entry)
            })
            .buffered(4)
            .collect::<Vec<_>>()
            .await;
        if accounts.slot_ids().await.map_err(|e| e.key())? != ids {
            return Err("resetAccountChanged");
        }
        slots.extend(reads);
        let rows = ids
            .iter()
            .map(|id| match slots.get(id) {
                Some((_, Ok(u))) => {
                    let mut usage = json!(u);
                    for (row, w) in usage["windows"]
                        .as_array_mut()
                        .into_iter()
                        .flatten()
                        .zip(&u.windows)
                    {
                        row["label"] = json!(w.label(lang));
                        row["remaining"] = json!(100. - w.used);
                    }
                    json!({"id":id,"usage":usage})
                }
                Some((_, Err(key))) => json!({"id":id,"code":key,"error":text(lang,key)}),
                None => json!({"id":id,"code":FAIL,"error":text(lang,FAIL)}),
            })
            .collect::<Vec<_>>();
        Ok(json!({"accounts":rows}))
    }
    pub async fn rpc(
        &self,
        accounts: &Accounts,
        client: &reqwest::Client,
        method: &str,
        payload: &Value,
        lang: &str,
        prefs: Value,
    ) -> Result<Value, &'static str> {
        if method == "usage/accounts" {
            return self
                .all(accounts, client, lang, payload["force"] == true)
                .await;
        }
        if method.starts_with("storage/") {
            return self.storage(method == "storage/clear-forecast").await;
        }
        let a = accounts.active().await.map_err(|e| e.key())?;
        let now = || chrono::Utc::now().timestamp();
        if method.starts_with("reset-credit/") {
            let mut state = self.challenge.try_lock().map_err(|_| "resetInProgress")?;
            state.pending.retain(|_, c| now() <= c.expires);
            if method == "reset-credit/prepare" || method == "reset-credit/inspect" {
                let selected = state.selection(payload, &a.id)?;
                if let Some(c) = state.pending.get(&a.id).filter(|c| {
                    c.uncertain
                        || (method == "reset-credit/prepare"
                            && selected.is_none_or(|id| id == c.credit))
                }) {
                    return Ok(c.view());
                }
                let raw = send(client, &a, "rate-limit-reset-credits", None)
                    .await
                    .map_err(|refusal| refusal.reset())?;
                if accounts.selected_id().await.map_err(|e| e.key())?.as_ref() != Some(&a.id) {
                    return Err("resetAccountChanged");
                }
                if method == "reset-credit/inspect" {
                    return state.inspect(&raw, &a.id, now());
                }
                let c = Challenge::prepare(&raw, &a.id, now(), selected)?;
                let v = c.view();
                state.pending.insert(a.id.clone(), c);
                return Ok(v);
            }
            let pending = state.pending.get_mut(&a.id).ok_or("resetExpired")?;
            let uncertain = pending.uncertain;
            let body = pending.authorize(&a.id, payload, now())?;
            let result = send(client, &a, "rate-limit-reset-credits/consume", Some(body)).await;
            let key = match &result {
                Ok(v) => match v["code"].as_str() {
                    Some("reset") => "resetSuccess",
                    Some("already_redeemed") => "resetAlready",
                    Some("nothing_to_reset") => "resetNothing",
                    Some("no_credit") => "resetNoCredit",
                    _ => return Err("resetUncertain"),
                },
                // The service answered no, so nothing was spent by this request. An
                // earlier one whose result is unknown may still be asked about.
                Err(refusal) if refusal.status.is_some_and(|status| status < 500) => {
                    if !(uncertain && matches!(refusal.status, Some(401 | 403))) {
                        state.pending.remove(&a.id);
                    }
                    return Err(refusal.reset());
                }
                Err(_) => return Err("resetUncertain"),
            };
            state.pending.remove(&a.id);
            self.slots.lock().await.remove(&a.id);
            let mut cache = self.cache.lock().await;
            cache.entries.clear();
            cache.history = None;
            if let Some(dir) = &self.directory {
                let _ = forecast::History::clear(dir, Some(&a.id)).await;
            }
            return Ok(json!({"message":text(lang,key)}));
        }
        let mut cache = self.cache.lock().await;
        if cache.owner != a.id {
            *cache = Cache {
                owner: a.id.clone(),
                ..Default::default()
            };
        }
        let at = now();
        if let Some((_, result)) = cache
            .entries
            .get(method)
            .filter(|(until, r)| *until > at && (payload["force"] != true || r.is_err()))
        {
            return result.clone();
        }
        let (path, mut ttl) = match method {
            "usage/history" => ("usage/plan_limit_history?days=7", 300),
            "usage/profile" => ("profiles/me", 1800),
            _ => ("usage", 60),
        };
        let res = send(client, &a, path, None).await;
        if accounts.selected_id().await.map_err(|e| e.key())?.as_ref() != Some(&a.id) {
            return Err("resetAccountChanged");
        }
        let reading = method == "usage";
        let out = match res {
            // The account has no such report, which is an answer.
            Err(refusal)
                if !reading
                    && matches!(refusal.status, Some(403 | 404))
                    && matches!(refusal.key, FAIL | "accessDenied") =>
            {
                Ok(json!({"available":false}))
            }
            Err(refusal) => {
                ttl = if reading { refusal.hold } else { 30 };
                Err(refusal.usage())
            }
            Ok(raw) if !reading => match report(&raw, method == "usage/history") {
                Some(mut v) => {
                    if method == "usage/profile" {
                        grid(&mut v, lang);
                    }
                    Ok(v)
                }
                None => {
                    ttl = 30;
                    Err(FAIL)
                }
            },
            Ok(raw) => match Usage::parse(&raw, at) {
                Some(usage) => {
                    ttl = usage.cadence();
                    let out = self
                        .present(&usage, &mut cache, &a.id, lang, &prefs, at)
                        .await;
                    if accounts.selected_id().await.map_err(|e| e.key())?.as_ref() != Some(&a.id) {
                        return Err("resetAccountChanged");
                    }
                    Ok(out)
                }
                None => {
                    ttl = HOLD;
                    Err(FAIL)
                }
            },
        };
        cache.entries.insert(method.into(), (at + ttl, out.clone()));
        out
    }
}

impl Quota {
    /// A reading as the client shows it, with each window's alert and forecast.
    async fn present(
        &self,
        usage: &Usage,
        cache: &mut Cache,
        owner: &str,
        lang: &str,
        prefs: &Value,
        at: i64,
    ) -> Value {
        let mut out = json!(usage);
        // The client looks again as soon as any pool runs low.
        let pools = usage.windows.iter().filter(|w| w.pool != "chatpass");
        out["cadence"] = json!(cadence(pools));
        let threshold = |key: &str| prefs[key].as_f64().unwrap_or(20.);
        let mode = prefs["quotaAlerts"].as_str().unwrap_or("important");
        for (item, w) in out["windows"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .zip(&usage.windows)
        {
            item["label"] = json!(w.label(lang));
            item["remaining"] = json!(100. - w.used);
            item["warning"] = json!(w.alerts(
                at,
                mode,
                threshold("quotaShortThreshold"),
                threshold("quotaLongThreshold"),
            ));
        }
        let Some(dir) = &self.directory else {
            return out;
        };
        if prefs["quickQuotaMode"] != "forecast" {
            // Readings are kept for the forecast alone.
            cache.history = None;
            let _ = forecast::History::clear(dir, None).await;
            return out;
        }
        let mut history = match cache.history.take() {
            Some(history) => history,
            None => forecast::History::load(dir, owner, at)
                .await
                .unwrap_or_default(),
        };
        let windows = usage.windows.clone();
        // Simulating a week takes long enough to keep off the async threads.
        let Ok((history, forecasts)) = tokio::task::spawn_blocking(move || {
            let forecasts: Vec<Value> = windows
                .iter()
                .map(|w| match w.pool.as_str() {
                    "chatpass" => Value::Null,
                    _ => history.observe(w, at),
                })
                .collect();
            (history, forecasts)
        })
        .await
        else {
            return out;
        };
        for (item, forecast) in out["windows"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .zip(forecasts)
        {
            item["forecast"] = forecast;
        }
        // A failed write costs only what a restart would have restored.
        let _ = history.save(dir, owner).await;
        cache.history = Some(history);
        out
    }
}

#[cfg(test)]
mod tests_flow {
    use super::*;
    #[test]
    fn profile_and_history_drop_invalid_fields_and_empty_boundaries() {
        let stats=report(&json!({"stats":{"most_used_reasoning_effort":"high","most_used_reasoning_effort_percentage":50.26,"fast_mode_usage_percentage":101,"longest_streak_days":8}}),false).unwrap();
        assert_eq!(stats["mostUsedReasoningEffortPercent"], 50.3);
        assert!(stats["fastModePercent"].is_null());
        assert_eq!(stats["longestStreakDays"], 8);
        let mut p = json!({"starts_at":"2026-01-01T00:00:00Z","ends_at":"2026-01-02T00:00:00Z"});
        let empty = p.clone();
        p["breakdowns"] = json!([{"dimension":"surface","rows":[{"key":"cli","basis_points":13},{"key":"web","basis_points":500}]}]);
        let r = report(&json!({"periods":[empty,p]}), true).unwrap();
        assert_eq!(r["periods"].as_array().unwrap().len(), 1);
        assert_eq!(r["periods"][0]["breakdowns"]["surface"][0]["key"], "web");
    }
    #[test]
    fn credit_choice_is_opaque_and_scoped() {
        let raw = json!({"available_count":2,"credits":[{"status":"available","id":"private-x"},{"status":"available","id":"private-y","expires_at":1234}]});
        let mut state = Resets::default();
        let list = state.inspect(&raw, "a", 10).unwrap();
        assert!(!list.to_string().contains("private-"));
        assert_eq!(list["credits"][0]["expiresAt"], 1234);
        let p = json!({"creditRef":list["credits"][1]["ref"]});
        assert!(state.selection(&p, "b").is_err());
        let selected = state.selection(&p, "a").unwrap();
        let c = Challenge::prepare(&raw, "a", 10, selected).unwrap();
        assert_eq!(c.credit, "private-x");
        assert!(!c.view().to_string().contains("private-x"));
        let refused = |raw: &Value, id| Challenge::prepare(raw, "a", 1230, id).err();
        assert_eq!(refused(&raw, Some("private-y")), Some("resetExpired"));
        assert_eq!(refused(&raw, Some("gone")), Some("resetExpired"));
        assert_eq!(
            refused(&json!({"available_count":0,"credits":[]}), None),
            Some("resetNoCredit")
        );
        assert_eq!(
            refused(&json!({"available_count":1}), None),
            Some("resetFailed")
        );
    }
    #[test]
    fn confirm_once_and_recheck_same_redemption() {
        let mut c=Challenge::prepare(&json!({"available_count":2,"credits":[{"status":"available","id":"late"},{"status":"available","id":"soon","expires_at":50}]}),"a",10,None).unwrap();
        let p = json!({"challengeId":c.id,"acknowledged":true});
        assert_eq!(c.authorize("a", &p, 14), Err("resetTooEarly"));
        assert_eq!(c.authorize("b", &p, 16), Err("resetAccountChanged"));
        assert_eq!(
            c.authorize("a", &json!({"challengeId":c.id}), 16),
            Err("resetAcknowledgeRequired")
        );
        let body = c.authorize("a", &p, 16).unwrap();
        assert!(c.uncertain);
        assert_eq!(body["credit_id"], "soon");
        assert_eq!(c.authorize("a", &p, 30).unwrap(), body);
        assert_eq!(c.authorize("a", &p, 53), Err("resetExpired"));
        assert!(!c.view().to_string().contains(&c.redeem));
        let lock = Mutex::new(Some(c));
        let mut guard = lock.try_lock().unwrap();
        assert!(lock.try_lock().is_err());
        *guard = None;
        drop(guard);
        assert!(lock.try_lock().unwrap().is_none());
    }
    #[test]
    fn refusals_say_what_the_user_can_do() {
        let read = |status: u16, headers: &[(&'static str, &'static str)], body: &str| {
            let mut map = HeaderMap::new();
            for (name, value) in headers {
                map.insert(*name, reqwest::header::HeaderValue::from_static(value));
            }
            Refusal::read(status, &map, body.as_bytes(), 1_000_000)
        };
        assert_eq!(read(401, &[], "").usage(), "resetRenewLogin");
        assert_eq!(read(403, &[], "{}").usage(), "accessDenied");
        let limit = read(403, &[], r#"{"detail":"Device limit reached."}"#);
        assert_eq!(
            (limit.usage(), limit.reset()),
            ("deviceLimit", "deviceLimit")
        );
        let blocked = read(403, &[("cf-mitigated", "challenge")], "");
        assert_eq!((blocked.usage(), blocked.reset()), (FAIL, "resetBlocked"));
        assert_eq!(read(409, &[], "{}").reset(), "resetFailed");
        for (after, hold) in [("0", 0), ("7", 7), ("9000", 300), ("soon", HOLD)] {
            let mut map = HeaderMap::new();
            map.insert("retry-after", after.parse().unwrap());
            assert_eq!(Refusal::read(429, &map, b"", 0).hold, hold, "{after}");
            assert_eq!(Refusal::read(503, &map, b"", 0).hold, HOLD);
        }
        let dated = read(429, &[("retry-after", "Thu, 01 Jan 1970 00:17:10 GMT")], "");
        assert_eq!(dated.hold, 30);
    }
    // tests/credit-expiry.test.mjs and the credit cases of tests/usage.test.mjs.
    #[test]
    fn credits_resets_and_the_spending_cap() {
        let parse = |raw: Value| Usage::parse(&raw, 1_790_000_000);
        let credits = |plan: &str, balance: &str, end: Value| {
            let raw = json!({"plan_type":plan,"credits":{"has_credits":true,"unlimited":false,"balance":balance,"expires_at":end}});
            let credits = parse(raw).unwrap().credits.unwrap();
            (credits.expires_at, credits.estimated)
        };
        let none = Value::Null;
        assert_eq!(
            credits("pro", "62500", none.clone()),
            (Some(1_798_718_400), true)
        );
        assert_eq!(
            credits("pro", "68750", none.clone()),
            (Some(1_798_718_400), true)
        );
        assert_eq!(credits("pro", "68751", none.clone()), (None, false));
        assert_eq!(credits("plus", "62500", none), (None, false));
        assert_eq!(
            credits("pro", "5", json!(1_800_000_000)),
            (Some(1_800_000_000), false)
        );
        assert_eq!(
            credits("pro", "62500", json!(5)),
            (Some(1_798_718_400), true)
        );
        let raw = json!({"credits":{"has_credits":false,"unlimited":false},
            "spend_control":{"reached":true,"individual_limit":{"limit":"100.5","used":"20","remaining_percent":80,"reset_at":1_790_000_500}},
            "rate_limit_reset_credits":{"available_count":2,"credits":[{"status":"used"},{"status":"AVAILABLE","title":" Full reset ","expires_at":"2026-12-31T12:00:00Z"}]}});
        let usage = parse(raw).unwrap();
        assert!(usage.credits.is_none() && usage.spend_reached && usage.blocked);
        assert_eq!(usage.spend_limit.unwrap().limit, "100.5");
        let name = Some("Full reset".to_owned());
        assert_eq!(
            usage.resets,
            [Reset {
                name,
                expires_at: Some(1_798_718_400)
            }]
        );
        assert!(parse(json!({"credits":{"has_credits":true}})).is_none());
        assert!(
            parse(json!({"credits":{"has_credits":true,"unlimited":false,"balance":"1e5"}}))
                .is_none()
        );
    }
    #[test]
    fn limited_reports() {
        let stats=report(&json!({"name":"private","stats":{"daily_usage_buckets":[{"start_date":"2026-01-03","tokens":8},{"tokens":0}]}}),false).unwrap();
        assert_eq!(stats["days"].as_array().unwrap().len(), 1);
        assert!(stats.get("name").is_none());
        let history=report(&json!({"periods":[{"starts_at":"2026-01-01T00:00:00Z","ends_at":"2026-01-02T00:00:00Z","used_basis_points":123}]}),true).unwrap();
        assert_eq!(history["periods"][0]["usedPercent"], 1.23);
    }
}
