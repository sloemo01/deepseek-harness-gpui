//! Which page each plugin needs: none, the native window, or the original's
//! full page. The index holds what the scan saw; the decision is made from it
//! here, so that it never goes stale with the rules.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::scan::shell_slot;
use super::{ArchivedPluginTier, ArchivedTierIndex, PageNeed, PageUse, PluginTier, ShellRegion, TierIndex};

/// The page a plugin needs, from the cheapest to the most complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Nothing of its own on screen.
    Nothing = 1,
    /// Only places the native window draws.
    Native = 2,
    /// The original's full page.
    Original = 3,
}

/// The user's choice for one plugin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginChoice {
    #[default]
    Automatic,
    /// Always the original's full page.
    AlwaysOriginal,
    /// Never the original's full page for this plugin.
    AlwaysNative,
}

/// What settled a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecidedBy {
    Scan,
    /// [`OVERRIDES`].
    Override,
    User,
}

/// Where a plugin draws, as a user would say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Sidebar,
    RightPanel,
    Header,
    Replies,
    MessageBox,
    AboveMessageBox,
    BelowMessageBox,
    StartScreen,
    Window,
    OwnPage,
    Settings,
    PluginsPage,
    Menus,
    Other,
}

/// Why a plugin needs its level. [`Reason::key`] is stable for translations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    // Level 1.
    NothingOnScreen,
    // Level 2.
    DrawsIn(Place),
    ChangesColors,
    ChangesCodeBlocks,
    /// Elements of its own on the page body, such as a pet or a window. The
    /// native window shows the page's body over itself.
    CoversPage,
    /// Only adds to places that show nothing here, whichever page runs.
    AddsNothingVisible,
    // Level 3.
    DrawsOnlyInOriginal(Place),
    Changes(ShellRegion),
    ChangesPage,
    RestylesPage,
    WatchesPage,
    ReadsInput,
    AddsShortcutsOrMenus,
    UsesPageServices,
    ChangesStartPage,
    OpensOwnPlaces,
    PatchesBrowser,
    CannotTell,
    /// The user's choice.
    Chosen,
    /// Tried by hand; the text says what was seen.
    Tried(&'static str),
}

/// One plugin's level and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub level: Level,
    pub reasons: Vec<Reason>,
    pub decided_by: DecidedBy,
}

/// The level of a whole profile and the plugins that need it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileDecision {
    pub level: Level,
    /// The enabled plugins at `level`, by name; empty at [`Level::Nothing`].
    pub plugins: Vec<(String, Decision)>,
}

/// A plugin whose guess is known to be wrong.
pub struct Override {
    pub package: &'static str,
    pub level: Level,
    /// What was seen, and with which version.
    pub why: &'static str,
}

/// Plugins the scan gets wrong. Add one only for what was seen on screen.
pub const OVERRIDES: &[Override] = &[
    Override {
        package: "dsh-better-sidebar",
        level: Level::Native,
        why: "its header button and side panel work in the native window (0.35.1); its code also searches and covers the page",
    },
];

/// Slots the plugin runtime copies into surfaces of the native window
/// (`MAPPED_SLOTS` in `apps/web/src/gpui-bridge-surfaces.ts`). An entry that
/// opens slots of its own cannot be copied.
const COPIED_SLOTS: [&str; 25] = [
    "conversation.input.activity",
    "conversation.input.dock",
    "conversation.input.left",
    "conversation.input.overlay",
    "conversation.input.right",
    "conversation.session.header.utilities",
    "conversation.session.panel.section",
    "conversation.view",
    "main",
    "plugins.bundle.activation",
    "plugins.bundle.config",
    "plugins.detail.actions",
    "plugins.detail.badge",
    "plugins.detail.section",
    "plugins.item",
    "plugins.row.config",
    "settings.models.footer",
    "shell.bottom",
    "shell.overlay",
    "sidebar.brand.name",
    "sidebar.footer.action",
    "sidebar.panellist",
    "sidebar.right.pane.tab",
    "sidebar.right.pane.tab.title",
    "sidebar.right.tab.guide",
];

