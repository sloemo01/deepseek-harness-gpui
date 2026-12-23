//! Selection quotes: the transcript Quote action, composer quote chips, prompt
//! serialization and sent-message excerpts.
//!
//! Port of the `message-quotes` browser plugin and the seams it registers on:
//! the `conversation.chat.text-interaction` slot (admission and the floating
//! pill), the composer editor's `insertQuote` / `removeQuote`, and the
//! `conversation.user.text.node` rule that renders Markdown blockquote runs as
//! inert excerpts. The package's behaviour library is reused from
//! `dsh-session-message-quotes` (`quote-text`, dictionaries, quote mark).

use std::cell::RefCell;
use std::rc::Rc;

use dsh_experimental_client_ui_forge::units::u051c::mount::next_quote_index;
use dsh_session_message_quotes::units::u042b::message_quote_ranges;
use dsh_ui_prelude::ActiveTheme;
use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, IntoElement, InteractiveElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};

use super::Hero;

mod chip;
mod draft;
mod rule;
mod selection;
mod serialize;

pub(super) use draft::QuoteAnchor;
pub(super) use draft::{reanchor, unsent};
#[cfg(test)]
pub(super) use draft::insert;
pub(super) use selection::Target;
pub(super) use serialize::serialize_draft_prompt;

/// The text-interaction surface state: the admitted target, the dismissal key
/// and the transcript bounds placement is measured against.
pub(super) struct SelectionState {
    target: Option<Target>,
    /// Selection the action stays closed for after a dismissal
    /// (`row`, clamped text).
    dismissed: Option<(usize, String)>,
    /// Bounds of the transcript text area, recorded while it paints.
    pub(super) layer: Rc<RefCell<Bounds<gpui::Pixels>>>,
    /// Whether the composer's accessory chip row is installed.
    chips_shown: bool,
}

impl Default for SelectionState {
    fn default() -> Self {
        Self {
            target: None,
            dismissed: None,
            layer: Rc::default(),
            chips_shown: false,
        }
    }
}

