//! Which interface paints the window: DSH's own, or the original's full Web
//! client for plugins that rewrite it.
//!
//! The full client loads out of sight behind the native window and takes over
//! only once a person can use it. If it never gets that far, or its process
//! ends, the native window stays for as long as the same plugins are enabled,
//! whatever else asks for the full client. The person can go either way at any
//! time without the page's help.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use dsh_host_plugin_inventory::tier_index::ArchivedTierIndex;
use dsh_host_plugin_inventory::tier_index::level::{Decision, Level, PluginChoice, profile_level, required_level};

use crate::platform::plugin_index::{enabled_plugins, with_archived, with_parts};

/// The person's choice per plugin that is not automatic, by package name.
pub(crate) const PLUGIN_CHOICES: &str = "dsh.plugins.page.v1";
/// The person's choice for the window, with the plugins it was made with.
const WINDOW_CHOICE: &str = "dsh.plugins.page.window";

/// Which interface the person chose for the window as a whole. It holds, also
/// after a restart, for as long as the same plugins are enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Native,
    Original,
}

/// Why the full client may not take the window again for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// Nothing on it could be used within [`LIMIT_MS`].
    Unusable,
    /// Its process ended.
    Ended,
}

/// Something the native window tells the person once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    /// The full client failed; the enabled plugins from elsewhere, by name.
    Failed(Failure, Vec<String>),
    /// The full client is ready, but the native window is in use.
    Ready,
}

/// Time on screen the full client has to become usable, in milliseconds. The
/// native window works meanwhile, so a slow page costs nothing.
const LIMIT_MS: f64 = 60_000.0;
/// `DSH_PLUGIN_PAGE_LIMIT_MS`, or [`LIMIT_MS`] unless it is a positive number.
fn limit_ms(raw: Option<&str>) -> f64 {
    raw.and_then(|raw| raw.trim().parse::<f64>().ok()).filter(|limit| limit.is_finite() && *limit > 0.0).unwrap_or(LIMIT_MS)
}

/// How long a page without a message box must have shown other controls: some
/// plugins replace the box, and a loading page shows its sidebar first.
const CONTROLS_MS: f64 = 3_000.0;
/// Interval of the look at a page that owns the window.
const LOOK_MS: f64 = 5_000.0;
/// A page that has not answered for this long is stuck.
const STUCK_MS: f64 = 10_000.0;

/// The full client's way from mounted to usable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Trial {
    limit_ms: f64,
    /// Time spent on screen.
    shown_ms: f64,
    last: Option<f64>,
    controls_since: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Wait,
    Usable,
    GiveUp,
}

impl Trial {
    pub(super) fn start() -> Self {
        Self::with_limit(limit_ms(std::env::var("DSH_PLUGIN_PAGE_LIMIT_MS").ok().as_deref()))
    }

    fn with_limit(limit_ms: f64) -> Self {
        Self { limit_ms, shown_ms: 0.0, last: None, controls_since: None }
    }

    /// Fold one tick at `now`: whether the window is on screen and what the
    /// page answered since the last tick, if anything.
    pub(super) fn tick(&mut self, now: f64, on_screen: bool, answer: Option<&str>) -> Step {
        let since = self.last.replace(now).map_or(0.0, |last| (now - last).max(0.0));
        if on_screen {
            self.shown_ms += since;
        }
        match answer {
            Some("composer") => return Step::Usable,
            Some("controls") => {
                if now - *self.controls_since.get_or_insert(now) >= CONTROLS_MS {
                    return Step::Usable;
                }
            }
            Some(_) => self.controls_since = None,
            None => {}
        }
        if self.shown_ms >= self.limit_ms { Step::GiveUp } else { Step::Wait }
    }

    pub(super) fn shown_ms(&self) -> f64 {
        self.shown_ms
    }
}

/// The Session the full client shows, as it last said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OpenChat {
    pub(crate) session: String,
    /// No Turn yet.
    pub(crate) blank: bool,
    pub(crate) draft: String,
    /// Files added to the unsent message. They live in the page alone.
    pub(crate) files: usize,
}