/// Slots the native window draws in other ways: settings sections, tool views
/// and `PLACES` of `plugin_tool_views.js`.
const PLACED_SLOTS: [&str; 8] = [
    "conversation.chat.assistant-actions",
    "conversation.composer.dock",
    "conversation.session.header.actions",
    "settings.general.group.notifications.item",
    "settings.general.item",
    "settings.section",
    "sidebar.workspaces.header.action",
    "tool.call.toolview",
];

/// Slots not worth the full page: the native window shows an icon of its own
/// for a settings section, and 0.3.0-rc.4 no longer draws the second one.
const MINOR_SLOTS: [&str; 2] = ["settings.section.icon", "settings.plugin.item"];

fn place(slot: &str) -> Place {
    let under = |area: &str| slot.strip_prefix(area).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    if under("sidebar.right") || under("rightbar") || under("sidechat") {
        Place::RightPanel
    } else if under("sidebar") {
        Place::Sidebar
    } else if under("conversation.session.header") || under("conversation.header") {
        Place::Header
    } else if slot == "conversation.composer.dock" {
        Place::BelowMessageBox
    } else if slot == "conversation.input.dock" {
        Place::AboveMessageBox
    } else if under("conversation.input") || under("conversation.composer") {
        Place::MessageBox
    } else if under("conversation.hero") {
        Place::StartScreen
    } else if under("conversation") || under("tool") {
        Place::Replies
    } else if under("shell") || under("root") || under("app-cast") {
        Place::Window
    } else if under("main") {
        Place::OwnPage
    } else if under("settings") {
        Place::Settings
    } else if under("plugins") {
        Place::PluginsPage
    } else if under("contextMenu") || under("workspace") {
        Place::Menus
    } else {
        Place::Other
    }
}

/// What a decision reads of a plugin, from the index as built or as archived.
pub struct Facts {
    unclassified: bool,
    start_page: bool,
    page: PageUse,
}

/// A plugin's entry in either form of the index.
pub trait PluginFacts {
    fn facts(&self) -> Facts;
}

impl PluginFacts for PluginTier {
    fn facts(&self) -> Facts {
        Facts {
            unclassified: self.failure.is_some(),
            start_page: self.has_index_inject,
            page: self.page_use.clone(),
        }
    }
}

impl PluginFacts for ArchivedPluginTier {
    fn facts(&self) -> Facts {
        let page = rkyv::deserialize::<PageUse, rkyv::rancor::Error>(&self.page_use);
        Facts {
            unclassified: self.failure.is_some() || page.is_err(),
            start_page: self.has_index_inject,
            page: page.unwrap_or_default(),
        }
    }
}

/// The enabled plugins of either form of the index.
pub trait ProfileFacts {
    fn each_enabled(&self, visit: &mut dyn FnMut(&str, &dyn PluginFacts));
}

impl ProfileFacts for TierIndex {
    fn each_enabled(&self, visit: &mut dyn FnMut(&str, &dyn PluginFacts)) {
        for (name, plugin) in self.plugins.iter().filter(|(_, plugin)| plugin.enabled) {
            visit(name, plugin);
        }
    }
}

impl ProfileFacts for ArchivedTierIndex {
    fn each_enabled(&self, visit: &mut dyn FnMut(&str, &dyn PluginFacts)) {
        for (name, plugin) in self.plugins.iter().filter(|(_, plugin)| plugin.enabled) {
            visit(name.as_str(), plugin);
        }
    }
}

