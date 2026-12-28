//! Numbers, dates and units as the plugin's `Intl` calls write them, in the
//! interface language. Instants are Unix seconds, read through a [`Clock`].
use jiff::civil::{DateTime, Weekday};

/// An instant on the viewer's calendar.
pub(super) type Clock<'a> = &'a dyn Fn(i64) -> Option<DateTime>;

/// The viewer's own time zone.
pub(crate) fn local(at: i64) -> Option<DateTime> {
    crate::platform::local_datetime(&jiff::Timestamp::from_second(at).ok()?.to_string())
}

/// With at most `digits` decimals and the language's separators.
pub(super) fn number(value: f64, digits: usize, lang: &str) -> String {
    let (group, point, least) = match lang {
        "de" | "pt" => (".", ",", 1),
        "es" => (".", ",", 2),
        "fr" => ("\u{202f}", ",", 1),
        "ru" => ("\u{a0}", ",", 1),
        _ => (",", ".", 1),
    };
    // Formatting alone would round halves to even; the plugin rounds them up.
    let scale = 10_f64.powi(digits as i32);
    let text = format!("{:.digits$}", (value.abs() * scale).round() / scale);
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let decimals = decimals.trim_end_matches('0');
    let mut out = String::new();
    if value < 0. && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('-');
    }
    for (index, digit) in whole.char_indices() {
        let rest = whole.len() - index;
        if index > 0 && rest % 3 == 0 && whole.len() >= 3 + least {
            out.push_str(group);
        }
        out.push(digit);
    }
    if !decimals.is_empty() {
        out.push_str(point);
        out.push_str(decimals);
    }
    out
}
pub(crate) fn percent(value: f64, lang: &str) -> String {
    number(value, 1, lang)
}
/// A share of 100 with its sign, as `style: 'percent'` writes it.
pub(super) fn share(value: f64, lang: &str) -> String {
    let space = matches!(lang, "de" | "es" | "fr" | "ru");
    format!(
        "{}{}%",
        number(value, 0, lang),
        if space { "\u{a0}" } else { "" }
    )
}
/// A credit amount the service sent as a long decimal.
pub(super) fn amount(text: &str, lang: &str) -> String {
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() => number(value, 2, lang),
        _ => text.to_owned(),
    }
}
/// "1.2B", "12.5亿": one decimal and the language's own steps.
pub(super) fn compact(value: f64, lang: &str) -> String {
    let units: &[(f64, &str)] = match lang {
        "zh" => &[(1e4, "万"), (1e8, "亿"), (1e12, "万亿")],
        "ja" => &[(1e4, "万"), (1e8, "億"), (1e12, "兆")],
        "de" => &[
            (1e6, "\u{a0}Mio."),
            (1e9, "\u{a0}Mrd."),
            (1e12, "\u{a0}Bio."),
        ],
        "es" => &[(1e3, "\u{a0}mil"), (1e6, "\u{a0}M"), (1e12, "\u{a0}B")],
        "fr" => &[
            (1e3, "\u{a0}k"),
            (1e6, "\u{a0}M"),
            (1e9, "\u{a0}Md"),
            (1e12, "\u{a0}Bn"),
        ],
        "pt" => &[
            (1e3, "\u{a0}mil"),
            (1e6, "\u{a0}mi"),
            (1e9, "\u{a0}bi"),
            (1e12, "\u{a0}tri"),
        ],
        "ru" => &[
            (1e3, "\u{a0}тыс."),
            (1e6, "\u{a0}млн"),
            (1e9, "\u{a0}млрд"),
            (1e12, "\u{a0}трлн"),
        ],
        _ => &[(1e3, "K"), (1e6, "M"), (1e9, "B"), (1e12, "T")],
    };
    // Four digits stay together here, unlike in a full number.
    let plain = |value: f64, digits| {
        let text = number(value, digits, lang);
        if value < 1e4 && (value >= 1e3 || digits == 0) {
            format!("{value:.0}")
        } else {
            text
        }
    };
    // Rounding can reach the next step, so compare with what would be shown.
    let Some((size, name)) = units.iter().rev().find(|(size, _)| value >= size * 0.99995) else {
        return plain(value, 0);
    };
    format!("{}{name}", plain(value / size, 1))
}
/// Day and month in digits.
pub(super) fn day(at: DateTime, lang: &str) -> String {
    at.strftime(match lang {
        "de" => "%-d.%-m.",
        "es" => "%-d/%-m",
        "fr" | "pt" => "%d/%m",
        "ru" => "%d.%m",
        _ => "%-m/%-d",
    })
    .to_string()
}
/// Day, month and time.
pub(super) fn moment(at: DateTime, lang: &str) -> String {
    let time = at.strftime(if lang == "en" { "%I:%M %p" } else { "%H:%M" });
    let comma = if matches!(lang, "zh" | "ja" | "fr") {
        ""
    } else {
        ","
    };
    format!("{}{comma} {time}", day(at, lang))
}
/// The whole date.
pub(crate) fn date(at: DateTime, lang: &str) -> String {
    at.strftime(match lang {
        "zh" | "ja" => "%Y/%-m/%-d",
        "de" => "%-d.%-m.%Y",
        "es" => "%-d/%-m/%Y",
        "fr" | "pt" => "%d/%m/%Y",
        "ru" => "%d.%m.%Y",
        _ => "%-m/%-d/%Y",
    })
    .to_string()
}
/// The whole date and the time to the second.
pub(crate) fn stamp(at: DateTime, lang: &str) -> String {
    let time = at.strftime(if lang == "en" {
        "%-I:%M:%S %p"
    } else {
        "%-H:%M:%S"
    });
    let comma = if matches!(lang, "zh" | "ja" | "fr") {
        ""
    } else {
        ","
    };
    format!("{}{comma} {time}", date(at, lang))
}
/// Day and the month by name.
pub(super) fn named_day(at: DateTime, lang: &str) -> String {
    let months = match lang {
        "de" => {
            "Januar Februar März April Mai Juni Juli August September Oktober November Dezember"
        }
        "es" => {
            "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre"
        }
        "fr" => {
            "janvier février mars avril mai juin juillet août septembre octobre novembre décembre"
        }
        "pt" => {
            "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro"
        }
        "ru" => "января февраля марта апреля мая июня июля августа сентября октября ноября декабря",
        _ => {
            "January February March April May June July August September October November December"
        }
    };
    let month = months
        .split(' ')
        .nth(usize::from(at.month().unsigned_abs()) - 1)
        .unwrap_or_default();
    match lang {
        "zh" | "ja" => format!("{}月{}日", at.month(), at.day()),
        "de" => format!("{}. {month}", at.day()),
        "es" | "pt" => format!("{} de {month}", at.day()),
        "fr" if at.day() == 1 => format!("1er {month}"),
        "fr" | "ru" => format!("{} {month}", at.day()),
        _ => format!("{month} {}", at.day()),
    }
}
/// The name of a weekday; `short` is what Chinese and Japanese use in a sentence.
pub(super) fn weekday(day: Weekday, short: bool, lang: &str) -> String {
    let index = usize::from(day.to_sunday_zero_offset().unsigned_abs());
    if matches!(lang, "zh" | "ja") {
        let one = match lang {
            "zh" => "日一二三四五六",
            _ => "日月火水木金土",
        }
        .chars()
        .nth(index)
        .unwrap_or_default();
        return match (lang, short) {
            ("zh", true) => format!("周{one}"),
            ("zh", _) => format!("星期{one}"),
            (_, true) => format!("{one}曜"),
            _ => format!("{one}曜日"),
        };
    }
    match lang {
        "de" => "Sonntag Montag Dienstag Mittwoch Donnerstag Freitag Samstag",
        "es" => "domingo lunes martes miércoles jueves viernes sábado",
        "fr" => "dimanche lundi mardi mercredi jeudi vendredi samedi",
        "pt" => "domingo segunda-feira terça-feira quarta-feira quinta-feira sexta-feira sábado",
        "ru" => "воскресенье понедельник вторник среда четверг пятница суббота",
        _ => "Sunday Monday Tuesday Wednesday Thursday Friday Saturday",
    }
    .split(' ')
    .nth(index)
    .unwrap_or_default()
    .to_owned()
}
/// A span in whole minutes, or in hours from two hours on.
pub(super) fn span(seconds: f64, lang: &str) -> String {
    let minutes = (seconds / 60.).round();
    let hours = minutes >= 120.;
    let count = if hours {
        (minutes / 60.).round()
    } else {
        minutes
    };
    let figure = number(count, 0, lang);
    let n = count as u64;
    // One, few and many; only Russian tells the last two apart.
    let form = match lang {
        "ru" if n % 10 == 1 && n % 100 != 11 => 0,
        "ru" if matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14) => 1,
        "fr" | "pt" if n < 2 => 0,
        _ if n == 1 && lang != "ru" => 0,
        _ => 2,
    };
    let names = match (lang, hours) {
        ("zh", false) => return format!("{figure}分钟"),
        ("zh", true) => return format!("{figure}小时"),
        ("ja", false) => ["分"; 3],
        ("ja", true) => ["時間"; 3],
        ("de", false) => ["Minute", "Minuten", "Minuten"],
        ("de", true) => ["Stunde", "Stunden", "Stunden"],
        ("es" | "pt", false) => ["minuto", "minutos", "minutos"],
        ("es" | "pt", true) => ["hora", "horas", "horas"],
        ("fr", false) => ["minute", "minutes", "minutes"],
        ("fr", true) => ["heure", "heures", "heures"],
        ("ru", false) => ["минута", "минуты", "минут"],
        ("ru", true) => ["час", "часа", "часов"],
        (_, false) => ["minute", "minutes", "minutes"],
        (_, true) => ["hour", "hours", "hours"],
    };
    format!("{figure} {}", names[form])
}

