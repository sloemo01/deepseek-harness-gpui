//! What a page without encryption says when its microphone or voice button is
//! pressed. Browsers offer no microphone there. The Host's side is
//! `webhost/phones/handover.rs`. Also says where Safari on a phone allows a
//! microphone that was refused.

use std::time::Duration;

use dsh_ui_prelude::{ActiveTheme, Locale};
use gpui::{AnyElement, Context, IntoElement, Window, div, prelude::*, px, relative};
use serde_json::Value;

use super::{
    Hero,
    cards::{ButtonVariant, button},
    session_menu::local_copy,
};
use crate::{platform, transport};

/// Says whether the encrypted address is ready, and makes a link to it.
const SECURE: &str = "/gpui/phone/secure";
const HOLD: Duration = Duration::from_secs(12);

type Copy = &'static [(Locale, &'static str)];

pub(super) const NEEDS: Copy = &[
    (
        Locale::En,
        "The microphone works only at the secure address.",
    ),
    (Locale::Zh, "麦克风只能在安全地址下使用"),
    (Locale::Ja, "マイクは安全なアドレスでのみ使えます。"),
    (
        Locale::Es,
        "El micrófono solo funciona en la dirección segura.",
    ),
    (
        Locale::Fr,
        "Le microphone ne fonctionne qu'à l'adresse sécurisée.",
    ),
    (
        Locale::De,
        "Das Mikrofon funktioniert nur unter der sicheren Adresse.",
    ),
    (
        Locale::Ru,
        "Микрофон работает только по защищённому адресу.",
    ),
    (Locale::Pt, "O microfone só funciona no endereço seguro."),
];
const READY: Copy = &[
    (
        Locale::En,
        "The microphone works only at the secure address, with Tailscale on.",
    ),
    (
        Locale::Zh,
        "麦克风只能在安全地址下使用，并且需要打开 Tailscale",
    ),
    (
        Locale::Ja,
        "マイクは、Tailscale をオンにして安全なアドレスを開くと使えます。",
    ),
    (
        Locale::Es,
        "El micrófono solo funciona en la dirección segura, con Tailscale activado.",
    ),
    (
        Locale::Fr,
        "Le microphone ne fonctionne qu'à l'adresse sécurisée, avec Tailscale activé.",
    ),
    (
        Locale::De,
        "Das Mikrofon funktioniert nur unter der sicheren Adresse, mit eingeschaltetem Tailscale.",
    ),
    (
        Locale::Ru,
        "Микрофон работает только по защищённому адресу, при включённом Tailscale.",
    ),
    (
        Locale::Pt,
        "O microfone só funciona no endereço seguro, com o Tailscale ativado.",
    ),
];
const OPEN: Copy = &[
    (Locale::En, "Open secure address"),
    (Locale::Zh, "打开安全地址"),
    (Locale::Ja, "安全なアドレスを開く"),
    (Locale::Es, "Abrir la dirección segura"),
    (Locale::Fr, "Ouvrir l'adresse sécurisée"),
    (Locale::De, "Sichere Adresse öffnen"),
    (Locale::Ru, "Открыть защищённый адрес"),
    (Locale::Pt, "Abrir o endereço seguro"),
];
const ON_MAC: Copy = &[
    (
        Locale::En,
        "For the microphone, open Use on phone in DSH on your Mac and choose Anywhere.",
    ),
    (
        Locale::Zh,
        "要使用麦克风，请在 Mac 上的 DSH 中打开“在手机上使用”，然后选择“任何地方”",
    ),
    (
        Locale::Ja,
        "マイクを使うには、Mac の DSH で「スマートフォンで使う」を開き、「どこからでも」を選んでください。",
    ),
    (
        Locale::Es,
        "Para usar el micrófono, abre Usar en el teléfono en DSH en tu Mac y elige Desde fuera.",
    ),
    (
        Locale::Fr,
        "Pour le microphone, ouvrez Utiliser sur le téléphone dans DSH sur votre Mac et choisissez Partout.",
    ),
    (
        Locale::De,
        "Öffne für das Mikrofon in DSH auf deinem Mac „Auf dem Handy nutzen“ und wähle „Überall“.",
    ),
    (
        Locale::Ru,
        "Чтобы работал микрофон, выберите в DSH на Mac «Открыть на телефоне», затем «Откуда угодно».",
    ),
    (
        Locale::Pt,
        "Para usar o microfone, abra Usar no celular no DSH do seu Mac e escolha Qualquer lugar.",
    ),
];
/// For a page of a Host that knows no phones.
const ELSEWHERE: Copy = &[
    (
        Locale::En,
        "The microphone works only at an https address or on localhost.",
    ),
    (Locale::Zh, "麦克风只能在 https 地址或 localhost 下使用"),
    (
        Locale::Ja,
        "マイクは https のアドレスか localhost でのみ使えます。",
    ),
    (
        Locale::Es,
        "El micrófono solo funciona en una dirección https o en localhost.",
    ),
    (
        Locale::Fr,
        "Le microphone ne fonctionne qu'à une adresse https ou sur localhost.",
    ),
    (
        Locale::De,
        "Das Mikrofon funktioniert nur unter einer https-Adresse oder auf localhost.",
    ),
    (
        Locale::Ru,
        "Микрофон работает только по адресу https или на localhost.",
    ),
    (
        Locale::Pt,
        "O microfone só funciona em um endereço https ou no localhost.",
    ),
];