/// The level the scan's findings call for, without [`OVERRIDES`] or a choice.
pub fn guessed_level(plugin: &(impl PluginFacts + ?Sized)) -> (Level, Vec<Reason>) {
    let Facts {
        unclassified,
        start_page,
        page,
    } = plugin.facts();
    let mut native = BTreeSet::new();
    let mut original = BTreeSet::new();
    if unclassified {
        original.insert(Reason::CannotTell);
    }
    if start_page {
        original.insert(Reason::ChangesStartPage);
    }
    for need in &page.needs {
        let shown = if *need == PageNeed::BodyMount { &mut native } else { &mut original };
        shown.insert(reason(*need));
    }
    let mut minor = false;
    for slot in &page.slots {
        let slot = slot.as_str();
        if page.own_slots.iter().any(|own| own == slot) {
            continue;
        }
        // The native window reaches a page of a plugin from its sidebar entry.
        let reachable = slot != "main" || page.slots.iter().any(|other| other == "sidebar.panellist");
        if (COPIED_SLOTS.contains(&slot) || PLACED_SLOTS.contains(&slot)) && reachable {
            native.insert(Reason::DrawsIn(place(slot)));
            if COPIED_SLOTS.contains(&slot) && page.nested_slots.iter().any(|nested| nested == slot) {
                original.insert(Reason::OpensOwnPlaces);
            }
        } else if MINOR_SLOTS.contains(&slot) {
            minor = true;
        } else if shell_slot(slot) {
            original.insert(Reason::DrawsOnlyInOriginal(place(slot)));
        } else {
            original.insert(Reason::CannotTell);
        }
    }
    if page.themes {
        native.insert(Reason::ChangesColors);
    }
    if page.code_blocks {
        native.insert(Reason::ChangesCodeBlocks);
    }
    if !original.is_empty() {
        (Level::Original, original.into_iter().collect())
    } else if !page.client {
        (Level::Nothing, vec![Reason::NothingOnScreen])
    } else if !native.is_empty() {
        (Level::Native, native.into_iter().collect())
    } else if minor {
        (Level::Native, vec![Reason::AddsNothingVisible])
    } else {
        // Code runs in the page and nothing says what it is for.
        (Level::Original, vec![Reason::CannotTell])
    }
}

fn reason(need: PageNeed) -> Reason {
    match need {
        PageNeed::Region(region) => Reason::Changes(region),
        PageNeed::Elements => Reason::ChangesPage,
        PageNeed::Style => Reason::RestylesPage,
        PageNeed::Watch => Reason::WatchesPage,
        PageNeed::BodyMount => Reason::CoversPage,
        PageNeed::Input => Reason::ReadsInput,
        PageNeed::Services => Reason::AddsShortcutsOrMenus,
        PageNeed::PageService => Reason::UsesPageServices,
        PageNeed::BrowserPatch => Reason::PatchesBrowser,
        PageNeed::UnreadQuery | PageNeed::UnreadCode | PageNeed::UnreadSlot | PageNeed::UnreadClient => {
            Reason::CannotTell
        }
    }
}

/// The level of the plugin `name`: the user's choice, else an override, else
/// the guess. A plugin with nothing on screen stays at [`Level::Nothing`]
/// whatever the choice, since no page would show more of it.
pub fn required_level(name: &str, plugin: &(impl PluginFacts + ?Sized), choice: PluginChoice) -> Decision {
    let known = OVERRIDES.iter().find(|known| known.package == name);
    let automatic = match known {
        Some(known) => Decision {
            level: known.level,
            reasons: vec![Reason::Tried(known.why)],
            decided_by: DecidedBy::Override,
        },
        None => {
            let (level, reasons) = guessed_level(plugin);
            Decision {
                level,
                reasons,
                decided_by: DecidedBy::Scan,
            }
        }
    };
    let chosen = match choice {
        PluginChoice::Automatic => automatic.level,
        _ if automatic.level == Level::Nothing => Level::Nothing,
        PluginChoice::AlwaysOriginal => Level::Original,
        PluginChoice::AlwaysNative => Level::Native,
    };
    if chosen == automatic.level {
        return automatic;
    }
    Decision {
        level: chosen,
        reasons: vec![Reason::Chosen],
        decided_by: DecidedBy::User,
    }
}

/// The page a profile needs: the highest level of its enabled plugins, with
/// `choice` giving the user's choice for a package.
pub fn profile_level(
    index: &(impl ProfileFacts + ?Sized),
    choice: &dyn Fn(&str) -> PluginChoice,
) -> ProfileDecision {
    let mut found = ProfileDecision {
        level: Level::Nothing,
        plugins: Vec::new(),
    };
    index.each_enabled(&mut |name, plugin| {
        let decision = required_level(name, plugin, choice(name));
        if decision.level > found.level {
            found.level = decision.level;
            found.plugins.clear();
        }
        if decision.level == found.level && found.level > Level::Nothing {
            found.plugins.push((name.to_owned(), decision));
        }
    });
    found
}

