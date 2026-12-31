//! How much of the page the text of the message box may take.
//!
//! The box holds up to fourteen lines and scrolls beyond that. A low window has
//! no room for so many beside the title, the attached files and the buttons, so
//! the text gets what they leave.

use std::{cell::Cell, rc::Rc};

use dsh_client_ui_core::layout::metrics::composer::TEXT_MAX_HEIGHT;
use gpui::{Context, IntoElement, Styled, Window, canvas};

use super::Hero;

/// Three lines: the text never gets less, however low the window is.
const LEAST_TEXT: f32 = 72.0;
/// What a chat keeps in view above its message box.
const LEAST_TRANSCRIPT: f32 = 48.0;

/// What stands beside the text on each page, as last drawn.
#[derive(Default)]
pub(super) struct TextRoom {
    start: Rc<Cell<f32>>,
    chat: Rc<Cell<f32>>,
}

/// The most height that the text may take in a window `window` high, of which
/// `beside` goes to everything else. `wanted` is its limit in a high window.
fn limit(window: f32, beside: f32, wanted: f32) -> f32 {
    wanted.min((window - beside).max(LEAST_TEXT))
}

impl Hero {
    fn beside_text_height(&self) -> &Rc<Cell<f32>> {
        if self.conversing() {
            &self.text_room.chat
        } else {
            &self.text_room.start
        }
    }

    /// The text's greatest height in this window. `wanted` is what a plugin
    /// asks for. `None` leaves the message box its own limit.
    pub(super) fn text_limit(&self, wanted: Option<f32>, window: &Window) -> Option<f32> {
        let most = wanted.unwrap_or(TEXT_MAX_HEIGHT);
        let height = window.viewport_size().height.into();
        let limit = limit(height, self.beside_text_height().get(), most);
        if limit < most { Some(limit) } else { wanted }
    }

    /// Gives the message box the room of the window drawn now. Nothing else
    /// tells it when the window or what stands beside the text changes.
    pub(super) fn fit_text(&self, window: &Window, cx: &mut Context<Self>) {
        if dsh_ui_prelude::touch::is() {
            return;
        }
        let wanted = self
            .composer_restyle
            .as_ref()
            .and_then(|style| style.text_max_height(window.viewport_size().height.into()));
        let now = self.text_limit(wanted, window).unwrap_or(TEXT_MAX_HEIGHT);
        if (self.composer.read(cx).text_limit() - now).abs() > 0.5 {
            self.sync_composer(window, cx);
        }
    }