thread_local! {
    static OPEN_CHAT: RefCell<Option<OpenChat>> = const { RefCell::new(None) };
    /// The unsent texts of the Sessions the client showed before that one.
    static LEFT_DRAFTS: RefCell<BTreeMap<String, String>> = const { RefCell::new(BTreeMap::new()) };
    static WARNED: Cell<bool> = const { Cell::new(false) };
    /// The plugins that were enabled when the full client failed.
    static FAILED: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static NOTICE: RefCell<Option<Notice>> = const { RefCell::new(None) };
    static IN_USE: Cell<bool> = const { Cell::new(false) };
    /// When the page owning the window was asked, and when it last answered.
    static ASKED: Cell<Option<f64>> = const { Cell::new(None) };
    static ANSWERED: Cell<f64> = const { Cell::new(0.0) };
    static CORNER: Cell<Option<f32>> = const { Cell::new(None) };
}

/// Whether the full client paints the window. A failure goes before everything
/// else, then the person's choice, then `DSH_NATIVE_PLUGIN_CLIENT` (`native` or
/// `full`), then what the enabled plugins need.
fn select(failed: bool, choice: Option<Choice>, env: Option<&str>, needed: bool) -> bool {
    if failed {
        return false;
    }
    match (choice, env.map(str::trim)) {
        (Some(choice), _) => choice == Choice::Original,
        (None, Some("native")) => false,
        (None, Some("full")) => true,
        _ => needed,
    }
}

/// The original's own packages: the native window has its own of them.
fn own(name: &str) -> bool {
    name.starts_with("@deepseek-ai/")
}

fn saved(key: &str) -> Option<String> {
    crate::platform::local_storage()?.get_item(key).ok().flatten()
}

fn plugin_choices(saved: Option<&str>) -> BTreeMap<String, PluginChoice> {
    let saved: BTreeMap<String, serde_json::Value> =
        saved.and_then(|saved| serde_json::from_str(saved).ok()).unwrap_or_default();
    // An unknown word counts as automatic.
    saved.into_iter().filter_map(|(name, choice)| Some((name, serde_json::from_value(choice).ok()?))).collect()
}

/// `saved` with `choice` for the plugin `name`.
fn with_plugin_choice(saved: Option<&str>, name: &str, choice: PluginChoice) -> String {
    let mut choices = plugin_choices(saved);
    if choice == PluginChoice::Automatic {
        choices.remove(name);
    } else {
        choices.insert(name.to_owned(), choice);
    }
    serde_json::to_string(&choices).unwrap_or_default()
}

/// The person's choice for the plugin `name`, and the page the plugin gets
/// left to itself: the most any package it brings needs. `None` before the
/// plugins were looked through.
pub(crate) fn plugin_page(name: &str) -> Option<(PluginChoice, Decision)> {
    let automatic = with_archived(|index| {
        with_parts(index, name)
            .map(|(package, plugin)| required_level(package, plugin, PluginChoice::Automatic))
            .reduce(|most, next| if next.level > most.level { next } else { most })
    })??;
    let choice = plugin_choices(saved(PLUGIN_CHOICES).as_deref()).get(name).copied().unwrap_or_default();
    Some((choice, automatic))
}

/// The packages of the plugin `name` that listen for approval requests.
pub(crate) fn answers_approvals(name: &str) -> Vec<String> {
    with_archived(|index| {
        with_parts(index, name)
            .filter(|(_, plugin)| plugin.answers_approvals)
            .map(|(package, _)| package.to_owned())
            .collect()
    })
    .unwrap_or_default()
}

/// The person's choice for the package `name`: made for it, or for a plugin
/// that brings it.
fn choice_for(index: &ArchivedTierIndex, choices: &BTreeMap<String, PluginChoice>, name: &str) -> PluginChoice {
    let of = index.plugins.get(name).into_iter().flat_map(|plugin| plugin.part_of.iter().map(|of| of.as_str()));
    std::iter::once(name).chain(of).find_map(|name| choices.get(name)).copied().unwrap_or_default()
}

/// The value to save under [`PLUGIN_CHOICES`] for `choice`.
pub(crate) fn choices_with(name: &str, choice: PluginChoice) -> String {
    with_plugin_choice(saved(PLUGIN_CHOICES).as_deref(), name, choice)
}

