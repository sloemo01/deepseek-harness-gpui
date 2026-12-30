//! The greeting that now and then replaces the headline of the start page
//! for a signed-in account.

use std::cell::Cell;

use dsh_ui_prelude::Locale;
use gpui::{App, SharedString};

use super::session_menu::local_copy;

type Words = &'static [(Locale, &'static str)];

const LATE_NIGHT: Words = &[
    (Locale::En, "What's on your mind tonight?"),
    (Locale::Zh, "夜深了，在想什么？"),
    (Locale::Ja, "今夜は何を考えていますか？"),
    (Locale::Es, "¿Qué tienes en mente esta noche?"),
    (Locale::Fr, "À quoi pensez-vous cette nuit\u{a0}?"),
    (Locale::De, "Was beschäftigt Sie heute Nacht?"),
    (Locale::Ru, "О чём вы думаете этой ночью?"),
    (Locale::Pt, "O que você tem em mente esta noite?"),
];
const MORNING: Words = &[
    (Locale::En, "Good morning, let curiosity lead the way"),
    (Locale::Zh, "早上好，带着好奇心出发吧"),
    (Locale::Ja, "おはようございます、好奇心の向くままに"),
    (Locale::Es, "Buenos días, que la curiosidad te guíe"),
    (Locale::Fr, "Bonjour, laissez la curiosité vous guider"),
    (Locale::De, "Guten Morgen, folgen Sie Ihrer Neugier"),
    (Locale::Ru, "Доброе утро, пусть вас ведёт любопытство"),
    (Locale::Pt, "Bom dia, deixe a curiosidade guiar você"),
];
const CREATE_TODAY: Words = &[
    (Locale::En, "What do you want to create today?"),
    (Locale::Zh, "今天想创造什么？"),
    (Locale::Ja, "今日は何を作りますか？"),
    (Locale::Es, "¿Qué quieres crear hoy?"),
    (Locale::Fr, "Que voulez-vous créer aujourd'hui\u{a0}?"),
    (Locale::De, "Was möchten Sie heute erstellen?"),
    (Locale::Ru, "Что вы хотите создать сегодня?"),
    (Locale::Pt, "O que você quer criar hoje?"),
];
const DEEP_DIVE: Words = &[
    (Locale::En, "Time for a deep dive"),
    (Locale::Zh, "开始深度求索吧"),
    (Locale::Ja, "じっくり掘り下げましょう"),
    (Locale::Es, "Hora de profundizar"),
    (Locale::Fr, "Il est temps d'approfondir"),
    (Locale::De, "Zeit, tiefer einzutauchen"),
    (Locale::Ru, "Время погрузиться глубже"),
    (Locale::Pt, "Hora de mergulhar fundo"),
];
const WELCOME_BACK: Words = &[
    (Locale::En, "Welcome back, got a new idea?"),
    (Locale::Zh, "欢迎回来，有新想法了吗？"),
    (Locale::Ja, "おかえりなさい、何か新しいアイデアは？"),
    (Locale::Es, "Hola de nuevo, ¿alguna idea nueva?"),
    (Locale::Fr, "Bon retour, une nouvelle idée\u{a0}?"),
    (Locale::De, "Willkommen zurück, eine neue Idee?"),
    (Locale::Ru, "С возвращением, есть новая идея?"),
    (Locale::Pt, "Olá de novo, alguma ideia nova?"),
];
const EVENING: Words = &[
    (Locale::En, "Let's explore the edges of intelligence"),
    (Locale::Zh, "一起探索智能的边界"),
    (Locale::Ja, "知能の境界を一緒に探りましょう"),
    (Locale::Es, "Exploremos los límites de la inteligencia"),
    (Locale::Fr, "Explorons les frontières de l'intelligence"),
    (Locale::De, "Erkunden wir die Grenzen der Intelligenz"),
    (Locale::Ru, "Давайте исследуем границы интеллекта"),
    (Locale::Pt, "Vamos explorar os limites da inteligência"),
];

/// The greeting of a page that appeared at this local time, if it has one.
/// Three pages in ten greet: those of a second ending in 0, 1 or 2.
fn words_at(hour: i8, minute: i8, second: i8) -> Option<Words> {
    if second % 10 > 2 {
        return None;
    }
    Some(match hour {
        0..5 => LATE_NIGHT,
        5..11 => MORNING,
        11..18 => [CREATE_TODAY, DEEP_DIVE, WELCOME_BACK][minute as usize % 3],
        _ => EVENING,
    })
}

fn words_now() -> Option<Words> {
    let now = jiff::Timestamp::from_millisecond(crate::platform::date_now() as i64).ok()?;
    let now = crate::platform::local_datetime(&now.to_string())?;
    words_at(now.hour(), now.minute(), now.second())
}

/// What the start page that is open chose when it appeared.
#[derive(Default)]
pub(super) struct Greeting(Cell<Option<Option<Words>>>);

impl Greeting {
    /// The headline of the open start page, chosen at its first drawing.
    pub(super) fn headline(&self, signed_in: bool, cx: &App) -> Option<SharedString> {
        let words = self.0.get().unwrap_or_else(|| {
            let words = words_now();
            self.0.set(Some(words));
            words
        });
        words
            .filter(|_| signed_in)
            .map(|words| local_copy(words, cx))
    }

    /// Another page is shown; the next start page chooses again.
    pub(super) fn leave_page(&self) {
        self.0.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_a_start_page_appears_picks_its_greeting() {
        let at = |hour, minute, second| words_at(hour, minute, second).map(|words| words[0].1);
        assert_eq!(at(0, 0, 0), Some("What's on your mind tonight?"));
        assert_eq!(
            at(5, 0, 11),
            Some("Good morning, let curiosity lead the way")
        );
        assert_eq!(at(11, 3, 22), Some("What do you want to create today?"));
        assert_eq!(at(14, 4, 40), Some("Time for a deep dive"));
        assert_eq!(at(17, 5, 0), Some("Welcome back, got a new idea?"));
        assert_eq!(
            at(18, 0, 2),
            Some("Let's explore the edges of intelligence")
        );
        assert_eq!(at(9, 0, 3), None);
    }

    #[gpui::test]
    fn only_a_signed_in_account_is_greeted_and_the_line_stays(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            let greeting = Greeting::default();
            greeting.0.set(Some(Some(EVENING)));
            assert_eq!(greeting.headline(false, cx), None);
            assert_eq!(greeting.headline(true, cx), Some(EVENING[0].1.into()));
            greeting.leave_page();
            assert!(greeting.0.get().is_none());
        });
    }
}
