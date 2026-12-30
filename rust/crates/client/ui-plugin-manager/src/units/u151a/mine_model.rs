//! The left column of "My plugins": its groups, search, and the rows near the view.

use std::{collections::BTreeSet, ops::Range, rc::Rc, sync::Arc};

use dsh_ui_prelude::gpui::{App, Image, Window};

use crate::units::{
    u153a::config_ledger::OfficialItem,
    u153b::{navigation::View, protocol::LocalizedText, state::PackageView},
};

use super::page_model::{self, ListDerivation};

/// Narrowest and widest left column.
pub const SIDEBAR_MIN: f32 = 228.0;
pub const SIDEBAR_MAX: f32 = 320.0;
/// One arrow key on the column's edge.
pub const SIDEBAR_STEP: f32 = 16.0;
/// Installed plugins shown before "Show more".
pub const INSTALLED_SHOWN: usize = 10;
/// Connectors and servers shown before "Show more", besides those that are on.
pub const SECTION_SHOWN: usize = 6;

pub const ROW_HEIGHT: f32 = 34.0;
pub const ROW_GAP: f32 = 2.0;
/// A group's title with the space below it.
pub const TITLE_HEIGHT: f32 = 28.0;
pub const MORE_HEIGHT: f32 = 30.0;
pub const GROUP_GAP: f32 = 24.0;
pub const LIST_TOP: f32 = 10.0;
/// Rows drawn beyond the view on each side.
const OVERSCAN: f32 = 200.0;

pub fn clamp_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(SIDEBAR_MIN, SIDEBAR_MAX)
    } else {
        SIDEBAR_MIN
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GroupId {
    Installed,
    BuiltIn,
    Connectors,
    Experimental,
}

#[derive(Clone, Copy, Debug)]
pub enum Entry<'a> {
    Package(&'a PackageView),
    Item(&'a OfficialItem),
    Section(&'a SectionRow),
}

/// A row another part of the page puts into the column: a connector or an MCP server.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionRow {
    /// The page the row opens: `server:<row id>` or `connector:<id>`.
    pub key: String,
    pub label: String,
    /// Other names the search finds it by.
    pub names: Vec<String>,
    /// An installed connector, whose page is its package's.
    pub package: Option<String>,
    pub picture: Option<Arc<Image>>,
    /// Switched on, so a closed group keeps it in sight.
    pub on: bool,
    pub failed: bool,
    /// A server's switch: whether it is checked, and whether it can be used.
    pub switch: Option<(bool, bool)>,
}

/// What the person did with the section besides opening a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionGesture {
    Menu(bool),
    Add,
    Import,
    Switch(String, bool),
}

/// The section as this frame draws it.
pub struct MineSection {
    pub title: String,
    pub rows: Vec<SectionRow>,
    /// Packages the section lists, which the other groups leave out.
    pub owned: Vec<String>,
    /// The "+" menu's two entries; absent where no server can be added.
    pub actions: Option<(String, String)>,
    pub menu_open: bool,
    pub on: Rc<dyn Fn(SectionGesture, &mut Window, &mut App)>,
}

impl Entry<'_> {
    pub fn selected(&self, view: &View) -> bool {
        match (self, view) {
            (Self::Package(pkg), View::Package { name, .. } | View::Row { name, .. }) => pkg.name == *name,
            (Self::Item(item), View::Item { id }) => item.id == *id,
            (Self::Section(row), View::TabPage { page, .. }) => row.key == *page,
            (Self::Section(row), View::Package { name, .. } | View::Row { name, .. }) => {
                row.package.as_ref() == Some(name)
            }
            _ => false,
        }
    }

    /// Whether the search finds the entry by its shown name, its package name
    /// or its title in any language.
    fn matches(&self, query: &str, resolve: &impl Fn(&LocalizedText) -> String) -> bool {
        match self {
            Self::Item(item) => page_model::name_match(query, &[&item.label, &item.id]),
            Self::Section(row) => {
                let mut names = vec![row.label.as_str()];
                names.extend(row.names.iter().map(String::as_str));
                page_model::name_match(query, &names)
            }
            Self::Package(pkg) => {
                let title = pkg.meta.as_ref().and_then(|meta| meta.title.as_ref());
                let shown = title.map(resolve);
                let mut names = vec![pkg.name.as_str()];
                names.extend(shown.as_deref());
                match title {
                    Some(LocalizedText::Literal(value)) => names.push(value),
                    Some(LocalizedText::Translations { english, values }) => {
                        names.push(english);
                        names.extend(values.values().map(String::as_str));
                    }
                    None => {}
                }
                page_model::name_match(query, &names)
            }
        }
    }
}

