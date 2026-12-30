//! What a plugin's page shows where, and what the person chose on it.

use std::{cell::Cell, collections::HashMap, rc::Rc};

/// A page at least this wide has the version information beside it; up to 740
/// it is a tab.
pub const RAIL_FROM: f32 = 741.0;
pub const RAIL_WIDTH: f32 = 260.0;
/// A page at least this wide has two columns at its top: the plugin's name in
/// the first, the preview in the second.
pub const PREVIEW_BESIDE_FROM: f32 = 741.0;
pub const COLUMN_GAP: f32 = 64.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailTab {
    Settings,
    Overview,
    /// The version information, on a page too narrow to have it beside the rest.
    Information,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TabInputs {
    pub width: f32,
    /// The Host can read the plugin's files.
    pub has_files: bool,
    /// The plugin registered a form of its own.
    pub has_forms: bool,
    pub has_overview: bool,
    pub has_information: bool,
    pub chosen: Option<DetailTab>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabPlan {
    pub tabs: Vec<DetailTab>,
    pub selected: Option<DetailTab>,
    /// The version information stands beside the tabs' content.
    pub rail: bool,
}

/// A page opens on "Settings". Only a plugin that isn't here yet has nothing to
/// set and opens on "Overview".
pub fn tab_plan(inputs: TabInputs) -> TabPlan {
    let rail = inputs.has_information && inputs.width >= RAIL_FROM;
    let mut tabs = Vec::new();
    if inputs.has_files || inputs.has_forms {
        tabs.push(DetailTab::Settings);
    }
    if inputs.has_overview {
        tabs.push(DetailTab::Overview);
    }
    if inputs.has_information && !rail {
        tabs.push(DetailTab::Information);
    }
    let selected = inputs
        .chosen
        .filter(|tab| tabs.contains(tab))
        .or_else(|| tabs.first().copied());
    TabPlan { tabs, selected, rail }
}

/// A failed action, as its dialog shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub title: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailGesture {
    Tab(String, DetailTab),
    /// Opens or closes the "more" menu of this plugin.
    ToggleMenu(String),
    CloseMenu,
    /// Shows or hides the details of this plugin's error.
    ToggleError(String),
    CloseFailure,
}

/// What the person chose on the plugin pages, kept by the composition layer.
#[derive(Clone, Debug, Default)]
pub struct DetailState {
    /// The width of the page's column as last laid out.
    pub width: Rc<Cell<f32>>,
    /// The height of the page's top bar as last laid out, 0 before the first time.
    pub bar_height: Rc<Cell<f32>>,
    /// The chosen tab of each plugin.
    pub tabs: HashMap<String, DetailTab>,
    pub menu: Option<String>,
    pub error: Option<String>,
    pub failure: Option<Failure>,
}

impl DetailState {
    pub fn apply(&mut self, gesture: DetailGesture) {
        match gesture {
            DetailGesture::Tab(name, tab) => {
                self.tabs.insert(name, tab);
            }
            DetailGesture::ToggleMenu(name) => {
                self.menu = (self.menu.as_deref() != Some(name.as_str())).then_some(name);
            }
            DetailGesture::CloseMenu => self.menu = None,
            DetailGesture::ToggleError(name) => {
                self.error = (self.error.as_deref() != Some(name.as_str())).then_some(name);
            }
            DetailGesture::CloseFailure => self.failure = None,
        }
    }

    /// Leaving a plugin's page closes what was open over it.
    pub fn close(&mut self) {
        self.menu = None;
        self.error = None;
        self.failure = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(width: f32) -> TabInputs {
        TabInputs {
            width,
            has_files: true,
            has_forms: true,
            has_overview: true,
            has_information: true,
            chosen: None,
        }
    }

    #[test]
    fn a_page_opens_on_settings_unless_the_plugin_is_not_here() {
        assert_eq!(tab_plan(inputs(700.0)).selected, Some(DetailTab::Settings));
        let plain = TabInputs {
            has_forms: false,
            ..inputs(700.0)
        };
        assert_eq!(tab_plan(plain).selected, Some(DetailTab::Settings));
        let missing = TabInputs {
            has_files: false,
            ..plain
        };
        assert_eq!(tab_plan(missing).selected, Some(DetailTab::Overview));
    }

    #[test]
    fn a_narrow_page_has_the_version_information_as_a_third_tab() {
        let wide = tab_plan(inputs(RAIL_FROM));
        assert!(wide.rail);
        assert_eq!(wide.tabs, [DetailTab::Settings, DetailTab::Overview]);
        let narrow = tab_plan(inputs(RAIL_FROM - 1.0));
        assert!(!narrow.rail);
        assert_eq!(
            narrow.tabs,
            [DetailTab::Settings, DetailTab::Overview, DetailTab::Information]
        );
        // A choice the wider page does not have gives way to the usual one.
        let chosen = Some(DetailTab::Information);
        assert_eq!(
            tab_plan(TabInputs {
                chosen,
                ..inputs(RAIL_FROM - 1.0)
            })
            .selected,
            chosen
        );
        assert_eq!(
            tab_plan(TabInputs {
                chosen,
                ..inputs(RAIL_FROM)
            })
            .selected,
            Some(DetailTab::Settings)
        );
    }

    #[test]
    fn each_plugin_keeps_its_tab_and_one_menu_is_open_at_a_time() {
        let mut state = DetailState::default();
        state.apply(DetailGesture::Tab("a".into(), DetailTab::Overview));
        state.apply(DetailGesture::ToggleMenu("a".into()));
        state.apply(DetailGesture::ToggleMenu("b".into()));
        assert_eq!(state.menu.as_deref(), Some("b"));
        state.apply(DetailGesture::ToggleMenu("b".into()));
        assert_eq!(state.menu, None);
        state.close();
        assert_eq!(state.tabs.get("a"), Some(&DetailTab::Overview));
    }
}