/// The person's choice for the window, if it was made with `plugins`.
fn window_choice(saved: Option<&str>, plugins: &[String]) -> Option<Choice> {
    let (choice, with): (String, Vec<String>) = serde_json::from_str(saved?).ok()?;
    if with != plugins {
        return None;
    }
    match choice.as_str() {
        "native" => Some(Choice::Native),
        "original" => Some(Choice::Original),
        _ => None,
    }
}

/// Whether enabled plugins, the person or the setting call for the full client.
pub(super) fn wanted() -> bool {
    let choices = plugin_choices(saved(PLUGIN_CHOICES).as_deref());
    // Without an index the window stays native; it is read again as it comes.
    let needs = with_archived(|index| {
        profile_level(index, &|name| {
            if own(name) { PluginChoice::AlwaysNative } else { choice_for(index, &choices, name) }
        })
    })
    .filter(|profile| profile.level == Level::Original);
    let plugins = enabled_plugins();
    let failed = has_failed(&plugins);
    let window = window_choice(saved(WINDOW_CHOICE).as_deref(), &plugins);
    let env = std::env::var("DSH_NATIVE_PLUGIN_CLIENT").ok();
    let wanted = select(failed, window, env.as_deref(), needs.is_some());
    let needs: Vec<String> = needs
        .into_iter()
        .flat_map(|profile| profile.plugins)
        .map(|(name, decision)| {
            let why: Vec<&str> = decision.reasons.iter().map(|reason| reason.key()).collect();
            format!("{name} ({})", why.join(", "))
        })
        .collect();
    log::info!("plugin bridge: full Web client wanted: {wanted} (needed by {needs:?}, chosen {window:?}, failed before {failed})");
    wanted
}

/// Whether the full client failed with exactly `plugins` enabled. Another set
/// of plugins gets another try.
fn has_failed(plugins: &[String]) -> bool {
    FAILED.with_borrow_mut(|failed| {
        if failed.as_deref().is_some_and(|known| known != plugins) {
            *failed = None;
        }
        failed.is_some()
    })
}

/// Keep the native window from now on, and say why.
pub(super) fn fail(failure: Failure, trial: Option<&Trial>) {
    let plugins = enabled_plugins();
    let after = trial.map_or(0.0, Trial::shown_ms);
    log::error!("plugin bridge: the full Web client failed ({failure:?}, {after:.0}ms on screen); native shell kept with {plugins:?}");
    let names = plugins.iter().map(|plugin| plugin.rsplit_once('@').map_or(plugin.as_str(), |(name, _)| name).to_owned());
    NOTICE.set(Some(Notice::Failed(failure, names.collect())));
    FAILED.set(Some(plugins));
}

pub(super) fn choose(choice: Choice) {
    let word = if choice == Choice::Native { "native" } else { "original" };
    save_window_choice(Some(&serde_json::json!([word, enabled_plugins()]).to_string()));
    NOTICE.set(None);
    if choice == Choice::Original {
        FAILED.set(None);
    }
}

/// The person changed what single plugins get, which goes before what was
/// chosen for the window or failed earlier.
pub(super) fn forget_window_choice() {
    save_window_choice(None);
    NOTICE.set(None);
    FAILED.set(None);
}

fn save_window_choice(choice: Option<&str>) {
    let Some(storage) = crate::platform::local_storage() else { return };
    let saved = match choice {
        Some(choice) => storage.set_item(WINDOW_CHOICE, choice),
        None => storage.remove_item(WINDOW_CHOICE),
    };
    if let Err(error) = saved {
        log::warn!("plugin bridge: the interface choice was not saved: {error:?}");
    }
}

/// The native window tells each frame whether the person is in the middle of
/// something there; the full client then waits to be asked for.
pub(crate) fn set_in_use(in_use: bool) {
    IN_USE.set(in_use);
}

pub(super) fn in_use() -> bool {
    IN_USE.get()
}

pub(super) fn offer() {
    NOTICE.set(Some(Notice::Ready));
}

/// What to tell the person, once.
pub(crate) fn take_notice() -> Option<Notice> {
    NOTICE.take()
}

pub(super) fn set_open_chat(chat: OpenChat) {
    let before = OPEN_CHAT.replace(Some(chat.clone()));
    LEFT_DRAFTS.with_borrow_mut(|left| {
        if let Some(before) = before.filter(|before| before.session != chat.session) {
            left.insert(before.session, before.draft);
        }
        left.remove(&chat.session);
    });
    if chat.files == 0 {
        WARNED.set(false);
    }
}