#[derive(Debug)]
pub struct Group<'a> {
    pub id: GroupId,
    /// The rows the group shows now.
    pub entries: Vec<Entry<'a>>,
    /// Rows that "Show more" adds, or that "Show less" takes away.
    pub hidden: usize,
    pub expanded: bool,
}

/// The groups in their order. A search shows every hit and no empty group.
pub fn groups<'a>(
    lists: &ListDerivation<'a>,
    items: &'a [OfficialItem],
    view: &View,
    expanded: &BTreeSet<GroupId>,
    query: &str,
    resolve: impl Fn(&LocalizedText) -> String,
) -> Vec<Group<'a>> {
    let query = query.trim();
    let installed = lists.mine.iter().copied().map(Entry::Package).collect::<Vec<_>>();
    let built_in = items.iter().map(Entry::Item).collect::<Vec<_>>();
    let experimental = lists.ordered.iter().copied().map(Entry::Package).collect::<Vec<_>>();
    // The old More page is the opened "Experimental" group.
    let more = *view == View::More;
    [
        (GroupId::Installed, installed),
        (GroupId::BuiltIn, built_in),
        (GroupId::Experimental, experimental),
    ]
    .into_iter()
    .filter_map(|(id, all)| {
        let open = expanded.contains(&id) || (more && id == GroupId::Experimental);
        let mut hidden = 0;
        let entries = if !query.is_empty() {
            all.into_iter().filter(|entry| entry.matches(query, &resolve)).collect()
        } else {
            let collapsed = collapsed(id, &all, view, lists);
            hidden = all.len() - collapsed.len();
            if open { all } else { collapsed }
        };
        (!entries.is_empty()).then_some(Group {
            id,
            entries,
            hidden,
            expanded: open,
        })
    })
    .collect()
}

/// The lists without the packages a section shows itself.
pub fn without<'a>(lists: &ListDerivation<'a>, owned: &[String]) -> ListDerivation<'a> {
    let kept = |all: &[&'a PackageView]| {
        all.iter()
            .copied()
            .filter(|pkg| !owned.contains(&pkg.name))
            .collect::<Vec<_>>()
    };
    ListDerivation {
        listed: kept(&lists.listed),
        mine: kept(&lists.mine),
        official: kept(&lists.official),
        ordered: kept(&lists.ordered),
        pinned: lists.pinned.clone(),
        extensions: kept(&lists.extensions),
        more: kept(&lists.more),
    }
}

/// Put the section before "Experimental".
pub fn add_section<'a>(
    groups: &mut Vec<Group<'a>>,
    rows: &'a [SectionRow],
    view: &View,
    expanded: &BTreeSet<GroupId>,
    query: &str,
) {
    let query = query.trim();
    let open = expanded.contains(&GroupId::Connectors);
    let resolve = |_: &LocalizedText| String::new();
    let mut entries = rows.iter().map(Entry::Section).collect::<Vec<_>>();
    let mut hidden = 0;
    if !query.is_empty() {
        entries.retain(|entry| entry.matches(query, &resolve));
    } else {
        let closed = rows
            .iter()
            .enumerate()
            .filter(|(index, row)| *index < SECTION_SHOWN || row.on || Entry::Section(row).selected(view))
            .map(|(_, row)| Entry::Section(row))
            .collect::<Vec<_>>();
        hidden = entries.len() - closed.len();
        if !open {
            entries = closed;
        }
    }
    if entries.is_empty() {
        return;
    }
    let at = groups
        .iter()
        .position(|group| group.id == GroupId::Experimental)
        .unwrap_or(groups.len());
    let group = Group {
        id: GroupId::Connectors,
        entries,
        hidden,
        expanded: open,
    };
    groups.insert(at, group);
}

/// A closed group: the first installed plugins, or the experimental ones that
/// aren't held back. The selected plugin stays in sight.
fn collapsed<'a>(id: GroupId, all: &[Entry<'a>], view: &View, lists: &ListDerivation<'a>) -> Vec<Entry<'a>> {
    match id {
        GroupId::BuiltIn | GroupId::Connectors => all.to_vec(),
        GroupId::Experimental => all
            .iter()
            .copied()
            .filter(|entry| {
                entry.selected(view)
                    || matches!(entry, Entry::Package(pkg) if lists.pinned.contains(pkg.name.as_str()))
            })
            .collect(),
        GroupId::Installed => {
            let mut shown = all.iter().copied().take(INSTALLED_SHOWN).collect::<Vec<_>>();
            if let Some(selected) = all.iter().skip(INSTALLED_SHOWN).find(|entry| entry.selected(view)) {
                shown.pop();
                shown.push(*selected);
            }
            shown
        }
    }
}

