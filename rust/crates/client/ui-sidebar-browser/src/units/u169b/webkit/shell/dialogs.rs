//! `alert`, `confirm` and `prompt` of the page that owns the window, as a sheet
//! of that window. The page's scripts stand still until it is answered, so
//! every way out answers: the sheet, the page going, and the window closing.
//! Whatever is not answered by the person is answered as Cancel.

use std::rc::Rc;
use std::time::{Duration, Instant};

use block::RcBlock;

use super::*;

/// What a sheet says beside the page's own words.
pub struct DialogWords {
    pub title: String,
    pub ok: String,
    pub cancel: String,
    pub silence: String,
}

enum Kind {
    Alert,
    Confirm,
    /// With the text its field starts with.
    Prompt(String),
}

/// WebKit's block for the answer. WebKit stops the application when one is
/// never called, so letting go of it answers "cancel".
enum Answer {
    Alert(Option<RcBlock<(), ()>>),
    Confirm(Option<RcBlock<(BOOL,), ()>>),
    Prompt(Option<RcBlock<(id,), ()>>),
}

impl Answer {
    unsafe fn new(kind: &Kind, block: *const c_void) -> Self {
        let block = block.cast_mut();
        unsafe {
            match kind {
                Kind::Alert => Self::Alert(Some(RcBlock::copy(block.cast()))),
                Kind::Confirm => Self::Confirm(Some(RcBlock::copy(block.cast()))),
                Kind::Prompt(_) => Self::Prompt(Some(RcBlock::copy(block.cast()))),
            }
        }
    }

    fn give(&mut self, accepted: bool, text: id) {
        unsafe {
            match self {
                Self::Alert(block) => {
                    if let Some(block) = block.take() {
                        block.call(());
                    }
                }
                Self::Confirm(block) => {
                    if let Some(block) = block.take() {
                        block.call((if accepted { YES } else { NO },));
                    }
                }
                Self::Prompt(block) => {
                    if let Some(block) = block.take() {
                        block.call((if accepted { text } else { nil },));
                    }
                }
            }
        }
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.give(false, nil);
    }
}

/// A sheet on screen. `asker` tells the application when it is gone.
struct Waiting {
    answer: Answer,
    _asker: async_channel::Sender<()>,
}

pub(super) struct Open {
    alert: StrongPtr,
    window: StrongPtr,
    waiting: Rc<RefCell<Option<Waiting>>>,
}

/// A second question this soon is offered to be the last.
const SOON: Duration = Duration::from_secs(10);
/// So is every one after this many.
const MANY: u16 = 5;

/// What the page has asked so far. It lasts as long as the page's view: a
/// reload must not give a page its voice back.
#[derive(Clone, Copy, Default)]
pub(super) struct Asked {
    count: u16,
    last: Option<Instant>,
    silenced: bool,
}

impl Asked {
    /// Whether the person is offered to hear no more. `pressed` is their last
    /// press in the page: a question that follows one is no surprise.
    fn offers(&self, now: Instant, pressed: Option<Instant>) -> bool {
        self.last.is_some_and(|last| {
            self.count >= MANY || now.duration_since(last) <= SOON || pressed.is_none_or(|at| at <= last)
        })
    }

    fn answered(&mut self, now: Instant, silenced: bool) {
        self.count = self.count.saturating_add(1);
        self.last = Some(now);
        self.silenced |= silenced;
    }
}

/// Longest text a sheet shows. A longer one would push its buttons off the
/// screen.
const LETTERS: usize = 1000;
const LINES: usize = 12;

fn shown(message: &str) -> String {
    let mut text = String::new();
    for (at, line) in message.lines().enumerate() {
        if at == LINES {
            return text + "\n…";
        }
        if at > 0 {
            text.push('\n');
        }
        for letter in line.chars().filter(|letter| !letter.is_control()) {
            if text.chars().count() == LETTERS {
                return text + "…";
            }
            text.push(letter);
        }
    }
    text
}

/// A question of the page, for the application to show. Dropped, the page
/// hears "cancel".
pub struct Dialog {
    answer: Answer,
    kind: Kind,
    message: String,
    delegate: StrongPtr,
    view: StrongPtr,
}