/// What the client showed while it had the window, once: the open Session and
/// the unsent texts of the others.
pub(crate) fn take_open_chat() -> (Option<OpenChat>, BTreeMap<String, String>) {
    WARNED.set(false);
    (OPEN_CHAT.take(), LEFT_DRAFTS.take())
}

/// Whether leaving now would drop files; true once, so that asking again leaves.
pub(crate) fn warn_about_files() -> bool {
    let files = OPEN_CHAT.with_borrow(|chat| chat.as_ref().is_some_and(|chat| chat.files > 0));
    files && !WARNED.replace(true)
}

/// Whether the person was told that leaving drops files.
pub(crate) fn warned_about_files() -> bool {
    WARNED.get()
}

/// Takes the place the page keeps free for the window's button, and says whether
/// it is a new one.
pub(super) fn set_corner(left: f32) -> bool {
    CORNER.replace(Some(left)) != Some(left)
}

/// How far from the left the window's button lies on a phone, where the page has
/// said so: a plugin may have a control of its own in the button's usual place.
pub(crate) fn corner() -> Option<f32> {
    CORNER.get()
}

/// Whether to ask a page that owns the window for a sign of life at `now`.
pub(super) fn look_due(now: f64) -> bool {
    let due = ASKED.get().is_none() && now - ANSWERED.get() >= LOOK_MS;
    if due {
        ASKED.set(Some(now));
    }
    due
}

pub(super) fn answered(now: f64) {
    ASKED.set(None);
    ANSWERED.set(now);
}