/// One line of the column, each of a fixed height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Space(f32),
    Title(usize),
    Row(usize, usize),
    More(usize),
}

impl Line {
    pub fn height(self) -> f32 {
        match self {
            Self::Space(height) => height,
            Self::Title(_) => TITLE_HEIGHT,
            Self::Row(..) => ROW_HEIGHT + ROW_GAP,
            Self::More(_) => MORE_HEIGHT,
        }
    }
}

pub fn lines(groups: &[Group<'_>]) -> Vec<Line> {
    let mut lines = vec![Line::Space(LIST_TOP)];
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            lines.push(Line::Space(GROUP_GAP));
        }
        lines.push(Line::Title(index));
        lines.extend((0..group.entries.len()).map(|row| Line::Row(index, row)));
        if group.hidden > 0 {
            lines.push(Line::More(index));
        }
    }
    lines.push(Line::Space(GROUP_GAP));
    lines
}

/// The lines to draw at a scroll place, with the heights of those left out above and below.
pub fn visible(lines: &[Line], scrolled: f32, view_height: f32) -> (Range<usize>, f32, f32) {
    let total: f32 = lines.iter().map(|line| line.height()).sum();
    // A list that just got shorter is still scrolled past its new end.
    let scrolled = scrolled.min((total - view_height).max(0.0)).max(0.0);
    let (from, to) = (scrolled - OVERSCAN, scrolled + view_height + OVERSCAN);
    let (mut top, mut first, mut last, mut above, mut drawn) = (0.0, None, 0, 0.0, 0.0);
    for (index, line) in lines.iter().enumerate() {
        let bottom = top + line.height();
        if bottom > from && top < to {
            if first.is_none() {
                first = Some(index);
                above = top;
            }
            last = index + 1;
            drawn += line.height();
        }
        top = bottom;
    }
    let first = first.unwrap_or(0);
    (first..last.max(first), above, (total - above - drawn).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::{
        u151a::page_model::derive_lists,
        u153b::protocol::{Availability, Bundle},
    };

    fn pkg(name: &str, official: bool, enabled: bool) -> PackageView {
        Bundle {
            name: name.into(),
            official,
            availability: Availability::Profile,
            install_target: None,
            version: None,
            description: None,
            meta: None,
            installed: true,
            listed_by_default: None,
            source: None,
            optional: official,
            removable: true,
            update: None,
            enabled,
            read_only_reason: None,
            error: None,
            rows: Vec::new(),
        }
    }

    fn names(group: &Group<'_>) -> Vec<String> {
        group
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Package(pkg) => pkg.name.clone(),
                Entry::Item(item) => item.id.clone(),
                Entry::Section(row) => row.key.clone(),
            })
            .collect()
    }

    fn inventory() -> Vec<PackageView> {
        let mut packages: Vec<_> = (0..12).map(|i| pkg(&format!("mine-{i:02}"), false, true)).collect();
        packages.push(pkg("@deepseek-ai/dsh-timeline", true, false));
        packages.push(pkg("@deepseek-ai/dsh-experimental-session-search", true, true));
        packages.push(pkg("@deepseek-ai/dsh-experimental-voice-input-bundle", true, false));
        packages
    }

    fn items() -> Vec<OfficialItem> {
        vec![OfficialItem {
            id: "shell".into(),
            label: "Shell".into(),
            icon: None,
        }]
    }

    #[test]
    fn groups_come_in_order_and_closed_ones_keep_what_is_on_or_selected() {
        let (packages, items) = (inventory(), items());
        let lists = derive_lists(&packages);
        let closed = BTreeSet::new();
        let resolve = |_: &LocalizedText| String::new();
        let groups_at = |view: &View| groups(&lists, &items, view, &closed, "", resolve);

        let shown = groups_at(&View::List);
        assert_eq!(
            shown.iter().map(|group| group.id).collect::<Vec<_>>(),
            [GroupId::Installed, GroupId::BuiltIn, GroupId::Experimental]
        );
        assert_eq!((shown[0].entries.len(), shown[0].hidden), (10, 2));
        assert_eq!(
            names(&shown[2]),
            [
                "@deepseek-ai/dsh-experimental-voice-input-bundle",
                "@deepseek-ai/dsh-experimental-session-search"
            ]
        );
        assert_eq!(shown[2].hidden, 1);

        let view = View::Package {
            name: "mine-11".into(),
            origin: Default::default(),
        };
        let selected = groups_at(&view);
        assert_eq!(selected[0].entries.len(), 10);
        assert_eq!(names(&selected[0])[9], "mine-11");
        assert_eq!(groups_at(&View::More)[2].entries.len(), 3);
    }

    #[test]
    fn search_finds_a_package_name_and_a_title_of_another_language() {
        let mut packages = inventory();
        packages[0].meta = Some(dsh_meta("Weather", "天气预报"));
        let items = items();
        let lists = derive_lists(&packages);
        let closed = BTreeSet::new();
        let resolve = |_: &LocalizedText| "Weather".to_owned();
        let find = |query: &str| {
            groups(&lists, &items, &View::List, &closed, query, resolve)
                .iter()
                .flat_map(names)
                .collect::<Vec<_>>()
        };
        assert_eq!(find("天气"), ["mine-00"]);
        assert_eq!(find("mine-11"), ["mine-11"]);
        assert_eq!(find("shl"), ["shell"]);
        assert!(find("nothing like this").is_empty());
    }

    fn dsh_meta(english: &str, chinese: &str) -> crate::units::u153b::protocol::Metadata {
        crate::units::u153b::protocol::Metadata {
            title: Some(LocalizedText::Translations {
                english: english.into(),
                values: [("zh".to_owned(), chinese.to_owned())].into_iter().collect(),
            }),
            description: None,
            icon: None,
            error: None,
        }
    }

    fn row(key: &str, label: &str, on: bool, package: Option<&str>) -> SectionRow {
        SectionRow {
            key: key.into(),
            label: label.into(),
            names: Vec::new(),
            package: package.map(str::to_owned),
            picture: None,
            on,
            failed: false,
            switch: None,
        }
    }

    #[test]
    fn the_section_stands_before_experimental_and_keeps_what_is_on_or_selected_in_sight() {
        let (packages, items) = (inventory(), items());
        let lists = derive_lists(&packages);
        let mut rows: Vec<_> = (0..9).map(|i| row(&format!("server:{i}"), &format!("s{i}"), i == 7, None)).collect();
        rows.push(row("connector:linear", "Linear", false, Some("mine-00")));
        let closed = BTreeSet::new();
        let at = |view: &View, expanded: &BTreeSet<GroupId>, query: &str| {
            let lists = without(&derive_lists(&packages), &["mine-00".into()]);
            let mut shown = groups(&lists, &items, view, expanded, query, |_| String::new());
            add_section(&mut shown, &rows, view, expanded, query);
            shown
                .iter()
                .map(|group| (group.id, names(group), group.hidden))
                .collect::<Vec<_>>()
        };
        assert!(lists.mine.iter().any(|pkg| pkg.name == "mine-00"));

        let shown = at(&View::List, &closed, "");
        assert_eq!(
            shown.iter().map(|group| group.0).collect::<Vec<_>>(),
            [GroupId::Installed, GroupId::BuiltIn, GroupId::Connectors, GroupId::Experimental]
        );
        assert!(!shown[0].1.contains(&"mine-00".to_owned()), "the section lists it");
        let keys = ["server:0", "server:1", "server:2", "server:3", "server:4", "server:5", "server:7"];
        assert_eq!((shown[2].1.clone(), shown[2].2), (keys.map(str::to_owned).to_vec(), 3));

        let open = View::Package {
            name: "mine-00".into(),
            origin: Default::default(),
        };
        assert_eq!(at(&open, &closed, "")[2].1.last().unwrap(), "connector:linear");
        let server = View::TabPage {
            tab: "connectors".into(),
            page: "server:8".into(),
        };
        assert_eq!(at(&server, &closed, "")[2].1.last().unwrap(), "server:8");
        assert_eq!(at(&View::List, &[GroupId::Connectors].into(), "")[2].1.len(), 10);
        assert_eq!(at(&View::List, &closed, "linear")[0].1, ["connector:linear"]);
    }

    #[test]
    fn the_column_width_stays_in_its_range() {
        assert_eq!(clamp_width(100.0), 228.0);
        assert_eq!(clamp_width(260.0), 260.0);
        assert_eq!(clamp_width(900.0), 320.0);
        assert_eq!(clamp_width(f32::NAN), 228.0);
    }

    #[test]
    fn only_lines_near_the_view_are_drawn_and_the_height_stays() {
        let lines = vec![Line::Row(0, 0); 1_000];
        let total = 36_000.0;
        for scrolled in [0.0, 5_000.0, total, total * 2.0] {
            let (range, above, below) = visible(&lines, scrolled, 600.0);
            assert!(range.len() <= 29, "{range:?}");
            assert!(!range.is_empty());
            assert_eq!(above + below + range.len() as f32 * 36.0, total);
        }
        assert_eq!(visible(&lines, total * 2.0, 600.0).0.end, 1_000);
    }
}