/// Expected texts are what Node's `Intl` prints for the same values.
#[test]
fn numbers_and_dates_read_as_in_the_plugin() {
    let at: DateTime = "2026-10-05T14:05:09".parse().unwrap();
    let cases = [
        (
            "en",
            "1,234,567.891",
            "10/5, 02:05 PM",
            "10/5/2026, 2:05:09 PM",
            "October 5",
            "12%",
            "1.2K 12.3K 1.2M 1.3B",
        ),
        (
            "zh",
            "1,234,567.891",
            "10/5 14:05",
            "2026/10/5 14:05:09",
            "10月5日",
            "12%",
            "1234 1.2万 120万 12.5亿",
        ),
        (
            "ja",
            "1,234,567.891",
            "10/5 14:05",
            "2026/10/5 14:05:09",
            "10月5日",
            "12%",
            "1234 1.2万 120万 12.5億",
        ),
        (
            "de",
            "1.234.567,891",
            "5.10., 14:05",
            "5.10.2026, 14:05:09",
            "5. Oktober",
            "12\u{a0}%",
            "1234 12.345 1,2\u{a0}Mio. 1,3\u{a0}Mrd.",
        ),
        (
            "es",
            "1.234.567,891",
            "5/10, 14:05",
            "5/10/2026, 14:05:09",
            "5 de octubre",
            "12\u{a0}%",
            "1,2\u{a0}mil 12,3\u{a0}mil 1,2\u{a0}M 1250\u{a0}M",
        ),
        (
            "pt",
            "1.234.567,891",
            "05/10, 14:05",
            "05/10/2026, 14:05:09",
            "5 de outubro",
            "12%",
            "1,2\u{a0}mil 12,3\u{a0}mil 1,2\u{a0}mi 1,3\u{a0}bi",
        ),
        (
            "ru",
            "1\u{a0}234\u{a0}567,891",
            "05.10, 14:05",
            "05.10.2026, 14:05:09",
            "5 октября",
            "12\u{a0}%",
            "1,2\u{a0}тыс. 12,3\u{a0}тыс. 1,2\u{a0}млн 1,3\u{a0}млрд",
        ),
    ];
    for (lang, full, short, long, named, part, small) in cases {
        assert_eq!(number(1_234_567.891, 3, lang), full);
        assert_eq!(moment(at, lang), short);
        assert_eq!(stamp(at, lang), long);
        assert_eq!(named_day(at, lang), named);
        assert_eq!(share(12.34, lang), part);
        let values = [1234., 12345., 1.2e6, 1.25e9].map(|value| compact(value, lang));
        assert_eq!(values.join(" "), small);
    }
    assert_eq!(compact(999_960., "en"), "1M");
    assert_eq!(number(1234., 0, "es"), "1234");
    assert_eq!(percent(99.96, "en"), "100");
    let spans = [60., 120., 300., 1260.].map(|seconds| span(seconds, "ru"));
    assert_eq!(spans, ["1 минута", "2 минуты", "5 минут", "21 минута"]);
    assert_eq!(span(7_200., "en"), "2 hours");
}