impl Hero {
    /// Re-read the transcript selection after a press, drag or keyboard
    /// extension, admitting the Quote action for a selection inside one row.
    pub(super) fn selection_changed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.turn.selection.selected_rows();
        let session = self.turn.session.clone();
        let (removed, continuable) = self.quote_writability();
        let admitted = session.and_then(|session| {
            let target = selection::admit(&rows, &session, removed, continuable)?;
            Some((target.row, target.text.clone(), target))
        });
        self.selection_quotes.target = match admitted {
            Some((row, text, target)) => {
                if self.selection_quotes.dismissed.as_ref() == Some(&(row, text)) {
                    None
                } else {
                    self.selection_quotes.dismissed = None;
                    Some(target)
                }
            }
            None => None,
        };
        cx.notify();
    }

    /// The two session facts the oracle reads off the binding snapshot:
    /// `removed`, and whether a subagent run is continuable.
    fn quote_writability(&self) -> (bool, Option<bool>) {
        let Some(id) = self.turn.session.as_deref() else {
            return (true, None);
        };
        let continuable = self
            .subagents
            .address_of(id)
            .map(|address| address.mode == dsh_client_ui_subagent::units::u156a::SubagentMode::Continuable);
        (self.sessions.removed.contains(id), continuable)
    }

    /// Whether the open session admits a quote action at all.
    fn quote_session_writable(&self) -> bool {
        match self.turn.session.as_deref() {
            Some(id) => !self.sessions.removed.contains(id)
                && self
                    .subagents
                    .address_of(id)
                    .is_none_or(|address| address.mode == dsh_client_ui_subagent::units::u156a::SubagentMode::Continuable),
            None => false,
        }
    }

    /// Close the action; the current clamped selection stays closed.
    pub(super) fn dismiss_quote_action(&mut self, cx: &mut Context<Self>) {
        if self.selection_quotes.target.take().is_some() {
            if let Some(rows) = selection::selected(&self.turn.selection) {
                self.selection_quotes.dismissed = Some(rows);
            }
            cx.notify();
        }
    }

    /// Whether the action is open; Escape closes it before anything else.
    pub(super) fn quote_action_open(&self) -> bool {
        self.selection_quotes.target.is_some()
    }

    /// The click behavior of the oracle action (`activate`): read the text,
    /// dismiss when it vanished, insert, and only then clear and dismiss.
    pub(super) fn activate_quote_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.turn.session.clone();
        let Some(target) = self.selection_quotes.target.clone() else {
            self.dismiss_quote_action(cx);
            return;
        };
        if session.as_deref() != Some(target.session.as_str()) {
            self.dismiss_quote_action(cx);
            return;
        }
        // `readText()` was captured at admission: a native press on the pill
        // clears the transcript selection before the click is delivered.
        if !self.insert_quote(&target.text, window, cx) {
            return;
        }
        self.turn.selection.clear();
        self.selection_quotes.target = None;
        cx.notify();
    }

    /// Insert one quote at the composer caret and focus the composer.
    pub(super) fn insert_quote(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.trim().is_empty() {
            return false;
        }
        let caret = self
            .composer
            .read(cx)
            .editor()
            .read(cx)
            .draft()
            .caret()
            .min(self.turn.draft.len());
        draft::insert(&mut self.turn.quotes, caret, text);
        self.sync_quote_chips(cx);
        self.focus_composer(window, cx);
        cx.notify();
        true
    }

    /// Quote `text` under the name `label` after the message written so far.
    fn quote_at_end(&mut self, label: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let end = self.turn.draft.len();
        draft::insert_named(&mut self.turn.quotes, end, text.to_owned(), Some(label.to_owned()));
        self.sync_quote_chips(cx);
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// Quote what an empty conversation is about, unless a message is already
    /// being written.
    pub(super) fn quote_first(&mut self, label: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.conversing() && self.turn.draft.trim().is_empty() && self.turn.quotes.is_empty() {
            self.quote_at_end(label, text, window, cx);
        }
    }

    /// Quote a numbered section at the caret, after the sections of the same
    /// `heading` the message already has. Returns whether the chat takes it.
    pub(super) fn quote_numbered(&mut self, label: String, heading: &str, write: impl FnOnce(usize) -> String, cx: &mut Context<Self>) -> bool {
        if !self.quote_session_writable() {
            return false;
        }
        let number = next_number(&self.turn.draft, &self.turn.quotes, heading);
        let caret = self.composer.read(cx).editor().read(cx).draft().caret().min(self.turn.draft.len());
        draft::insert_named(&mut self.turn.quotes, caret, write(number), Some(label));
        self.sync_quote_chips(cx);
        cx.notify();
        true
    }

    /// Quote what a changes tab of this chat asks for at the caret, and tell the
    /// tab whether that worked.
    pub(super) fn quote_changes(
        &mut self,
        view: &gpui::Entity<super::changes_view::ChangesView>,
        quote: &super::changes_view::Quote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use super::changes_view::Quote;
        use super::forge_panel::{self, Source};
        let (own, url) = {
            let view = view.read(cx);
            let url = match view.source() {
                Source::Change(url) => url.clone(),
                Source::Local(_) => String::new(),
            };
            (view.session_id() == self.turn.session.as_deref(), url)
        };
        let write = |number| quote.text(&url, number);
        let taken = own && self.quote_numbered(quote.label(), quote.heading(), write, cx);
        if taken {
            // The press that quoted gives the files the keyboard afterwards.
            cx.defer_in(window, |hero, window, cx| hero.focus_composer(window, cx));
        }
        match quote {
            Quote::Lines { lines, record } => {
                view.update(cx, |view, cx| view.lines_quoted(lines, *record, taken, cx));
            }
            Quote::Thread { .. } if !taken => {
                let text = forge_panel::copy(cx).t("thread.inputFailed");
                self.show_warning_toast(text, window, cx);
            }
            Quote::Thread { .. } => {}
        }
    }

    /// Replace the message being written with `prompt` and a quote after it.
    pub(super) fn suggest(&mut self, prompt: &str, label: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.put_message((prompt.to_owned(), Vec::new()), window, cx);
        self.quote_at_end(label, text, window, cx);
    }

    /// Take the message being written, with its quotes.
    pub(super) fn take_message(&mut self) -> (String, Vec<QuoteAnchor>) {
        (std::mem::take(&mut self.turn.draft), std::mem::take(&mut self.turn.quotes))
    }

    /// Write a message in place of the one being written.
    pub(super) fn put_message(&mut self, (text, quotes): (String, Vec<QuoteAnchor>), window: &mut Window, cx: &mut Context<Self>) {
        self.turn.draft = text;
        self.turn.quotes = quotes;
        self.turn.draft_revision += 1;
        self.sync_quote_chips(cx);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Remove the chip at `index`; false when it is already gone.
    pub(super) fn remove_quote(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        if index >= self.turn.quotes.len() {
            return false;
        }
        self.turn.quotes.remove(index);
        self.sync_quote_chips(cx);
        cx.notify();
        true
    }

    /// Files and quotes of the message, which can be sent without any text.
    pub(super) fn beside_text(&self) -> usize {
        self.turn.attachments.len() + self.turn.quotes.len()
    }

    /// Mount the composer's quote chip row while the draft has quotes, and
    /// unmount it otherwise so an empty row takes no space in the card.
    pub(super) fn sync_quote_chips(&mut self, cx: &mut Context<Self>) {
        let shown = !self.turn.quotes.is_empty();
        if shown != self.selection_quotes.chips_shown {
            self.selection_quotes.chips_shown = shown;
            let renderer: Option<Rc<dyn Fn(&App) -> AnyElement>> = shown.then(|| {
                let hero = cx.weak_entity();
                Rc::new(move |cx: &App| accessory_row(&hero, cx)) as Rc<dyn Fn(&App) -> AnyElement>
            });
            self.composer
                .update(cx, |input, cx| input.set_accessory_renderer(renderer, cx));
        }
        let count = self.beside_text();
        self.composer.update(cx, |input, cx| input.set_attachment_count(count, cx));
    }

    /// The floating `quote.add` action, above or below the selection it was
    /// admitted for.
    pub(super) fn quote_action(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.selection_quotes.target.as_ref()?;
        if self.turn.session.as_deref() != Some(target.session.as_str())
            || !self.quote_session_writable()
        {
            return None;
        }
        let layer = *self.selection_quotes.layer.borrow();
        let label = dsh_session_message_quotes::units::u042b::quote_add_copy(
            cx.global::<dsh_ui_prelude::Catalog>().locale(),
        );
        let width = super::md::line_width(label, selection::ACTION_FONT_SIZE, FontWeight(400.0), cx)
            + 2.0 * selection::ACTION_PADDING_X;
        let height = selection::ACTION_LINE_HEIGHT + 2.0 * selection::ACTION_PADDING_Y;
        let (left, top) = selection::place(target.bounds, layer, (width, height))?;
        let theme = cx.theme();
        let p = theme.palette;
        let hover = p.alias_button_floating_hover;
        Some(
            div()
                .id("quote-selection-action")
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .h(px(height))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .rounded(px(selection::ACTION_RADIUS))
                .bg(p.alias_button_floating_fill)
                .shadow(theme.elevation_panel(p.alias_border_l3))
                .text_color(p.alias_label_primary)
                .text_size(px(selection::ACTION_FONT_SIZE))
                .line_height(px(selection::ACTION_LINE_HEIGHT))
                .font_weight(FontWeight(400.0))
                .hover(move |style| style.bg(hover))
                .on_click(cx.listener(|hero, _event, window, cx| {
                    cx.stop_propagation();
                    hero.activate_quote_action(window, cx);
                }))
                .child(SharedString::from(label))
                .into_any_element(),
        )
    }
}

/// One sent message's text, with blockquote runs rendered as inert excerpts
/// (oracle `conversation.user.text.node` slot, key `quote`, priority 100).
///
/// The rule has order -10, so it runs before other user-text rules: quote runs
/// become excerpt chips, and a run of two or more newlines beside a quote
/// displays as one space plus a line break per further newline.
pub(super) fn render_user(
    text: &str,
    session: Option<&str>,
    id: &str,
    open: super::md::OpenPath,
    cx: &App,
) -> AnyElement {
    let ranges = message_quote_ranges(text);
    if ranges.is_empty() {
        return chip::references(text, session, id, open, cx);
    }
    let nodes = rule::nodes(text, &ranges);
    chip::user_text(text, &nodes, session, id, open, cx)
}

/// The composer's quote chips, rendered in the input card's accessory row
/// above the draft.
pub(super) fn accessory_row(hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let quotes = hero
        .read_with(cx, |hero, _| {
            hero.turn
                .quotes
                .iter()
                .map(|quote| (quote.text.clone(), quote.label.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if quotes.is_empty() {
        return div().id("composer-quotes").into_any_element();
    }
    div()
        .id("composer-quotes")
        .debug_selector(|| "composer-quotes".into())
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .w_full()
        .min_w_0()
        .pb(px(4.0))
        .children(chip::composer_chips(quotes, hero, cx))
        .into_any_element()
}

/// One more than the largest number a section of `heading` has in the message.
fn next_number(draft: &str, quotes: &[QuoteAnchor], heading: &str) -> usize {
    let texts = quotes.iter().map(|quote| quote.text.as_str()).chain([draft]);
    let largest = texts.map(|text| next_quote_index(text, heading)).max();
    largest.map_or(1, |next| next as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext, px, size};

    /// A blank chat in a window, for quotes that need the real composer.
    fn chat(cx: &mut TestAppContext) -> (gpui::Entity<Hero>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(size(px(900.0), px(700.0)));
        cx.run_until_parked();
        (chat, cx)
    }

    fn local_quote() -> crate::app::changes_view::Quote {
        use dsh_experimental_client_ui_forge::units::u044::types::DiffSide;
        use dsh_experimental_client_ui_forge::units::u048a::review::{
            ReviewComment, ReviewSelection, ReviewSource,
        };
        crate::app::changes_view::Quote::Lines {
            lines: Box::new(ReviewSelection {
                source: ReviewSource::Local {
                    scope: "branch".into(),
                    base: Some("main".into()),
                    base_ref: None,
                    commits: None,
                    head: None,
                },
                comment: ReviewComment {
                    path: "src/greet.ts".into(),
                    side: DiffSide::R,
                    start_line: 4,
                    end_line: 5,
                    hunk: "@@ -3,3 +3,4 @@".into(),
                    body: "why".into(),
                },
            }),
            record: None,
        }
    }

    /// A local line quote reaches the chat's input: chip, section number, and
    /// the composer takes the focus.
    #[gpui::test]
    fn local_lines_are_quoted_into_the_chats_input(cx: &mut TestAppContext) {
        use crate::app::changes_view::ChangesView;
        use crate::app::forge_panel::{ForgePanel, Scope, Source};
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("s1".into());
            let panel = cx.new(|cx| ForgePanel::watch("s1".into(), cx));
            let owner = cx.entity().downgrade();
            let view = cx.new(|cx| {
                ChangesView::of_session(Source::Local(Scope::Branch), panel, owner, window, cx)
            });
            window.blur();
            let quote = local_quote();
            chat.quote_changes(&view, &quote, window, cx);
            assert_eq!(chat.turn.quotes.len(), 1);
            let first = &chat.turn.quotes[0];
            assert_eq!(first.label.as_deref(), Some("greet.ts R4–5"));
            assert!(first.text.starts_with(
                "## User Comment 1\nFile: src/greet.ts\nSide: R\nLines: 4-5\nSource: Local (branch)\nBase: main\n"
            ));
            assert!(first.text.ends_with("Comment:\nwhy"));
            chat.quote_changes(&view, &quote, window, cx);
            assert_eq!(chat.turn.quotes.len(), 2);
            assert_eq!(chat.turn.quotes[1].label.as_deref(), Some("greet.ts R4–5"));
            assert!(chat.turn.quotes[1].text.starts_with("## User Comment 2\n"));
        });
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            assert!(chat.composer_focused(window, cx));
        });
        assert!(cx.debug_bounds("composer-quotes").is_some());
        assert!(cx.debug_bounds("composer-quote-0").is_some());
        assert!(cx.debug_bounds("composer-quote-1").is_some());
    }

    /// The create-change-request action appends its prompt after any draft,
    /// focuses the input, and reports a failure when there is no Session.
    #[gpui::test]
    fn create_change_request_appends_its_prompt(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("s1".into());
            chat.turn.draft = "existing".into();
            chat.turn.draft_revision = 1;
            chat.prompt_create_change_request(window, cx);
            assert_eq!(
                chat.turn.draft,
                "existing\nCreate a change request for the changes of this Session"
            );
            assert_eq!(chat.turn.draft_revision, 2);
        });
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            assert!(chat.composer_focused(window, cx));
            chat.turn.session = None;
            chat.turn.draft = "keep".into();
            chat.turn.draft_revision = 2;
            chat.prompt_create_change_request(window, cx);
            assert_eq!(chat.turn.draft, "keep");
            assert!(chat.toast.is_some(), "the failure is shown as a toast");
        });
    }

    #[test]
    fn a_section_is_numbered_after_those_in_quotes_and_text() {
        let heading = dsh_experimental_client_ui_forge::units::u051c::mount::REVIEW_THREAD_HEADING;
        assert_eq!(next_number("", &[], heading), 1);
        let mut quotes = Vec::new();
        draft::insert(&mut quotes, 0, "## Review Thread 2\nFile: a".into());
        draft::insert(&mut quotes, 0, "#41 Greet people".into());
        assert_eq!(next_number("Look at these", &quotes, heading), 3);
        assert_eq!(next_number("> ## Review Thread 4", &quotes, heading), 5);
    }
    use dsh_session_message_quotes::units::u042b::SessionWritability;

    #[test]
    fn quote_writability_mirrors_the_oracle_admission() {
        assert!(
            SessionWritability {
                removed: false,
                subagent_continuable: None,
            }
            .writable()
        );
        assert!(
            !SessionWritability {
                removed: true,
                subagent_continuable: None,
            }
            .writable()
        );
        assert!(
            !SessionWritability {
                removed: false,
                subagent_continuable: Some(false),
            }
            .writable()
        );
    }

    #[test]
    fn localised_quote_label_covers_every_language() {
        use dsh_ui_prelude::Locale;
        for locale in [
            Locale::Zh,
            Locale::En,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            assert!(
                !dsh_session_message_quotes::units::u042b::quote_add_copy(locale).is_empty(),
                "{locale:?}"
            );
        }
    }
}