    /// Placed last in the block that holds the message box: notes how much of
    /// the window goes to everything but the text. `above` is the space over
    /// the block that has to stay.
    pub(super) fn measure_beside_text(
        &self,
        above: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let known = self.beside_text_height().clone();
        let composer = self.composer.clone();
        let hero = cx.weak_entity();
        canvas(
            move |block, window, cx| {
                let Some(text) = composer.read(cx).text_height() else {
                    return;
                };
                let beside = above + f32::from(block.size.height - text);
                if (known.replace(beside) - beside).abs() > 0.5 {
                    window.defer(cx, move |_, cx| {
                        let _ = hero.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// What a chat keeps over the block with its message box.
    pub(super) fn above_message_box(&self) -> f32 {
        let header = if self.embedded() {
            0.0
        } else {
            super::chat::HEADER_HEIGHT
        };
        header + LEAST_TRANSCRIPT
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px, size};

    use super::super::{
        Hero,
        attachments::{Attachment, Upload},
    };

    const LONG: usize = 40;

    fn hero(cx: &mut TestAppContext) -> (Entity<Hero>, &mut VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        cx.add_window_view(|window, cx| Hero::new_before_host(window, cx))
    }

    /// Draws until what opens in the message box has opened.
    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        let now = gpui::Instant::now();
        for step in 1..=12 {
            gpui::at_test_frame(now + Duration::from_millis(step * 100), || {
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear();
                });
            });
            cx.run_until_parked();
        }
    }

    fn write(chat: &Entity<Hero>, lines: usize, picture: bool, cx: &mut VisualTestContext) {
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.draft = vec!["a line of a long prompt"; lines].join("\n");
            chat.turn.draft_revision += 1;
            chat.turn.attachments.clear();
            if picture {
                let file =
                    crate::platform::file_from_bytes("photo.txt", "text/plain", vec![0]).unwrap();
                chat.turn.attachments.push(Attachment {
                    state: Upload::Ready("photo".to_owned()),
                    ..Attachment::queued(file)
                });
            }
            chat.sync_composer(window, cx);
            cx.notify();
        });
        settle(cx);
    }

    fn seen(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
        cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"))
    }

    /// The buttons under a long draft can be seen and pressed in any window,
    /// and so can what stands above it.
    #[gpui::test]
    fn a_long_draft_leaves_its_buttons_in_the_window(cx: &mut TestAppContext) {
        let (chat, cx) = hero(cx);
        let mut wrong = Vec::new();
        for started in [false, true] {
            chat.update_in(cx, |chat, _, _| {
                chat.turn.session = started.then(|| "chat".to_owned());
                chat.turn.opening = started;
            });
            for picture in [false, true] {
                for height in [1100.0, 820.0, 700.0, 600.0, 540.0, 460.0] {
                    cx.simulate_resize(size(px(1100.0), px(height)));
                    write(&chat, LONG, picture, cx);
                    let card = seen(cx, "composer-card");
                    let send = seen(cx, "composer-primary");
                    let text = seen(cx, "composer-input-surface").size.height;
                    let row = format!(
                        "chat {started}, picture {picture}, window {height}: box {:?} to {:?}, button to {:?}, text {text:?}",
                        card.top(),
                        card.bottom(),
                        send.bottom()
                    );
                    println!("{row}");
                    // The header, and on the start page the title and its row.
                    let above = if started { 76.0 } else { 40.0 + 90.0 };
                    let fits = card.top() >= px(above) && card.bottom() <= px(height);
                    // A high window leaves the text its fourteen lines.
                    let full = height < 700.0 || text == px(336.0);
                    if !fits || !full || send.bottom() > card.bottom() {
                        wrong.push(row);
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The start page stays in the middle of the window while the draft grows,
    /// and gives the room back when it shrinks.
    #[gpui::test]
    fn the_start_page_grows_around_its_middle(cx: &mut TestAppContext) {
        let (chat, cx) = hero(cx);
        cx.simulate_resize(size(px(1100.0), px(900.0)));
        write(&chat, 1, false, cx);
        let short = seen(cx, "start-message-box");
        write(&chat, 9, false, cx);
        let long = seen(cx, "start-message-box");
        let grown = long.size.height - short.size.height;
        assert!(grown > px(100.0), "{short:?} {long:?}");
        let up = short.top() - long.top();
        assert!((up - grown / 2.0).abs() <= px(1.0), "{short:?} {long:?}");
        write(&chat, 1, false, cx);
        assert_eq!(seen(cx, "start-message-box"), short);
    }

    /// The text gets its room back when the window grows, without any typing.
    #[gpui::test]
    fn a_higher_window_shows_more_of_the_draft(cx: &mut TestAppContext) {
        let (chat, cx) = hero(cx);
        cx.simulate_resize(size(px(1100.0), px(460.0)));
        write(&chat, LONG, true, cx);
        let low = seen(cx, "composer-input-surface").size.height;
        assert!(low < px(336.0) && low >= px(72.0), "{low:?}");
        cx.simulate_resize(size(px(1100.0), px(900.0)));
        settle(cx);
        assert_eq!(seen(cx, "composer-input-surface").size.height, px(336.0));
    }

    #[test]
    fn the_text_gets_what_the_rest_leaves() {
        assert_eq!(super::limit(1000.0, 250.0, 336.0), 336.0);
        assert_eq!(super::limit(500.0, 250.0, 336.0), 250.0);
        assert_eq!(super::limit(200.0, 250.0, 336.0), super::LEAST_TEXT);
        assert_eq!(
            super::limit(200.0, 250.0, 40.0),
            40.0,
            "a plugin's own limit"
        );
    }
}
