//! quota-exhaustion.js: how likely a long window runs out before its reset, and
//! when. Units are percentage points, hours and seconds.
//!
//! Every draw comes from one seeded generator in the plugin's order, so the same
//! readings give the plugin's numbers.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const HOUR: f64 = 3600.;
const DAY: f64 = 24. * HOUR;
const PARTICLES: usize = 3000;
const BATCHES: usize = 4;

/// One reading: when, and how much was left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reading {
    pub at: i64,
    pub left: f64,
}

fn normal_cdf(z: f64) -> f64 {
    let t = 1. / (1. + 0.2316419 * z.abs());
    let d = 0.3989422804014327 * (-z * z / 2.).exp();
    let p = d
        * t
        * (0.319381530
            + t * (-0.356563782 + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
    if z >= 0. { 1. - p } else { p }
}

/// Acklam's inverse of the normal distribution.
fn normal_inv(p: f64) -> f64 {
    const A: [f64; 6] = [
        -39.69683028665376,
        220.9460984245205,
        -275.9285104469687,
        138.357_751_867_269,
        -30.66479806614716,
        2.506628277459239,
    ];
    const B: [f64; 5] = [
        -54.47609879822406,
        161.5858368580409,
        -155.6989798598866,
        66.80131188771972,
        -13.28068155288572,
    ];
    const C: [f64; 6] = [
        -0.007784894002430293,
        -0.3223964580411365,
        -2.400758277161838,
        -2.549732539343734,
        4.374664141464968,
        2.938163982698783,
    ];
    const D: [f64; 4] = [
        0.007784695709041462,
        0.3224671290700398,
        2.445134137142996,
        3.754408661907416,
    ];
    let poly = |terms: &[f64], x: f64| terms.iter().fold(0., |sum, term| sum * x + term);
    if p.is_nan() {
        0.
    } else if p <= 0. {
        f64::NEG_INFINITY
    } else if p >= 1. {
        f64::INFINITY
    } else if p < 0.02425 {
        let q = (-2. * p.ln()).sqrt();
        poly(&C, q) / (poly(&D, q) * q + 1.)
    } else if p > 1. - 0.02425 {
        -normal_inv(1. - p)
    } else {
        let q = p - 0.5;
        let r = q * q;
        poly(&A, r) * q / (poly(&B, r) * r + 1.)
    }
}

/// mulberry32.
struct Random {
    state: u32,
    spare: Option<f64>,
}
impl Random {
    fn uniform(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6D2B_79F5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.
    }
    fn normal(&mut self) -> f64 {
        if let Some(spare) = self.spare.take() {
            return spare;
        }
        loop {
            let u = self.uniform() * 2. - 1.;
            let v = self.uniform() * 2. - 1.;
            let r = u * u + v * v;
            if r < 1. && r != 0. {
                let f = (-2. * r.ln() / r).sqrt();
                self.spare = Some(v * f);
                return u * f;
            }
        }
    }
}

/// A run of equal readings says no more than its first and last one.
fn compress(samples: &[Reading]) -> Vec<Reading> {
    (0..samples.len())
        .filter(|&i| {
            let same = |j: usize| samples.get(j).is_some_and(|s| s.left == samples[i].left);
            i == 0 || !same(i - 1) || !same(i + 1)
        })
        .map(|i| samples[i])
        .collect()
}

/// The closed form: run-out chance and the hours to its 10, 50 and 90 % points.
fn baseline(consumed: f64, elapsed: f64, remaining: f64, horizon: f64) -> Option<(f64, [f64; 3])> {
    if !(consumed > 0. && elapsed > 0. && horizon > 0. && remaining > 0.) {
        return None;
    }
    let pace = consumed / elapsed;
    let sd = DAY_SD * (24. / elapsed + 24. / horizon).sqrt();
    let probability = normal_cdf((pace / (remaining / horizon)).ln() / sd);
    let hours = |q: f64| remaining / (pace * (sd * normal_inv(1. - probability * q)).exp());
    Some((probability, [hours(0.1), hours(0.5), hours(0.9)]))
}

/// The pace of a finished cycle while quota was still available, as a logarithm.
fn finished_pace(samples: &[Reading], start: f64, hours: f64) -> Option<f64> {
    if samples.len() < 2 {
        return None;
    }
    let since = |reading: &Reading| (reading.at as f64 - start) / HOUR;
    match samples.iter().position(|sample| sample.left <= 0.) {
        None => {
            let last = samples.last()?;
            let used = 100. - last.left;
            (since(last) >= 0.75 * hours && used >= 3.).then(|| (used / since(last)).ln())
        }
        Some(0) => None,
        Some(zero) => {
            let early = since(&samples[zero - 1]);
            (early > 0.).then(|| (100. / (early * since(&samples[zero])).sqrt()).ln())
        }
    }
}

/// Earlier cycles, cut where the window's resets must have been. One whose start
/// was not seen is left out.
fn past_cycles(samples: &[Reading], start: f64, window: f64) -> Vec<(f64, Vec<Reading>)> {
    let mut groups: Vec<(f64, Vec<Reading>)> = Vec::new();
    for sample in samples.iter().take_while(|s| (s.at as f64) < start) {
        let from = start - ((start - sample.at as f64) / window).ceil() * window;
        match groups.iter_mut().find(|(at, _)| *at == from) {
            Some((_, group)) => group.push(*sample),
            None => groups.push((from, vec![*sample])),
        }
    }
    groups.retain(|(from, group)| {
        group.len() >= 4
            && group[0].left >= 90.
            && group[0].at as f64 - from <= 12. * HOUR
            && group
                .windows(2)
                .all(|pair| pair[1].left <= pair[0].left + 1.)
    });
    groups
}

const ACTIVE_LOGIT_SD: f64 = 1.;
const MIN_ACTIVE: f64 = 0.02;
const MAX_ACTIVE: f64 = 0.95;
const SPELL_HOURS_LOG_SD: f64 = 0.5;
const SPELL_RATE_SD: f64 = 0.5;
const DAY_SD: f64 = 0.65;
const SLACK: f64 = 1.;

/// One possible user: `rate` of use while active, share of time active, and the
/// interval of cycle paces that fits every reading so far.
#[derive(Clone, Copy)]
struct Particle {
    used: f64,
    spell: f64,
    day: f64,
    active: bool,
    low: f64,
    high: f64,
    mass: f64,
    share: f64,
    alpha: f64,
    beta: f64,
    delta: f64,
}
impl Particle {
    fn pace_idle(&mut self) {
        self.alpha = self.beta * self.share / (1. - self.share);
    }
    /// Lives `hours` on. With a `limit`, returns when `used` reaches it.
    fn advance(&mut self, hours: f64, limit: Option<f64>, random: &mut Random) -> Option<f64> {
        let mut left = hours;
        while left > 1e-12 {
            if self.active {
                let hold = -(1. - random.uniform()).ln() / self.beta;
                let run = hold.min(left);
                let rate = self.spell * self.day / self.share;
                let next = self.used + rate * run;
                if let Some(limit) = limit.filter(|limit| next >= *limit) {
                    let hit = hours - left + (limit - self.used) / rate;
                    self.used = limit;
                    return Some(hit);
                }
                self.used = next;
                left -= run;
                self.active = hold > run;
            } else {
                let hold = -(1. - random.uniform()).ln() / self.alpha;
                if hold >= left {
                    break;
                }
                left -= hold;
                self.active = true;
                self.spell = spread(SPELL_RATE_SD, random);
            }
        }
        None
    }
}
/// A multiplier with mean 1.
fn spread(sd: f64, random: &mut Random) -> f64 {
    (sd * random.normal() - sd * sd / 2.).exp()
}
fn share_of(logit: f64) -> f64 {
    (1. / (1. + (-logit).exp())).clamp(MIN_ACTIVE, MAX_ACTIVE)
}

/// `[from, to)` in hours, cut at every full day of the cycle.
fn segments(cycle: f64, from: f64, to: f64) -> Vec<(f64, bool)> {
    let mut list = Vec::new();
    let mut at = from;
    while at < to - 0.001 {
        let day = cycle + (((at - cycle) / DAY).floor() + 1.) * DAY;
        let end = to.min(day);
        list.push(((end - at) / HOUR, end == day));
        at = end;
    }
    list
}

/// Effective number of particles, the largest log weight and the weight sum.
fn weight(logs: &[f64]) -> (f64, f64, f64) {
    let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if max == f64::NEG_INFINITY {
        return (0., max, 0.);
    }
    let (mut sum, mut square) = (0., 0.);
    for log in logs {
        let w = (log - max).exp();
        sum += w;
        square += w * w;
    }
    (sum * sum / square, max, sum)
}

fn resample(
    particles: &mut Vec<Particle>,
    logs: &mut [f64],
    (_, max, sum): (f64, f64, f64),
    random: &mut Random,
) {
    let count = particles.len();
    let mut cumulative = (logs[0] - max).exp();
    let mut j = 0;
    let start = random.uniform() / count as f64;
    let mut next = Vec::with_capacity(count);
    for i in 0..count {
        let target = (start + i as f64 / count as f64) * sum;
        while cumulative < target && j < count - 1 {
            j += 1;
            cumulative += (logs[j] - max).exp();
        }
        next.push(particles[j]);
    }
    *particles = next;
    logs.fill(0.);
    // Liu-West: spread the copies again without widening what is known.
    let mut spread = |get: fn(&Particle) -> f64, set: fn(&mut Particle, f64)| {
        const A: f64 = 0.985;
        let (mut mean, mut square) = (0., 0.);
        for particle in particles.iter() {
            let v = get(particle);
            mean += v;
            square += v * v;
        }
        mean /= count as f64;
        let sd = (square / count as f64 - mean * mean).max(0.).sqrt();
        let h = (1. - A * A).sqrt();
        for particle in particles.iter_mut() {
            let v = A * get(particle) + (1. - A) * mean + h * sd * random.normal();
            set(particle, v);
        }
    };
    spread(
        |p| (p.share / (1. - p.share)).ln(),
        |p, v| p.share = share_of(v),
    );
    spread(|p| -p.beta.ln(), |p, v| p.beta = (-v).exp());
    for particle in particles {
        particle.pace_idle();
    }
}

struct Run {
    probability: f64,
    run_out: Option<[f64; 3]>,
}

/// The switching model. `None` when no particle explains the readings.
fn simulate(
    readings: &[Reading],
    cycle: f64,
    reset: f64,
    (mean, sd): (f64, f64),
    anchored: bool,
    seed: u32,
) -> Option<Run> {
    let samples = compress(readings);
    let first = *samples.first()?;
    let mut random = Random {
        state: seed,
        spare: None,
    };
    let random = &mut random;
    let score = |x: f64| {
        if x <= 0. {
            f64::NEG_INFINITY
        } else if x == f64::INFINITY {
            x
        } else {
            (x.ln() - mean) / sd
        }
    };
    let prior = |a: f64, b: f64| {
        let (za, zb) = (score(a), score(b));
        if zb - za < 0.05 {
            let mid = (za + zb) / 2.;
            return (-mid * mid / 2.).exp() * 0.3989422804014327 * (zb - za);
        }
        normal_cdf(zb) - normal_cdf(za)
    };
    let mut particles: Vec<Particle> = (0..PARTICLES)
        .map(|_| {
            let share = share_of((0.35_f64 / 0.65).ln() + ACTIVE_LOGIT_SD * random.normal());
            let beta = 1. / (1.5_f64.ln() + SPELL_HOURS_LOG_SD * random.normal()).exp();
            let delta = random.uniform();
            let active = random.uniform() < share;
            let spell = spread(SPELL_RATE_SD, random);
            let day = spread(DAY_SD, random);
            let mut particle = Particle {
                used: 0.,
                spell,
                day,
                active,
                low: 0.,
                high: f64::INFINITY,
                mass: 1.,
                share,
                alpha: 0.,
                beta,
                delta,
            };
            particle.pace_idle();
            particle
        })
        .collect();
    let mut logs = vec![0.; PARTICLES];
    if !anchored {
        for particle in &mut particles {
            particle.used = (100. - first.left + 0.5) * (sd * random.normal()).exp();
        }
    }
    let mut clock = if anchored { cycle } else { first.at as f64 };
    for sample in &samples {
        let at = sample.at as f64;
        for (hours, new_day) in segments(cycle, clock, at) {
            for particle in &mut particles {
                particle.advance(hours, None, random);
                if new_day {
                    particle.day = spread(DAY_SD, random);
                }
            }
        }
        clock = clock.max(at);
        let y = sample.left;
        for (particle, log) in particles.iter_mut().zip(&mut logs) {
            if *log == f64::NEG_INFINITY {
                continue;
            }
            // What was used, given how the service may have rounded it.
            let least = if y >= 100. {
                0.
            } else {
                (100. + particle.delta - y - 1. - SLACK).max(0.)
            };
            let most = if y <= 0. {
                f64::INFINITY
            } else {
                100. + particle.delta - y + SLACK
            };
            let (mut low, mut high) = (particle.low, particle.high);
            if particle.used > 0. {
                low = low.max(least / particle.used);
                high = high.min(most / particle.used);
            } else if least > 0. {
                high = -1.;
            }
            let mass = if high > low { prior(low, high) } else { 0. };
            if !(mass > 0.) {
                *log = f64::NEG_INFINITY;
                continue;
            }
            *log += (mass / particle.mass).ln();
            (particle.low, particle.high, particle.mass) = (low, high, mass);
        }
        let after = weight(&logs);
        if !(after.0 > 0.) {
            return None;
        }
        if after.0 < PARTICLES as f64 / 2. {
            resample(&mut particles, &mut logs, after, random);
        }
    }
    let last = weight(&logs);
    if last.0 < PARTICLES as f64 {
        resample(&mut particles, &mut logs, last, random);
    }
    let paces: Vec<f64> = particles
        .iter()
        .map(|particle| {
            let (za, zb) = (score(particle.low), score(particle.high));
            let below = normal_cdf(za);
            let u = below + random.uniform() * (normal_cdf(zb) - below);
            let drawn = if zb - za < 0.05 {
                za + random.uniform() * (zb - za)
            } else {
                normal_inv(u.clamp(1e-12, 1. - 1e-12))
            };
            (mean + sd * drawn.max(za).min(zb)).exp()
        })
        .collect();
    let mut hits = Vec::new();
    let mut done = vec![false; PARTICLES];
    for (hours, new_day) in segments(cycle, clock, reset) {
        for (i, particle) in particles.iter_mut().enumerate() {
            if done[i] {
                continue;
            }
            let limit = (99. + particle.delta) / paces[i];
            if let Some(hit) = particle.advance(hours, Some(limit), random) {
                done[i] = true;
                hits.push(clock + hit * HOUR);
            } else if new_day {
                particle.day = spread(DAY_SD, random);
            }
        }
        clock += hours * HOUR;
    }
    hits.sort_by(f64::total_cmp);
    let at = |q: f64| hits[(hits.len() - 1).min((q * hits.len() as f64).floor() as usize)];
    Some(Run {
        probability: hits.len() as f64 / PARTICLES as f64,
        run_out: (hits.len() >= 50).then(|| [at(0.1), at(0.5), at(0.9)]),
    })
}

/// The outlook of this cycle's `history`, ending with the newest reading.
/// `earlier` holds every older reading. `None` for a window it says nothing about.
pub(super) fn outlook(
    history: &[Reading],
    earlier: &[Reading],
    reset: i64,
    seconds: i64,
) -> Option<Value> {
    let (first, newest) = (history.first()?, history.last()?);
    let reset = reset as f64;
    let horizon = (reset - newest.at as f64) / HOUR;
    if seconds < 86_400 || !(horizon > 0.) || horizon > 30. * 24. {
        return None;
    }
    let remaining = newest.left;
    if remaining <= 0. {
        return Some(json!({"status":"exhausted"}));
    }
    let window = seconds as f64;
    let nominal = reset - window;
    let anchored = nominal <= first.at as f64 && first.left >= 90.;
    let cycle = if anchored { nominal } else { first.at as f64 };
    let used = if anchored { 100. } else { first.left } - remaining;
    let elapsed = (newest.at as f64 - cycle) / HOUR;
    let paces: Vec<f64> = past_cycles(earlier, nominal, window)
        .iter()
        .filter_map(|(start, samples)| finished_pace(samples, *start, window / HOUR))
        .filter(|pace| pace.is_finite())
        .collect();
    // This cycle's pace: what a week allows, moved by how earlier weeks went.
    const USER_SD: f64 = 0.8;
    const BETWEEN_SD: f64 = 0.6;
    let precision = 1. / (USER_SD * USER_SD) + paces.len() as f64 / (BETWEEN_SD * BETWEEN_SD);
    let mean = ((100. / (window / HOUR)).ln() / (USER_SD * USER_SD)
        + paces.iter().sum::<f64>() / (BETWEEN_SD * BETWEEN_SD))
        / precision;
    let prior = (mean, (1. / precision + BETWEEN_SD * BETWEEN_SD).sqrt());
    let enough = elapsed >= 6. && used >= 3.;
    let mut out = json!({"elapsedHours":elapsed,"usedPercent":used,"pastCycles":paces.len(),
        "horizonHours":horizon,"needPacePerHour":remaining / horizon,"priorOnly":!enough});
    let mut finish = |fields: Value| {
        if let (Some(out), Value::Object(fields)) = (out.as_object_mut(), fields) {
            out.extend(fields);
        }
        Some(out.take())
    };
    if !enough && paces.len() < 3 {
        return finish(json!({"status":"calibrating","reason":"early-cycle"}));
    }
    let closed = enough
        .then(|| baseline(used, elapsed, remaining, horizon))
        .flatten();
    let runs: Vec<Run> = (0..BATCHES)
        .filter_map(|batch| {
            let salt = (history.len() + 31 * batch) as u32;
            let seed = newest.at as u32 ^ salt.wrapping_mul(2_654_435_761);
            simulate(history, cycle, reset, prior, anchored, seed)
        })
        .collect();
    if runs.len() < BATCHES - 1 {
        // The model cannot reproduce the readings: say so and use the closed form.
        let Some((probability, hours)) = closed else {
            return finish(json!({"status":"calibrating","reason":"model-misfit"}));
        };
        return finish(
            json!({"status":"ready","misfit":true,"probability":probability,
            "probabilityLow":(probability - 0.15).max(0.),"probabilityHigh":(probability + 0.15).min(1.),
            "runOutAt":hours.map(|hours| newest.at as f64 + hours * HOUR)}),
        );
    }
    let count = runs.len() as f64;
    let probability = runs.iter().map(|run| run.probability).sum::<f64>() / count;
    let error = (runs
        .iter()
        .map(|run| (run.probability - probability).powi(2))
        .sum::<f64>()
        / (count - 1.)
        / count)
        .sqrt();
    let timed: Vec<[f64; 3]> = runs.iter().filter_map(|run| run.run_out).collect();
    let run_out = (!timed.is_empty()).then(|| {
        [0, 1, 2].map(|q| timed.iter().map(|run| run[q]).sum::<f64>() / timed.len() as f64)
    });
    let other = closed.map_or(probability, |(probability, _)| probability);
    finish(json!({"status":"ready","probability":probability,
        "probabilityLow":(probability.min(other) - 2. * error).max(0.),
        "probabilityHigh":(probability.max(other) + 2. * error).min(1.),
        "runOutAt":run_out}))
}

/// How likely running out is shown to be, remembered so that it does not flicker.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Band {
    Low,
    Possible,
    Likely,
    VeryLikely,
}
const BANDS: [Band; 4] = [Band::Low, Band::Possible, Band::Likely, Band::VeryLikely];
const EDGES: [f64; 3] = [0.15, 0.5, 0.8];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Risk {
    pub band: Option<Band>,
    /// The band a move is waiting for, and since when.
    pub pending: Option<(Band, i64)>,
}
impl Risk {
    /// The band to show, or `None` while it is too early to say. Upward moves use
    /// the estimate; downward ones must clear its upper bound too.
    pub fn update(&mut self, outlook: &Value, now: i64) -> Option<Band> {
        const MARGIN: f64 = 0.07;
        const JUMP: f64 = 0.15;
        const WAIT: i64 = 20 * 60;
        if outlook["status"] != "ready"
            || outlook["priorOnly"] == true && outlook["pastCycles"].as_u64() < Some(3)
        {
            return None;
        }
        let probability = outlook["probability"].as_f64()?;
        let high = outlook["probabilityHigh"].as_f64()?;
        let raw = |p: f64| EDGES.iter().filter(|edge| p >= **edge).count();
        let level = self.band.map_or(raw(probability), |band| band as usize);
        let up = level < 3 && probability >= EDGES[level] + MARGIN;
        let down = level > 0 && high < EDGES[level - 1] - MARGIN;
        let band = BANDS[level];
        if !up && !down {
            *self = Self {
                band: Some(band),
                pending: None,
            };
            return self.band;
        }
        let target = BANDS[raw(if up { probability } else { high })];
        let far = if up {
            probability >= EDGES[level] + JUMP
        } else {
            high < EDGES[level - 1] - JUMP
        };
        let since = self
            .pending
            .filter(|(pending, _)| *pending == target)
            .map(|(_, since)| since);
        *self = if far || since.is_some_and(|since| now - since >= WAIT) {
            Self {
                band: Some(target),
                pending: None,
            }
        } else {
            Self {
                band: Some(band),
                pending: Some((target, since.unwrap_or(now))),
            }
        };
        self.band
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_000_000;
    const WEEK: i64 = 168 * 3600;

    fn series(points: &[(f64, f64)]) -> Vec<Reading> {
        points
            .iter()
            .map(|(hours, left)| Reading {
                at: START + (hours * HOUR).round() as i64,
                left: *left,
            })
            .collect()
    }

    /// The numbers the plugin's quota-exhaustion.js gives for the same readings.
    #[test]
    fn the_outlook_matches_the_plugins_numbers() {
        let cases: [(&[(f64, f64)], f64, f64, Option<f64>, Band); 4] = [
            (
                &[
                    (0.5, 100.),
                    (6., 97.),
                    (12., 93.),
                    (20., 90.),
                    (30., 84.),
                    (40., 80.),
                    (52., 72.),
                    (60., 70.),
                ],
                0.366,
                0.38665,
                Some(140.9733),
                Band::Possible,
            ),
            (
                &[
                    (0.2, 100.),
                    (3., 95.),
                    (6., 88.),
                    (10., 80.),
                    (14., 70.),
                    (20., 61.),
                    (28., 45.),
                    (36., 30.),
                ],
                1.,
                1.,
                Some(52.5494),
                Band::VeryLikely,
            ),
            (
                &[(1., 100.), (24., 99.), (48., 97.), (72., 96.), (100., 95.)],
                0.002417,
                0.00325,
                None,
                Band::Low,
            ),
            (
                &[(40., 60.), (50., 55.), (60., 48.), (80., 40.)],
                0.66475,
                0.68096,
                Some(135.8487),
                Band::Likely,
            ),
        ];
        for (points, probability, high, middle, band) in cases {
            let history = series(points);
            let out = outlook(&history, &[], START + WEEK, WEEK).unwrap();
            let near = |key: &str, wanted: f64| {
                let got = out[key].as_f64().unwrap();
                assert!(
                    (got - wanted).abs() < 0.001,
                    "{key}: {got}, wanted {wanted}"
                );
            };
            near("probability", probability);
            near("probabilityHigh", high);
            assert_eq!(out["runOutAt"].is_null(), middle.is_none());
            if let Some(middle) = middle {
                let got = (out["runOutAt"][1].as_f64().unwrap() - START as f64) / HOUR;
                assert!(
                    (got - middle).abs() < 0.1,
                    "run out at {got}, wanted {middle}"
                );
            }
            assert_eq!(Risk::default().update(&out, 0), Some(band));
        }
        let early = outlook(&series(&[(0.5, 100.), (2., 99.)]), &[], START + WEEK, WEEK).unwrap();
        assert_eq!(early["reason"], "early-cycle");
        assert_eq!(Risk::default().update(&early, 0), None);
    }

    #[test]
    fn a_band_moves_after_a_wait_or_a_jump() {
        let at = |p: f64| json!({"status":"ready","probability":p,"probabilityHigh":p});
        let mut risk = Risk::default();
        assert_eq!(risk.update(&at(0.4), 0), Some(Band::Possible));
        assert_eq!(risk.update(&at(0.52), 60), Some(Band::Possible));
        assert_eq!(risk.pending, None);
        assert_eq!(risk.update(&at(0.58), 120), Some(Band::Possible));
        assert_eq!(risk.update(&at(0.58), 120 + 1200), Some(Band::Likely));
        assert_eq!(risk.update(&at(0.96), 2000), Some(Band::VeryLikely));
        assert_eq!(risk.update(&at(0.7), 2100), Some(Band::VeryLikely));
        assert_eq!(risk.update(&at(0.1), 2200), Some(Band::Low));
    }
}
