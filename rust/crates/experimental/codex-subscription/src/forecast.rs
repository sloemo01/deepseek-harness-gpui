//! quota-forecast.js, quota-rate-interval.js and quota-forecast-store.js.
//! Store only opaque meter keys, timestamps and percentages, never raw usage payloads.
#[path = "outlook.rs"]
mod outlook;
use super::Window;
use outlook::{Reading, Risk, outlook};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
};
const LIMIT: usize = 256 * 1024;
const DAY: i64 = 86400;
/// How far back a reading still tells the current pace.
const RECENT: i64 = 7200;
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Point(i64, f64, bool);
#[derive(Default, Serialize, Deserialize)]
struct Record {
    reset: Option<i64>,
    epoch: i64,
    points: Vec<Point>,
    #[serde(default)]
    risk: Risk,
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct History(BTreeMap<String, Record>);
fn key(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn path(dir: &Path, owner: &str) -> PathBuf {
    dir.join(format!("{}.json", key(owner)))
}
/// The saved histories and their sizes. Other files are not ours to count.
async fn files(dir: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    let mut entries = match fs::read_dir(dir).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut found = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let info = entry.metadata().await?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if info.is_file()
            && name
                .strip_suffix(".json")
                .is_some_and(|id| id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
        {
            found.push((entry.path(), info.len()));
        }
    }
    Ok(found)
}
impl History {
    pub async fn load(dir: &Path, owner: &str, now: i64) -> Option<Self> {
        let file = path(dir, owner);
        if !fs::symlink_metadata(&file).await.ok()?.is_file() {
            return None;
        }
        let mut bytes = vec![];
        fs::File::open(file)
            .await
            .ok()?
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .ok()?;
        if bytes.len() > LIMIT {
            return None;
        }
        let mut history: Self = serde_json::from_slice(&bytes).ok()?;
        if history.0.len() > 128 {
            return None;
        }
        for (k, r) in &mut history.0 {
            if k.len() != 64
                || !k.bytes().all(|c| c.is_ascii_hexdigit())
                || r.points.len() > 280
                || r.epoch < 0
                || r.epoch > now
                || r.points.windows(2).any(|s| s[0].0 >= s[1].0)
                || r.points
                    .iter()
                    .any(|p| p.0 < 0 || p.0 > now || !(0.0..=100.0).contains(&p.1))
            {
                return None;
            }
            r.points.retain(|p| p.0 >= now - 30 * DAY);
        }
        history.0.retain(|_, r| !r.points.is_empty());
        Some(history)
    }
    /// Forget one account's readings, or everyone's.
    pub async fn clear(dir: &Path, owner: Option<&str>) -> io::Result<()> {
        let gone = |result: io::Result<()>| match result {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
        if let Some(owner) = owner {
            return gone(fs::remove_file(path(dir, owner)).await);
        }
        for (file, _) in files(dir).await? {
            gone(fs::remove_file(file).await)?;
        }
        Ok(())
    }
    /// What the readings take on disk.
    pub async fn storage(dir: &Path) -> io::Result<Value> {
        let bytes: u64 = files(dir).await?.iter().map(|(_, bytes)| bytes).sum();
        Ok(json!({"bytes":bytes,"limit":LIMIT}))
    }
    pub async fn save(&self, dir: &Path, owner: &str) -> io::Result<()> {
        let data = serde_json::to_vec(self)?;
        if data.len() > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut mkdir = fs::DirBuilder::new();
        #[cfg(unix)]
        mkdir.mode(0o700);
        mkdir.recursive(true).create(dir).await?;
        if !fs::symlink_metadata(dir).await?.is_dir() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let tmp = dir.join(format!("{}.tmp", super::codex_handle()));
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        opts.mode(0o600);
        let mut f = opts.create_new(true).write(true).open(&tmp).await?;
        let result = async {
            f.write_all(&data).await?;
            f.sync_all().await?;
            drop(f);
            fs::rename(&tmp, path(dir, owner)).await
        }
        .await;
        if result.is_err() {
            let _ = fs::remove_file(tmp).await;
        }
        result
    }
    /// Keep this reading and say how long the window's quota lasts.
    pub fn observe(&mut self, w: &Window, now: i64) -> Value {
        self.0
            .retain(|_, r| r.points.last().is_some_and(|p| p.0 >= now - 30 * DAY));
        let id = key(&format!("{}:{}", w.pool, w.seconds));
        if self.0.len() >= 128 && !self.0.contains_key(&id) {
            return json!({"status":"calibrating"});
        }
        let record = self.0.entry(id).or_default();
        record.add(w, now);
        record.estimate(w, now)
    }
}
impl Record {
    fn add(&mut self, w: &Window, now: i64) {
        let last = self.points.last();
        if last.is_some_and(|p| now <= p.0) {
            return;
        }
        let reset = last.is_some_and(|p| p.1 - w.used >= 2. || !self.same_cycle(w));
        if reset || last.is_none() {
            self.epoch = now;
            self.risk = Risk::default();
        }
        self.reset = w.reset;
        self.points.push(Point(now, w.used, reset));
        let mut older = BTreeMap::new();
        let mut recent = vec![];
        for p in self.points.drain(..) {
            let age = now - p.0;
            if age > 30 * DAY {
                continue;
            }
            if age <= RECENT {
                recent.push(p);
                continue;
            }
            let width = if age <= 7 * DAY { 7200 } else { 28800 };
            let bucket = (width, p.0 / width);
            if p.2 || !older.contains_key(&bucket) {
                older.insert(bucket, p);
            }
        }
        self.points.extend(older.into_values());
        self.points.sort_by_key(|p| p.0);
        self.points
            .extend_from_slice(&recent[recent.len().saturating_sub(104)..]);
    }
    fn same_cycle(&self, w: &Window) -> bool {
        match (self.reset, w.reset) {
            (Some(a), Some(b)) => a.abs_diff(b) <= 300,
            (a, b) => a == b,
        }
    }
    /// The short estimate and, for a long window, the outlook for its whole
    /// cycle beside it: quiet hours must not hide that the week runs short.
    fn estimate(&mut self, w: &Window, now: i64) -> Value {
        if !self.same_cycle(w) {
            return json!({"status":"calibrating"});
        }
        let start = self.points.partition_point(|p| p.0 < self.epoch);
        let readings: Vec<Reading> = self
            .points
            .iter()
            .filter(|p| p.0 <= now)
            .map(|p| Reading {
                at: p.0,
                left: 100. - p.1,
            })
            .collect();
        let history = &readings[start.min(readings.len())..];
        let mut forecast = self.short(history, w, now);
        if forecast["reason"] != "stale"
            && let (Some(newest), Some(reset)) = (history.last(), self.reset)
            && let Some(outlook) = outlook(history, &readings, reset, w.seconds)
        {
            forecast["risk"] = json!(self.risk.update(&outlook, newest.at));
            forecast["exhaustion"] = outlook;
        }
        forecast
    }
    // estimateShortHorizon, quota-forecast.js:118–203.
    fn short(&self, history: &[Reading], w: &Window, now: i64) -> Value {
        let calibrating = |reason: Option<&str>| json!({"status":"calibrating","reason":reason});
        let Some(newest) = history.last() else {
            return calibrating(None);
        };
        if now - newest.at > 20 * 60 || w.reset.is_some_and(|reset| reset <= now) {
            return calibrating(Some("stale"));
        }
        let left = newest.left;
        let mut samples = &history[history.partition_point(|s| s.at < newest.at - RECENT)..];
        // A long silence says nothing about use, so start after the last one.
        if let Some(gap) = samples
            .windows(2)
            .rposition(|pair| pair[1].at - pair[0].at > 5400)
        {
            samples = &samples[gap + 1..];
        }
        let flat = samples
            .iter()
            .rposition(|sample| sample.left != left)
            .map_or(samples, |at| &samples[at + 1..]);
        if flat.len() >= 2 && newest.at - flat[0].at >= 1800 {
            return json!({"status":"flat","observedSpan":newest.at - flat[0].at});
        }
        if samples.len() < 2 {
            return self.long(history, w).unwrap_or_else(|| calibrating(None));
        }
        let mut range = Range::of(samples);
        let mut changed = false;
        while range.contradicted() && samples.len() > 3 {
            samples = &samples[1..];
            range = Range::of(samples);
            changed = true;
        }
        let span = newest.at - samples[0].at;
        let consumed = samples[0].left - left;
        let drops = samples
            .windows(2)
            .filter(|pair| pair[1].left < pair[0].left)
            .count();
        // After a change the new pace must show itself before it is continued.
        let burst = changed && drops >= 2 && flat.len() == 1 && consumed >= 4. && range.min > 1e-9;
        let unsettled = changed
            && (samples.len() < 4
                || span < 20 * 60
                || samples.iter().all(|s| s.left.fract() == 0.) && range.steady != Some(true));
        if range.contradicted() || unsettled && !burst {
            return calibrating(Some("changing-pace"));
        }
        // Rounding may allow no use at all even after several drops. Then only a
        // rough figure is honest, and a single drop is not even that.
        if !burst
            && span >= 300
            && samples.len() >= 3
            && (changed || range.min <= 1e-9)
            && (drops >= 2 || consumed >= 2.)
            && consumed >= 1.
        {
            return json!({"status":"ready","provisional":true,"survivesReset":"unknown",
                "runwaySeconds":left / consumed * span as f64});
        }
        if span < 60 || range.min <= 1e-9 {
            return self
                .long(history, w)
                .unwrap_or_else(|| calibrating(Some("resolution")));
        }
        let seconds = |left: f64, pace: f64| left / pace * 60.;
        let least = seconds((left - 1.).max(0.), range.max);
        let most = seconds((left + 1.).min(100.), range.min);
        let survives = match w.reset.map(|reset| (reset - newest.at) as f64) {
            Some(reset) if !burst && least >= reset => "yes",
            Some(reset) if !burst && most < reset => "no",
            _ => "unknown",
        };
        json!({"status":"ready","survivesReset":survives,
            "runwaySeconds":seconds(left, (range.min + range.max) / 2.),
            "runwayMinSeconds":least,"runwayMaxSeconds":most})
    }
    /// The average of a whole long cycle, for lack of a recent pace.
    fn long(&self, history: &[Reading], w: &Window) -> Option<Value> {
        let (first, last) = (history.first()?, history.last()?);
        let span = last.at - first.at;
        let used = first.left - last.left;
        if w.seconds < DAY
            || span < 21600
            || used < 3.
            || !history
                .iter()
                .any(|s| s.left != first.left && s.left != last.left)
        {
            return None;
        }
        let mut rate = used / span as f64;
        if let Some(prior) = self.validated_rate(w.seconds) {
            rate = (rate + prior) / 2.;
        }
        Some(
            json!({"status":"ready","provisional":true,"survivesReset":"unknown",
            "runwaySeconds":last.left / rate}),
        )
    }
    fn validated_rate(&self, seconds: i64) -> Option<f64> {
        let mut cycles: Vec<Vec<Point>> = vec![];
        for &p in self.points.iter().take_while(|p| p.0 < self.epoch) {
            if p.2 {
                cycles.push(vec![]);
            }
            if let Some(c) = cycles.last_mut() {
                c.push(p);
            }
        }
        let (mut sum, mut count, mut direct, mut blended, mut comparisons) = (0., 0, 0., 0., 0);
        for c in cycles.into_iter().filter(|c| c.len() >= 4) {
            let first = c[0];
            let end = c[c.len() - 1];
            let span = (end.0 - first.0) as f64;
            if span < seconds as f64 * 0.75 {
                continue;
            }
            if count >= 2 {
                for p in &c[1..c.len() - 1] {
                    let horizon = end.0 - p.0;
                    if horizon < 21600 {
                        continue;
                    }
                    let rate = ((p.1 - first.1) / (p.0 - first.0) as f64).max(0.);
                    let loss = |r: f64| {
                        (((r * horizon as f64).min(100. - p.1) - (end.1 - p.1)).abs() - 1.).max(0.)
                    };
                    direct += loss(rate);
                    blended += loss((rate + sum / count as f64) / 2.);
                    comparisons += 1;
                }
            }
            sum += ((end.1 - first.1) / span).max(0.);
            count += 1;
        }
        (comparisons >= 4 && blended < direct && sum > 0.).then(|| sum / count as f64)
    }
}
/// The constant paces, in points a minute, that fit every pair of readings.
/// How the service rounds is unknown, so each may be a point off either way.
#[derive(Clone, Copy)]
struct Range {
    min: f64,
    max: f64,
    /// Whether the readings also fit one fixed way of rounding, when enough of
    /// them are whole numbers to tell.
    steady: Option<bool>,
}
impl Range {
    fn of(samples: &[Reading]) -> Self {
        let mut range = Self {
            min: 0.,
            max: f64::INFINITY,
            steady: None,
        };
        // Fixed rounding cancels out between two readings; their report may lag.
        let mut shared = range;
        const LAG: f64 = 2.;
        for (i, a) in samples.iter().enumerate() {
            for b in &samples[i + 1..] {
                let minutes = (b.at - a.at) as f64 / 60.;
                if minutes <= 0. {
                    continue;
                }
                let (from, to) = (100. - a.left, 100. - b.left);
                range.min = range
                    .min
                    .max(((to - 1.).max(0.) - (from + 1.).min(100.)) / minutes);
                range.max = range
                    .max
                    .min(((to + 1.).min(100.) - (from - 1.).max(0.)) / minutes);
                shared.min = shared.min.max((to - from - 1.) / (minutes + LAG));
                if minutes > LAG {
                    shared.max = shared.max.min((to - from + 1.) / (minutes - LAG));
                }
            }
        }
        if !range.feasible() || !Self::whole(samples) {
            return range;
        }
        range.steady = Some(shared.feasible());
        if shared.feasible() && shared.min > 0. && shared.max - shared.min < range.max - range.min {
            (range.min, range.max) = (shared.min, shared.max);
        }
        range
    }
    /// Enough whole-number readings, falling at least three times.
    fn whole(samples: &[Reading]) -> bool {
        samples.len() >= 4
            && samples[samples.len() - 1].at - samples[0].at >= 20 * 60
            && samples
                .iter()
                .all(|s| s.left.fract() == 0. && s.left > 0. && s.left < 100.)
            && samples
                .windows(2)
                .all(|pair| pair[1].left <= pair[0].left && pair[1].at > pair[0].at)
            && samples
                .windows(2)
                .filter(|pair| pair[1].left < pair[0].left)
                .count()
                >= 3
    }
    fn feasible(&self) -> bool {
        self.min <= self.max + 1e-10
    }
    /// A range pinched to one pace comes from rounding, not from knowing it.
    fn contradicted(&self) -> bool {
        !self.feasible()
            || self.steady == Some(false)
            || self.min > 1e-9 && self.max - self.min <= 1e-9
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn window(used: f64, reset: i64) -> Window {
        Window {
            pool: "codex".into(),
            name: None,
            seconds: 604_800,
            used,
            reset: Some(reset),
        }
    }
    /// One weekly window read at these minutes with this much left.
    fn trace(points: &[(i64, f64)]) -> Value {
        const START: i64 = 1_900_000_000;
        let mut history = History::default();
        let mut result = Value::Null;
        for (minute, left) in points {
            let w = window(100. - left, START + 900 * 60);
            result = history.observe(&w, START + minute * 60);
        }
        result
    }
    fn status(value: &Value) -> &str {
        value["status"].as_str().unwrap_or_default()
    }

    // The cases of tests/quota-forecast.test.mjs.
    #[test]
    fn one_rounded_step_is_no_countdown() {
        let result = trace(&[(0, 80.), (2, 79.)]);
        assert_eq!(result["reason"], "resolution");
        assert!(result["runwaySeconds"].is_null());
    }
    #[test]
    fn a_faster_pace_recalibrates_then_gives_a_range() {
        let points = |end: i64| -> Vec<(i64, f64)> {
            (0..=end / 3)
                .map(|i| {
                    let minute = (i * 3) as f64;
                    let used = 20. + 0.04 * minute.min(60.) + 0.32 * (minute - 60.).max(0.);
                    (i * 3, 100. - used.round())
                })
                .collect()
        };
        for minute in [66, 69] {
            assert_eq!(
                trace(&points(minute))["reason"],
                "changing-pace",
                "{minute}"
            );
        }
        for minute in [72, 75, 90, 120] {
            let result = trace(&points(minute));
            assert_eq!(status(&result), "ready", "{minute}");
            assert_eq!(result["survivesReset"], "unknown");
            assert!(result["runwayMaxSeconds"].as_f64() > result["runwayMinSeconds"].as_f64());
        }
        let settled = trace(&points(210));
        assert_eq!(status(&settled), "ready");
        assert!(settled["provisional"].is_null());
    }
    #[test]
    fn use_that_stopped_gives_no_countdown() {
        for end in [75, 90, 120] {
            let points: Vec<_> = (0..=end / 3)
                .map(|i| {
                    (
                        i * 3,
                        100. - (20. + 0.17 * ((i * 3) as f64).min(60.)).floor(),
                    )
                })
                .collect();
            let wanted = if end == 75 { "calibrating" } else { "flat" };
            assert_eq!(status(&trace(&points)), wanted, "{end}");
        }
        let halted = [
            (0, 80.),
            (15, 78.),
            (30, 75.),
            (45, 73.),
            (60, 70.),
            (75, 70.),
        ];
        assert_eq!(status(&trace(&halted)), "calibrating");
    }
    #[test]
    fn small_steady_drops_are_only_roughly_timed() {
        let result = trace(&[(0, 42.), (19, 41.), (38, 40.)]);
        assert_eq!(result["provisional"], true);
        assert!(result["runwayMaxSeconds"].is_null());
        assert_eq!(result["runwaySeconds"], json!(40. / 2. * 38. * 60.));
    }
    #[test]
    fn a_burst_after_quiet_readings_is_told_apart() {
        let points = [
            (0, 82.),
            (5, 82.),
            (10, 81.),
            (25, 81.),
            (40, 81.),
            (60, 81.),
            (65, 78.),
            (70, 76.),
            (130, 76.),
        ];
        let found: Vec<_> = (1..=points.len())
            .map(|end| status(&trace(&points[..end])).to_owned())
            .collect();
        let wanted =
            "calibrating calibrating calibrating calibrating flat flat calibrating ready flat";
        assert_eq!(found.join(" "), wanted);
    }
    #[tokio::test]
    async fn account_bound_history_survives_reload() -> io::Result<()> {
        let dir = std::env::temp_dir().join(super::super::codex_handle());
        let mut h = History::default();
        for i in 0..2 {
            let result = h.observe(&window(i as f64 * 5., 604_800), i * 10_800);
            assert_eq!(status(&result), "calibrating");
        }
        h.save(&dir, "a").await?;
        assert!(History::load(&dir, "b", 21600).await.is_none());
        let mut loaded = History::load(&dir, "a", 21600)
            .await
            .ok_or(io::ErrorKind::InvalidData)?;
        let result = loaded.observe(&window(10., 604_800), 21600);
        assert_eq!(result["runwaySeconds"].as_f64().unwrap().round(), 194_400.);
        assert_eq!(result["exhaustion"]["status"], "ready");
        loaded.save(&dir, "b").await?;
        let restored = History::load(&dir, "b", 21600).await;
        assert!(restored.is_some_and(|h| h.0.values().all(|r| r.risk.band.is_some())));
        // Less used than before: a new cycle, which knows nothing yet.
        let result = loaded.observe(&window(1., 604_800), 22000);
        assert_eq!(status(&result), "calibrating");
        assert!(loaded.0.values().all(|r| r.risk.band.is_none()));

        assert!(History::storage(&dir).await?["bytes"].as_u64() > Some(0));
        History::clear(&dir, Some("a")).await?;
        History::clear(&dir, Some("a")).await?;
        assert!(History::load(&dir, "b", 21600).await.is_some());
        History::clear(&dir, None).await?;
        assert_eq!(History::storage(&dir).await?["bytes"], 0);
        fs::remove_dir(dir).await
    }
    #[test]
    fn history_remains_bounded() {
        let mut h = History::default();
        let mut w = window(1., 0);
        w.reset = None;
        for i in 0..900 {
            h.observe(&w, i * 3600);
        }
        assert!(
            h.0.values()
                .all(|r| r.points.len() <= 280 && r.points[0].0 >= 179 * 3600)
        );
    }
}