impl Dialog {
    /// Shows it as a sheet. What this returns closes when the sheet is gone.
    pub fn show(self, words: &DialogWords) -> async_channel::Receiver<()> {
        let (asker, gone) = async_channel::bounded(1);
        let Self { answer, kind, message, delegate, view } = self;
        unsafe {
            // Time has passed since the page asked.
            let Some(desk) = desk_of(&**delegate).filter(|desk| desk.can_ask(*view)) else { return gone };
            let window: id = msg_send![*view, window];
            let alert = StrongPtr::new(msg_send![class!(NSAlert), new]);
            // A page waiting for its answer does not keep the application open.
            let sheet: id = msg_send![*alert, window];
            let _: () = msg_send![sheet, setPreventsApplicationTerminationWhenModal: NO];
            let _: () = msg_send![*alert, setMessageText: ns_string(&words.title)];
            let _: () = msg_send![*alert, setInformativeText: ns_string(&shown(&message))];
            let _: id = msg_send![*alert, addButtonWithTitle: ns_string(&words.ok)];
            if !matches!(kind, Kind::Alert) {
                let cancel: id = msg_send![*alert, addButtonWithTitle: ns_string(&words.cancel)];
                let _: () = msg_send![cancel, setKeyEquivalent: ns_string("\u{1b}")];
            }
            let field = match &kind {
                Kind::Prompt(text) => {
                    let field: id = msg_send![class!(NSTextField), alloc];
                    let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(230., 24.));
                    let field = StrongPtr::new(msg_send![field, initWithFrame: frame]);
                    let _: () = msg_send![*field, setStringValue: ns_string(text)];
                    let _: () = msg_send![*alert, setAccessoryView: *field];
                    let _: () = msg_send![sheet, setInitialFirstResponder: *field];
                    Some(field)
                }
                _ => None,
            };
            let offered = desk.asked.get().offers(Instant::now(), desk.act.get().at());
            if offered {
                let _: () = msg_send![*alert, setShowsSuppressionButton: YES];
                let silence: id = msg_send![*alert, suppressionButton];
                let _: () = msg_send![silence, setTitle: ns_string(&words.silence)];
            }

            let waiting = Rc::new(RefCell::new(Some(Waiting { answer, _asker: asker })));
            let taken = waiting.clone();
            let (asked, sheet) = (delegate.clone(), alert.clone());
            let block = ConcreteBlock::new(move |response: isize| {
                // Taken already when the page went before the sheet.
                let Some(mut waiting) = taken.borrow_mut().take() else { return };
                if let Some(desk) = desk_of(&**asked) {
                    let silenced = offered && {
                        let silence: id = msg_send![*sheet, suppressionButton];
                        let state: isize = msg_send![silence, state];
                        state == 1
                    };
                    let mut before = desk.asked.get();
                    before.answered(Instant::now(), silenced);
                    desk.asked.set(before);
                    stop_watching(*asked);
                    drop(desk.dialog.take());
                }
                let text: id = field.as_ref().map_or(nil, |field| msg_send![**field, stringValue]);
                // NSAlertFirstButtonReturn
                waiting.answer.give(response == 1000, text);
            })
            .copy();
            desk.dialog.replace(Some(Open { alert: alert.clone(), window: StrongPtr::retain(window), waiting }));
            let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![center, addObserver: *delegate selector: sel!(dshWindowCloses:) name: ns_string(WINDOW_CLOSES) object: window];
            let _: () = msg_send![*alert, beginSheetModalForWindow: window completionHandler: &*block];
        }
        gone
    }
}

const WINDOW_CLOSES: &str = "NSWindowWillCloseNotification";

unsafe fn stop_watching(delegate: id) {
    unsafe {
        let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
        let nothing: id = nil;
        let _: () = msg_send![center, removeObserver: delegate name: ns_string(WINDOW_CLOSES) object: nothing];
    }
}

unsafe fn desk_of(delegate: &Object) -> Option<&Desk> {
    unsafe { delegate_ref(delegate) }.and_then(|state| state.desk.as_ref())
}

impl Desk {
    /// Whether a sheet can go up for `view`: a page out of sight must not wait
    /// for an answer nobody can give.
    unsafe fn can_ask(&self, view: id) -> bool {
        unsafe {
            let window: id = msg_send![view, window];
            self.serves() && !self.asked.get().silenced && self.dialog.borrow().is_none() && window != nil && {
                let visible: BOOL = msg_send![window, isVisible];
                let small: BOOL = msg_send![window, isMiniaturized];
                visible == YES || small == YES
            }
        }
    }

    /// Answer the open sheet with "cancel" and take it down.
    pub(in super::super) fn dismiss(&self) {
        let Some(open) = self.dialog.take() else { return };
        drop(open.waiting.borrow_mut().take());
        unsafe {
            let sheet: id = msg_send![*open.alert, window];
            let _: () = msg_send![*open.window, endSheet: sheet];
        }
    }
}