impl Reason {
    /// A stable name for looking up a translation.
    pub fn key(self) -> &'static str {
        match self {
            Self::NothingOnScreen => "nothing",
            Self::DrawsIn(place) | Self::DrawsOnlyInOriginal(place) => match place {
                Place::Sidebar => "draws.sidebar",
                Place::RightPanel => "draws.right-panel",
                Place::Header => "draws.header",
                Place::Replies => "draws.replies",
                Place::MessageBox => "draws.message-box",
                Place::AboveMessageBox => "draws.above-message-box",
                Place::BelowMessageBox => "draws.below-message-box",
                Place::StartScreen => "draws.start-screen",
                Place::Window => "draws.window",
                Place::OwnPage => "draws.own-page",
                Place::Settings => "draws.settings",
                Place::PluginsPage => "draws.plugins-page",
                Place::Menus => "draws.menus",
                Place::Other => "draws.other",
            },
            Self::ChangesColors => "colors",
            Self::ChangesCodeBlocks => "code-blocks",
            Self::AddsNothingVisible => "adds-nothing-visible",
            Self::Changes(region) => match region {
                ShellRegion::Sidebar => "changes.sidebar",
                ShellRegion::Rightbar => "changes.right-panel",
                ShellRegion::Header => "changes.header",
                ShellRegion::Conversation => "changes.conversation",
                ShellRegion::Composer => "changes.message-box",
            },
            Self::ChangesPage => "changes.page",
            Self::RestylesPage => "restyles.page",
            Self::WatchesPage => "watches.page",
            Self::CoversPage => "covers.page",
            Self::ReadsInput => "reads.input",
            Self::AddsShortcutsOrMenus => "adds.shortcuts-or-menus",
            Self::UsesPageServices => "uses.page-services",
            Self::ChangesStartPage => "changes.start-page",
            Self::OpensOwnPlaces => "opens.places",
            Self::PatchesBrowser => "patches.browser",
            Self::CannotTell => "cannot-tell",
            Self::Chosen => "chosen",
            Self::Tried(_) => "tried",
        }
    }

    /// The reason in English, to follow the plugin's name.
    pub fn text(self) -> &'static str {
        match self {
            Self::NothingOnScreen => "shows nothing of its own",
            Self::DrawsIn(place) | Self::DrawsOnlyInOriginal(place) => match place {
                Place::Sidebar => "draws in the sidebar",
                Place::RightPanel => "draws in the right panel",
                Place::Header => "draws in the header of a chat",
                Place::Replies => "draws in replies",
                Place::MessageBox => "draws in the message box",
                Place::AboveMessageBox => "draws above the message box",
                Place::BelowMessageBox => "draws below the message box",
                Place::StartScreen => "draws on the start screen",
                Place::Window => "draws over the window",
                Place::OwnPage => "has a page of its own",
                Place::Settings => "draws in the settings",
                Place::PluginsPage => "draws on the Plugins page",
                Place::Menus => "draws in menus",
                Place::Other => "draws somewhere else",
            },
            Self::ChangesColors => "changes the colors",
            Self::ChangesCodeBlocks => "changes code blocks",
            Self::AddsNothingVisible => "adds nothing that would be missed",
            Self::Changes(region) => match region {
                ShellRegion::Sidebar => "changes the sidebar",
                ShellRegion::Rightbar => "changes the right panel",
                ShellRegion::Header => "changes the header of a chat",
                ShellRegion::Conversation => "changes the conversation",
                ShellRegion::Composer => "changes the message box",
            },
            Self::ChangesPage => "works on parts of the page",
            Self::RestylesPage => "changes how the whole page looks",
            Self::WatchesPage => "follows every change of the page",
            Self::CoversPage => "puts something over the window",
            Self::ReadsInput => "reacts to pasting, dropping, typing or selecting anywhere",
            Self::AddsShortcutsOrMenus => "adds shortcuts, completions, previews or menu entries",
            Self::UsesPageServices => "uses parts that only the original page has",
            Self::ChangesStartPage => "changes the page before it starts",
            Self::OpensOwnPlaces => "lets other parts draw inside its own",
            Self::PatchesBrowser => "changes how the browser works",
            Self::CannotTell => "does something the check cannot read",
            Self::Chosen => "you chose this",
            Self::Tried(why) => why,
        }
    }
}

#[cfg(test)]
mod tests;