/// Whether the page that owns the window left the last question open too long.
pub(super) fn stuck(now: f64) -> bool {
    ASKED.get().is_some_and(|asked| now - asked >= STUCK_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_failure_goes_before_a_choice_the_setting_and_the_plugins() {
        for needed in [false, true] {
            assert_eq!(select(false, None, None, needed), needed);
            // Unknown values behave as unset.
            assert_eq!(select(false, None, Some("auto"), needed), needed);
            assert!(!select(false, None, Some("native"), needed));
            assert!(select(false, None, Some("full"), needed));
            assert!(!select(false, Some(Choice::Native), Some("full"), needed));
            assert!(select(false, Some(Choice::Original), Some("native"), needed));
            assert!(!select(true, Some(Choice::Original), Some("full"), needed));
        }
    }

    #[test]
    fn a_choice_for_the_window_holds_for_the_plugins_it_was_made_with() {
        let saved = r#"["native",["a@1.0.0"]]"#;
        assert_eq!(window_choice(Some(saved), &names(&["a@1.0.0"])), Some(Choice::Native));
        assert_eq!(window_choice(Some(saved), &names(&["a@1.0.0", "b@1.0.0"])), None);
        for unusable in [None, Some(""), Some("{}"), Some(r#"["else",["a@1.0.0"]]"#)] {
            assert_eq!(window_choice(unusable, &names(&["a@1.0.0"])), None);
        }
    }

    #[test]
    fn choices_for_plugins_keep_only_what_is_not_automatic() {
        let one = with_plugin_choice(None, "pet", PluginChoice::AlwaysNative);
        assert_eq!(one, r#"{"pet":"always-native"}"#);
        let two = with_plugin_choice(Some(&one), "look", PluginChoice::AlwaysOriginal);
        assert_eq!(with_plugin_choice(Some(&two), "look", PluginChoice::Automatic), one);
        let read = plugin_choices(Some(r#"{"pet":"always-native","new":"something","odd":3}"#));
        assert_eq!(read.into_iter().collect::<Vec<_>>(), [("pet".to_owned(), PluginChoice::AlwaysNative)]);
        assert!(plugin_choices(Some("[]")).is_empty());
    }

    #[test]
    fn a_failure_stands_until_the_plugins_change_or_the_person_asks_again() {
        FAILED.set(Some(names(&["a@1.0.0"])));
        assert!(has_failed(&names(&["a@1.0.0"])));
        assert!(!has_failed(&names(&["a@1.0.1"])), "an updated plugin gets another try");
        assert!(!has_failed(&names(&["a@1.0.0"])), "and the old failure is forgotten");
        FAILED.set(Some(names(&["a@1.0.0"])));
        choose(Choice::Native);
        assert!(has_failed(&names(&["a@1.0.0"])));
        choose(Choice::Original);
        assert!(!has_failed(&names(&["a@1.0.0"])));
    }

    #[test]
    fn the_chats_shown_by_the_page_come_back_once() {
        let chat = |session: &str, draft: &str, files| OpenChat { session: session.into(), blank: false, draft: draft.into(), files };
        set_open_chat(chat("a", "one", 0));
        set_open_chat(chat("a", "one two", 0));
        set_open_chat(chat("b", "", 0));
        set_open_chat(chat("c", "three", 0));
        set_open_chat(chat("b", "back", 0));
        let (open, left) = take_open_chat();
        assert_eq!(open, Some(chat("b", "back", 0)));
        assert_eq!(left.into_iter().collect::<Vec<_>>(), [("a".into(), "one two".into()), ("c".into(), "three".into())]);
        assert_eq!(take_open_chat().0, None);
    }

    #[test]
    fn leaving_files_behind_takes_a_second_click() {
        assert!(!warn_about_files());
        let chat = |files| OpenChat { session: "a".into(), files, ..OpenChat::default() };
        set_open_chat(chat(2));
        assert!(warn_about_files());
        assert!(warned_about_files() && !warn_about_files());
        set_open_chat(chat(0));
        assert!(!warned_about_files());
        take_open_chat();
    }

    #[test]
    fn a_page_takes_over_once_a_message_box_can_be_reached() {
        let mut trial = Trial::with_limit(LIMIT_MS);
        assert_eq!(trial.tick(0.0, true, None), Step::Wait);
        assert_eq!(trial.tick(250.0, true, Some("unstyled")), Step::Wait);
        assert_eq!(trial.tick(500.0, true, Some("nothing")), Step::Wait);
        assert_eq!(trial.tick(750.0, true, Some("composer")), Step::Usable);
    }

    #[test]
    fn a_page_without_a_message_box_takes_over_a_little_later() {
        let mut trial = Trial::with_limit(LIMIT_MS);
        assert_eq!(trial.tick(0.0, true, Some("controls")), Step::Wait);
        assert_eq!(trial.tick(2_000.0, true, Some("controls")), Step::Wait);
        // Its controls went away again: the wait starts over.
        assert_eq!(trial.tick(2_250.0, true, Some("nothing")), Step::Wait);
        assert_eq!(trial.tick(4_000.0, true, Some("controls")), Step::Wait);
        assert_eq!(trial.tick(7_000.0, true, Some("controls")), Step::Usable);
    }

    #[test]
    fn a_page_that_never_works_is_given_up_after_its_time_on_screen() {
        let mut trial = Trial::with_limit(LIMIT_MS);
        trial.tick(0.0, true, None);
        // Behind another window or on a sleeping Mac a page may not run at all.
        assert_eq!(trial.tick(10.0 * LIMIT_MS, false, None), Step::Wait);
        assert_eq!(trial.tick(11.0 * LIMIT_MS - 1.0, true, Some("nothing")), Step::Wait);
        assert_eq!(trial.tick(11.0 * LIMIT_MS, true, None), Step::GiveUp);
    }

    #[test]
    fn the_time_limit_can_be_set() {
        assert_eq!(limit_ms(Some("5000")), 5_000.0);
        for raw in [None, Some("0"), Some("-1"), Some("soon"), Some("inf")] {
            assert_eq!(limit_ms(raw), LIMIT_MS);
        }
    }

    #[test]
    fn a_page_that_does_not_answer_is_stuck() {
        answered(0.0);
        assert!(!look_due(LOOK_MS - 1.0));
        assert!(look_due(LOOK_MS));
        assert!(!look_due(LOOK_MS + 1.0), "one question at a time");
        assert!(!stuck(LOOK_MS + STUCK_MS - 1.0));
        assert!(stuck(LOOK_MS + STUCK_MS));
        answered(LOOK_MS + STUCK_MS);
        assert!(!stuck(LOOK_MS + 2.0 * STUCK_MS));
    }
}