pub(super) fn add(decl: &mut ClassDecl) {
    unsafe {
        decl.add_method(
            sel!(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:),
            alert as extern "C" fn(&Object, Sel, id, id, id, *const c_void),
        );
        decl.add_method(
            sel!(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:),
            confirm as extern "C" fn(&Object, Sel, id, id, id, *const c_void),
        );
        decl.add_method(
            sel!(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:),
            prompt as extern "C" fn(&Object, Sel, id, id, id, id, *const c_void),
        );
        decl.add_method(sel!(dshWindowCloses:), window_closes as extern "C" fn(&Object, Sel, id));
    }
}

extern "C" fn alert(this: &Object, _: Sel, view: id, message: id, _: id, reply: *const c_void) {
    unsafe { ask(this, view, Kind::Alert, message, reply) }
}

extern "C" fn confirm(this: &Object, _: Sel, view: id, message: id, _: id, reply: *const c_void) {
    unsafe { ask(this, view, Kind::Confirm, message, reply) }
}

extern "C" fn prompt(this: &Object, _: Sel, view: id, message: id, text: id, _: id, reply: *const c_void) {
    unsafe { ask(this, view, Kind::Prompt(string(text).unwrap_or_default()), message, reply) }
}

unsafe fn ask(this: &Object, view: id, kind: Kind, message: id, reply: *const c_void) {
    unsafe {
        let answer = Answer::new(&kind, reply);
        let Some(desk) = desk_of(this) else { return };
        if !desk.can_ask(view) {
            if desk.serves() {
                desk.note("a dialog of the page was not shown".to_owned());
            }
            return;
        }
        desk.ask(Request::Ask(Dialog {
            answer,
            kind,
            message: string(message).unwrap_or_default(),
            delegate: StrongPtr::retain(this as *const Object as id),
            view: StrongPtr::retain(view),
        }));
    }
}

extern "C" fn window_closes(this: &Object, _: Sel, _: id) {
    unsafe {
        stop_watching(this as *const Object as id);
        if let Some(desk) = desk_of(this) {
            desk.dismiss();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dialog_is_answered_exactly_once() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = calls.clone();
        let block = ConcreteBlock::new(move |yes: BOOL| seen.borrow_mut().push(yes == YES)).copy();
        let confirm = || unsafe { Answer::new(&Kind::Confirm, (&raw const *block).cast()) };
        let mut answer = confirm();
        answer.give(true, nil);
        answer.give(false, nil);
        drop(answer);
        assert_eq!(calls.take(), [true]);
        drop(confirm());
        assert_eq!(calls.take(), [false], "a dialog nobody shows is cancelled");

        let seen = calls.clone();
        let block = ConcreteBlock::new(move |text: id| seen.borrow_mut().push(text != nil)).copy();
        let prompt = || unsafe { Answer::new(&Kind::Prompt(String::new()), (&raw const *block).cast()) };
        unsafe {
            prompt().give(true, ns_string(""));
            prompt().give(false, ns_string("typed"));
        }
        assert_eq!(calls.take(), [true, false], "a cancelled field gives no text");

        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let block = ConcreteBlock::new(move || seen.set(seen.get() + 1)).copy();
        drop(unsafe { Answer::new(&Kind::Alert, (&raw const *block).cast()) });
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn a_page_that_keeps_asking_can_be_silenced() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut asked = Asked::default();
        assert!(!asked.offers(at(0), None), "the first question");
        asked.answered(at(0), false);
        assert!(asked.offers(at(1), Some(at(1))), "a second one at once");
        assert!(asked.offers(at(60), None), "later, by itself");
        assert!(!asked.offers(at(60), Some(at(59))), "after a press of the person");
        for _ in 1..MANY {
            asked.answered(at(60), false);
        }
        assert!(asked.offers(at(200), Some(at(199))), "too many, whatever the person pressed");
        assert!(!asked.silenced);
        asked.answered(at(200), true);
        asked.answered(at(201), false);
        assert!(asked.silenced, "for good");
    }

    #[test]
    fn a_long_message_leaves_the_buttons_on_the_screen() {
        assert_eq!(shown("Delete it?\nThis cannot be undone."), "Delete it?\nThis cannot be undone.");
        assert_eq!(shown("a\u{7}b\r\nc"), "ab\nc");
        assert_eq!(shown(&"line\n".repeat(500)).lines().count(), LINES + 1);
        assert_eq!(shown(&"字".repeat(5000)).chars().count(), LETTERS + 1);
    }
}