const SET_UP: Copy = &[
    (Locale::En, "The microphone needs a secure connection."),
    (Locale::Zh, "麦克风需要安全连接"),
    (Locale::Ja, "マイクには安全な接続が必要です。"),
    (Locale::Es, "El micrófono necesita una conexión segura."),
    (
        Locale::Fr,
        "Le microphone nécessite une connexion sécurisée.",
    ),
    (
        Locale::De,
        "Das Mikrofon braucht eine sichere Verbindung.",
    ),
    (
        Locale::Ru,
        "Для микрофона нужно защищённое соединение.",
    ),
    (Locale::Pt, "O microfone precisa de uma conexão segura."),
];

/// Names Safari's own menu entry.
const REFUSED: Copy = &[
    (
        Locale::En,
        "Allow the microphone in Safari: open the menu beside the address, then Website Settings.",
    ),
    (
        Locale::Zh,
        "请在 Safari 中允许使用麦克风：打开地址旁的菜单，然后选择“网站设置”",
    ),
    (
        Locale::Ja,
        "Safari のアドレスの横にあるメニューから「Webサイトの設定」を開き、マイクを許可してください。",
    ),
    (
        Locale::Es,
        "Permite el micrófono en Safari: abre el menú junto a la dirección y luego Ajustes del sitio web.",
    ),
    (
        Locale::Fr,
        "Autorisez le microphone dans Safari : ouvrez le menu à côté de l'adresse, puis Réglages du site web.",
    ),
    (
        Locale::De,
        "Erlaube das Mikrofon in Safari: Öffne das Menü neben der Adresse und dann „Website-Einstellungen“.",
    ),
    (
        Locale::Ru,
        "Разрешите микрофон в Safari: откройте меню рядом с адресом, затем «Настройки веб-сайта».",
    ),
    (
        Locale::Pt,
        "Permita o microfone no Safari: abra o menu ao lado do endereço e depois Ajustes do Site.",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Refused,
    /// Safari can be set up for the encrypted address of the local network.
    SetUp,
    /// The Host was asked for the address.
    Asking,
    Ready,
    /// The address is being opened.
    Opening,
    OnMac,
    Elsewhere,
}

/// The notice, while it shows.
#[derive(Default)]
pub(super) struct MicrophoneNotice {
    state: Option<State>,
    /// Tells a notice from the ones before it.
    run: u64,
}

/// Whether `agent` is Safari on a phone or a tablet. An iPad calls itself a Mac.
fn is_mobile_safari(agent: &str, touch: bool) -> bool {
    let apple = ["iPhone", "iPad"].iter().any(|name| agent.contains(name))
        || touch && agent.contains("Macintosh");
    let other = ["CriOS", "FxiOS", "EdgiOS"]
        .iter()
        .any(|name| agent.contains(name));
    apple && !other
}

/// What the Host's answer to the question means.
fn state_of(answer: Result<(u16, String), String>) -> State {
    let Ok((200, body)) = answer else {
        return State::Elsewhere;
    };
    let body: Value = serde_json::from_str(&body).unwrap_or_default();
    match body["state"].as_str() {
        Some("ready") => State::Ready,
        Some(_) => State::OnMac,
        None => State::Elsewhere,
    }
}

/// The link in the Host's answer.
fn link_of(answer: Result<(u16, String), String>) -> Option<String> {
    let (200, body) = answer.ok()? else {
        return None;
    };
    let body: Value = serde_json::from_str(&body).ok()?;
    let url = body["url"].as_str()?;
    url.starts_with("https://").then(|| url.to_owned())
}

impl Hero {
    /// Whether this page has no microphone because it is not encrypted, which
    /// the person is told then.
    pub(super) fn needs_secure_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if platform::secure_page() {
            return false;
        }
        self.forget_voice_problem(window, cx);
        if self.offers_secure_connection() {
            self.show_microphone_notice(State::SetUp, cx);
            return true;
        }
        let run = self.show_microphone_notice(State::Asking, cx);
        cx.spawn_in(window, async move |this, cx| {
            let state = state_of(transport::http("GET", SECURE).await);
            let _ = this.update(cx, |hero, cx| {
                if hero.microphone_notice.run == run && hero.microphone_notice.state.is_some() {
                    hero.show_microphone_notice(state, cx);
                }
            });
        })
        .detach();
        true
    }

    /// The microphone was refused. False where the usual text says enough.
    pub(super) fn microphone_refused(&mut self, cx: &mut Context<Self>) -> bool {
        let here = is_mobile_safari(&platform::user_agent(), platform::touch_device());
        if here {
            self.show_microphone_notice(State::Refused, cx);
        }
        here
    }

    /// Show the notice for a while.
    fn show_microphone_notice(&mut self, state: State, cx: &mut Context<Self>) -> u64 {
        self.microphone_notice.state = Some(state);
        self.microphone_notice.run += 1;
        let run = self.microphone_notice.run;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let _ = this.update(cx, |hero, cx| {
                if hero.microphone_notice.run == run {
                    hero.forget_microphone_notice(cx);
                }
            });
        })
        .detach();
        cx.notify();
        run
    }

    /// The notice was read, or its page is gone.
    pub(super) fn forget_microphone_notice(&mut self, cx: &mut Context<Self>) {
        if self.microphone_notice.state.take().is_some() {
            cx.notify();
        }
    }

    fn open_secure_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let run = self.show_microphone_notice(State::Opening, cx);
        cx.spawn_in(window, async move |this, cx| {
            // The link signs this phone in: keep it out of every log.
            let link = link_of(transport::http("POST", SECURE).await);
            let _ = this.update(cx, |hero, cx| {
                if hero.microphone_notice.run != run || hero.microphone_notice.state.is_none() {
                    return;
                }
                match link {
                    Some(link) => {
                        hero.forget_microphone_notice(cx);
                        platform::go_to(&link);
                    }
                    None => {
                        hero.show_microphone_notice(State::OnMac, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// The notice, over the message box.
    pub(super) fn microphone_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.microphone_notice.state?;
        let p = cx.theme().palette;
        let text = match state {
            State::Refused => REFUSED,
            State::SetUp => SET_UP,
            State::Asking => NEEDS,
            State::Ready | State::Opening => READY,
            State::OnMac => ON_MAC,
            State::Elsewhere => ELSEWHERE,
        };
        let opens = matches!(state, State::Ready | State::Opening).then(|| {
            button(
                "microphone-notice-open",
                local_copy(OPEN, cx),
                ButtonVariant::Primary,
                state == State::Opening,
                cx,
            )
            .h(px(platform::touch_size(36.0)))
            .when(state == State::Ready, |button| {
                button
                    .on_click(cx.listener(|hero, _, window, cx| hero.open_secure_page(window, cx)))
            })
        });
        let sets_up = (state == State::SetUp).then(|| {
            button(
                "microphone-notice-set-up",
                local_copy(super::safari_setup::SET_UP, cx),
                ButtonVariant::Primary,
                false,
                cx,
            )
            .h(px(platform::touch_size(36.0)))
            .on_click(cx.listener(|hero, _, window, cx| {
                hero.forget_microphone_notice(cx);
                hero.open_secure_connection(window, cx);
            }))
        });
        let card = div()
            .id("microphone-notice")
            .debug_selector(|| "microphone-notice".into())
            .occlude()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .max_w(px(360.0))
            .mx(px(12.0))
            .p(px(12.0))
            .rounded(px(12.0))
            .bg(p.alias_bg_layer_3)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .on_mouse_down_out(cx.listener(|hero, _, _, cx| hero.forget_microphone_notice(cx)))
            .child(local_copy(text, cx))
            .children(opens)
            .children(sets_up);
        let seat = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(relative(1.0))
            .pb(px(8.0))
            .flex()
            .justify_center()
            .child(card);
        Some(gpui::deferred(seat).with_priority(2).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point, size};

    #[test]
    fn every_text_has_all_languages() {
        for table in [NEEDS, READY, OPEN, ON_MAC, ELSEWHERE, SET_UP, REFUSED] {
            let mut languages: Vec<_> = table
                .iter()
                .map(|(locale, _)| format!("{locale:?}"))
                .collect();
            languages.sort();
            languages.dedup();
            assert_eq!((table.len(), languages.len()), (8, 8), "{:?}", table[0]);
        }
    }

    #[test]
    fn safaris_menu_is_named_in_safari_on_a_phone_alone() {
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";
        let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15";
        assert!(is_mobile_safari(
            &format!("{iphone} Version/26.1 Mobile/15E148 Safari/604.1"),
            true
        ));
        assert!(is_mobile_safari(iphone, true), "an icon on the Home Screen");
        assert!(!is_mobile_safari(
            &format!("{iphone} CriOS/143.0 Mobile/15E148 Safari/604.1"),
            true
        ));
        assert!(is_mobile_safari(mac, true) && !is_mobile_safari(mac, false));
        assert!(!is_mobile_safari(
            "Mozilla/5.0 (Linux; Android 16) Chrome/143.0 Mobile Safari/537.36",
            true
        ));
    }

    #[test]
    fn only_the_hosts_own_answer_offers_the_address() {
        let answer = |status: u16, body: &str| Ok((status, body.to_owned()));
        assert_eq!(state_of(answer(200, r#"{"state":"ready"}"#)), State::Ready);
        assert_eq!(
            state_of(answer(200, r#"{"state":"unserved"}"#)),
            State::OnMac
        );
        // Another Host answers an unknown path with its page.
        assert_eq!(state_of(answer(200, "<html></html>")), State::Elsewhere);
        assert_eq!(state_of(answer(404, "")), State::Elsewhere);
        assert_eq!(state_of(Err("no connection".into())), State::Elsewhere);
        let link = r#"{"url":"https://mac.example.ts.net/gpui/phone?code=a"}"#;
        assert!(link_of(answer(200, link)).is_some());
        assert!(link_of(answer(409, link)).is_none());
        assert!(link_of(answer(200, r#"{"url":"javascript:alert(1)"}"#)).is_none());
    }

    #[gpui::test]
    fn a_page_without_encryption_says_so_for_both_buttons_and_the_notice_goes(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        cx.simulate_resize(size(px(400.0), px(800.0)));
        cx.run_until_parked();
        platform::PRETEND_INSECURE.set(true);
        let shown = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            // The bounds of an element that is gone stay in the test's window.
            chat.read_with(cx, |chat, _| chat.microphone_notice.state)?;
            cx.debug_bounds("microphone-notice")
        };
        let press_dictation = |cx: &mut VisualTestContext| {
            chat.update_in(cx, |chat, window, cx| {
                chat.voice_event(
                    dsh_experimental_client_ui_voice_input::units::u077a::VoiceInputEvent::Trigger,
                    window,
                    cx,
                );
            });
        };
        press_dictation(cx);
        assert!(shown(cx).is_some(), "dictation");
        cx.executor().advance_clock(HOLD);
        assert!(shown(cx).is_none(), "it goes by itself");

        chat.update_in(cx, |chat, window, cx| chat.voice_clicked(window, cx));
        let card = shown(cx).expect("voice call");
        assert!(
            !chat.read_with(cx, |chat, _| chat.in_voice_call()),
            "no call starts"
        );
        cx.simulate_click(card.center(), Modifiers::default());
        assert!(shown(cx).is_some(), "a press on it keeps it");
        for state in [State::Ready, State::OnMac] {
            chat.update(cx, |chat, cx| chat.show_microphone_notice(state, cx));
            let card = shown(cx).unwrap();
            assert!(
                card.left() >= px(0.0) && card.right() <= px(400.0) && card.top() > px(0.0),
                "{state:?} fits a phone: {card:?}"
            );
        }
        cx.simulate_click(point(px(200.0), px(20.0)), Modifiers::default());
        assert!(shown(cx).is_none(), "a press elsewhere takes it away");

        press_dictation(cx);
        assert!(shown(cx).is_some());
        chat.update_in(cx, |chat, window, cx| {
            chat.open_panel(super::super::pages::Panel::Trash, window, cx)
        });
        assert!(
            chat.read_with(cx, |chat, _| chat.microphone_notice.state.is_none()),
            "another page"
        );

        platform::PRETEND_INSECURE.set(false);
        chat.update_in(cx, |chat, window, cx| {
            assert!(!chat.needs_secure_page(window, cx))
        });
    }
}
