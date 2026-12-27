//! What a client half does to the page itself, beyond drawing in its slots:
//! the facts [`super::level`] decides from. A heuristic like [`super::scan`].

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::ShellRegion;
use super::scan::{HOSTED_ANCHORS, Source, close, depth, regions_for_selector};

/// Something a client half does that only the original's page can show.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum PageNeed {
    /// Finds or restyles elements of this part of the window.
    Region(ShellRegion),
    /// Finds elements of the page that are neither its own nor provided.
    Elements,
    /// Looks for page elements the scan cannot name.
    UnreadQuery,
    /// Styles the page as a whole, or elements everywhere on it.
    Style,
    /// Watches the whole page for changes without looking for provided elements.
    Watch,
    /// Puts elements of its own on the page body.
    BodyMount,
    /// Listens to pasting, dropping, typing or selecting anywhere on the page.
    Input,
    /// Registers completions, shortcuts, menu entries or file previews.
    Services,
    /// Asks for a service that only the original's page has.
    PageService,
    /// Replaces functions of the browser.
    BrowserPatch,
    /// Runs code or loads a stylesheet the scan cannot read.
    UnreadCode,
    /// Registers into a slot the scan cannot name.
    UnreadSlot,
    /// Names a client half that is not in the package.
    UnreadClient,
}

/// Everything the level decision needs to know about a client half that the
/// slot routes do not say.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(default)]
pub struct PageUse {
    /// Whether the original loads a client half that does anything.
    pub client: bool,
    /// Every slot a client half registers into.
    pub slots: Vec<String>,
    pub needs: Vec<PageNeed>,
    /// Slots the package opens inside its own entries.
    pub own_slots: Vec<String>,
    /// Slots whose entry opens slots of its own.
    pub nested_slots: Vec<String>,
    /// Sets theme tokens or the page background, which the native shell reads.
    pub themes: bool,
    /// Names the code blocks of replies, which the native shell provides.
    pub code_blocks: bool,
}

macro_rules! pattern {
    ($name:ident, $source:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($source).expect("valid pattern"));
    };
}

pattern!(
    PAGE_QUERY,
    r"\b(?:document|ownerDocument)\s*[?!]?\.\s*(?:(?:body|documentElement)\s*[?!]?\.\s*)?(querySelectorAll|querySelector|getElementById|getElementsByClassName|getElementsByTagName|getElementsByName|elementsFromPoint|elementFromPoint)\s*\("
);
pattern!(
    ELEMENT_QUERY,
    r"\.\s*(?:closest|matches|querySelector|querySelectorAll)\s*\("
);
// Calls whose literal argument names something looked for, not something made.
pattern!(
    LOOKUP,
    r"\b(?:getElementById|getElementsByClassName|getElementsByTagName|getElementsByName|contains|closest|matches|querySelector|querySelectorAll)\s*\(\s*"
);
pattern!(
    BODY_MOUNT,
    r"\bdocument\s*\.\s*(?:body|documentElement)\s*\.\s*(?:append|appendChild|prepend|insertBefore|insertAdjacentElement|insertAdjacentHTML|replaceChildren)\s*\("
);
pattern!(PORTAL, r"\bcreatePortal\s*\(");
pattern!(PAGE_ROOT, r"\bdocument\s*\.\s*(?:body|documentElement)\b");
pattern!(WHOLE_PAGE, r"^\s*document\s*$|\bdocument\s*\.\s*(?:body|documentElement)\b");
// A mounted element that is gone again at once: a copy or download helper.
pattern!(TEMPORARY, r"\bexecCommand\s*\(|\.\s*click\s*\(\s*\)");
pattern!(HEAD_ELEMENT, r#"createElement\s*\(\s*['"`](?:style|script|link)['"`]"#);
pattern!(LOADED_FILE, r#"\b(?:createElement|jsxs?|h)\s*\(\s*['"`](script|link)['"`]"#);
pattern!(STYLESHEET_LINK, r#"['"`]stylesheet['"`]"#);
pattern!(OBSERVE, r"\.\s*observe\s*\(");
pattern!(
    PAGE_INPUT,
    r"\b(?:document|window|globalThis)\s*\.\s*(?:(?:body|documentElement)\s*\.\s*)?addEventListener\s*\(\s*"
);
pattern!(
    SERVICES,
    r"\b(?:inputTriggers|shortcuts|contextMenus|documentPreviews)\s*[?!]?\.\s*(?:register|registerFixed|add|provide)\s*\(|\.\s*registerSource\s*\("
);
/// Services that take such entries, also when the code keeps them in a variable.
const ENTRY_SERVICES: [&str; 3] = ["contextMenus", "inputTriggers", "shortcuts"];
/// Services of the original's page that the slim page of the native window
/// lacks. Some are common words, so a use counts only on a context.
const PAGE_SERVICES: [&str; 16] = [
    "accountUi",
    "actionCards",
    "chatFileMentions",
    "commandUi",
    "cordisInspect",
    "documentPreviews",
    "dynamicCordisRunner",
    "feedbackUi",
    "fileActions",
    "jobs",
    "modelDirectories",
    "pluginChanges",
    "pluginNavigation",
    "sessionLogDownload",
    "timer",
    "userQuestionPanels",
];
pattern!(CONTEXT_MEMBER, r"(?-u:\b)(?:ctx|context)\s*[?!]?\.\s*([A-Za-z]+)");
pattern!(CONTEXT_GET, r#"(?-u:\b)(?:ctx|context)\s*[?!]?\.\s*get\s*\(\s*['"`]([A-Za-z]+)['"`]"#);
pattern!(INJECT, r"(?-u:\b)inject\s*[=:(]\s*(?:\[[^\]]*|\{[^}]*)");
pattern!(QUOTED_NAME, r#"['"`]([A-Za-z]+)['"`]|([A-Za-z]+)\s*:"#);
pattern!(
    BROWSER_PATCH,
    r"\b(?:Element|HTMLElement|HTML[A-Za-z]+Element|Node|Document|DocumentFragment|Window|EventTarget|History|Storage|XMLHttpRequest|WebSocket|EventSource|Response|Request|CSSStyleSheet|CSSStyleDeclaration)\s*\.\s*prototype\s*\.\s*[A-Za-z_$][\w$]*\s*=[^=]|\b(?:window|globalThis|self)\s*\.\s*(?:fetch|WebSocket|EventSource|XMLHttpRequest|open|getComputedStyle|requestAnimationFrame|matchMedia)\s*=[^=]|\bhistory\s*\.\s*(?:pushState|replaceState)\s*=[^=]|\bcustomElements\s*\.\s*define\s*=[^=]"
);
pattern!(
    UNREAD_CODE,
    r"(?:^|[^.\w$])(?:eval|new\s+Function|import)\s*\("
);
pattern!(
    ROOT_STYLE,
    r"\bdocument\s*\.\s*(?:body|documentElement)\s*\.\s*style\s*\.\s*([A-Za-z]+)\s*(=[^=]|\()"
);
pattern!(
    PAGE_CLASS,
    r"\bdocument\s*\.\s*(?:body|documentElement)\s*\.\s*(?:classList\s*\.\s*(?:add|toggle)|setAttribute|toggleAttribute)\s*\(\s*"
);
pattern!(DATASET, r"(\bdocument\s*\.\s*(?:body|documentElement)\s*\.\s*)?\bdataset\s*\.\s*([A-Za-z][\w]*)\s*=[^=]");
pattern!(OVERRIDE_TOKENS, r"\.\s*overrideTokens\s*\(");
pattern!(ID_FROM, r"(?:\.\s*id\s*=|\bid\s*:)\s*([A-Za-z_$][\w$]*)");
pattern!(SET_ID, r#"\bsetAttribute\s*\(\s*['"`]\s*['"`]\s*,\s*([A-Za-z_$][\w$]*)"#);
// Where markup or code gives an element its classes.
pattern!(CLASS_LIST, r#"\b(?:className|class|classList\s*\.\s*(?:add|toggle))\s*[:=(]\s*\{?\s*\\?['"`]([^'"`\\]*)"#);
pattern!(WORD, r"[A-Za-z_][\w-]*");
pattern!(WHOLE_IDENT, r"^\s*([A-Za-z_$][\w$]*)\s*$");
pattern!(INTERPOLATION, r"\$\{\s*([^{}]*?)\s*\}");
pattern!(REGISTER, r"\.\s*register\s*\(");
pattern!(CHILDREN, r"\bchildren\s*:\s*\{");
pattern!(CHILD_SLOT, r#"['"`]([A-Za-z0-9_.:\-]+)['"`]\s*:"#);
pattern!(CSS_BLOCK, r"([^{}]+)\{([^{}]*)\}");
pattern!(CSS_COMMENT, r"(?s)/\*.*?\*/");
pattern!(DECLARATION, r"(?:^|;)\s*(--[\w-]+|-?[a-z][a-z-]*)\s*:\s*([^;]+)");
pattern!(
    TOKEN,
    r#"\[\s*([\w-]+)\s*(?:[~|^$*]?=\s*(?:"([^"]*)"|'([^']*)'|([^\]\s]*)))?[^\]]*\]|#([\w-]+)|\.([\w-]+)|(::?[\w-]+)|([A-Za-z][\w-]*|\*)"#
);
// A class name as the original's CSS modules spell it, such as `EvIC1a_status`.
pattern!(MODULE_CLASS, r"^[A-Za-z0-9-]{5,8}_[A-Za-z]");

/// The part of such a name that all classes of one stylesheet share.
fn module(class: &str) -> &str {
    class.split_once('_').map_or(class, |(module, _)| module)
}

/// What a placeholder in a template becomes in a selector.
const UNKNOWN_PART: &str = "UNREADPART";

/// Attributes of the page root that say which theme is on.
const THEME_ATTRIBUTES: [&str; 5] = [
    "data-theme",
    "data-color-mode",
    "data-color-scheme",
    "data-appearance",
    "data-ds-dark-theme",
];

/// Element names that exist in every page and hold nothing visible.
const HEAD_ELEMENTS: [&str; 6] = ["head", "style", "link", "meta", "script", "title"];

/// Root properties that neither show in the native shell nor hide anything.
const PLAIN_ROOT_PROPERTIES: [&str; 16] = [
    "color-scheme",
    "margin",
    "padding",
    "overflow",
    "overflow-x",
    "overflow-y",
    "overscroll-behavior",
    "height",
    "min-height",
    "width",
    "box-sizing",
    "cursor",
    "user-select",
    "-webkit-user-select",
    "scroll-behavior",
    "pointer-events",
];

/// What one selector reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// Elements of the plugin, or nothing visible.
    Own,
    /// Composer anchors or code blocks the native shell gives plugins.
    Provided,
    /// `html`, `body` or `:root`.
    Root,
    /// Elements by kind, wherever they are, and the regions such a kind is in.
    Everywhere(BTreeSet<ShellRegion>),
    /// Elements of the page.
    Page(BTreeSet<ShellRegion>),
    Unread,
}

#[derive(Default)]
struct Compound {
    own: bool,
    provided: bool,
    root: bool,
    /// Part of the selector that names something the plugin does not make.
    foreign: String,
    kind: bool,
    pseudo: bool,
    unread: bool,
}

struct Names<'a> {
    /// Words of string literals that name something the plugin makes.
    own: HashSet<&'a str>,
    /// Its own stylesheets, by the prefix their classes share.
    modules: HashSet<&'a str>,
    own_attributes: HashSet<String>,
    /// Names the plugin only puts on the page root.
    root: HashSet<String>,
    /// Identifiers whose value becomes an element's id.
    ids: HashSet<&'a str>,
}

impl<'a> Names<'a> {
    fn new(source: &'a Source<'a>) -> Self {
        let (raw, code) = (source.raw, source.code.as_str());
        let looked_up: HashSet<usize> = LOOKUP.find_iter(code).map(|call| call.end() + 1).collect();
        let mut own = HashSet::new();
        for &(from, to) in &source.literals {
            if looked_up.contains(&from) {
                continue;
            }
            let text = &raw[from..to];
            for word in WORD.find_iter(text) {
                // A plain word such as `sidebar` may be anything.
                if distinctive(word.as_str()) && !named_in_a_selector(text, word.start()) {
                    own.insert(word.as_str());
                }
            }
        }
        for list in CLASS_LIST.captures_iter(raw) {
            let classes = list.get(1).expect("classes");
            own.extend(raw[classes.start()..classes.end()].split_ascii_whitespace());
        }
        let literal_at = |at: usize| source.string_at(at);
        let mut root: HashSet<String> = PAGE_CLASS
            .find_iter(code)
            .filter_map(|call| literal_at(call.end()))
            .collect();
        let mut own_attributes = HashSet::new();
        for found in DATASET.captures_iter(code) {
            let mut name = String::from("data-");
            for c in found[2].chars() {
                if c.is_ascii_uppercase() {
                    name.push('-');
                }
                name.push(c.to_ascii_lowercase());
            }
            if found.get(1).is_some() {
                root.insert(name);
            } else {
                own_attributes.insert(name);
            }
        }
        let ids = ID_FROM
            .captures_iter(code)
            .chain(SET_ID.captures_iter(code))
            .map(|found| {
                let name = found.get(1).expect("name");
                &raw[name.start()..name.end()]
            })
            .collect();
        Self {
            modules: own.iter().filter(|name| MODULE_CLASS.is_match(name)).map(|name| module(name)).collect(),
            own,
            own_attributes,
            root,
            ids,
        }
    }

    fn makes(&self, name: &str) -> bool {
        self.own.contains(name) && !self.root.contains(name)
    }
}

fn distinctive(word: &str) -> bool {
    word.contains(['-', '_']) || word[1..].contains(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Whether the word at `at` of `text` is a class, id, attribute or attribute
/// value of a selector rather than a name of its own.
fn named_in_a_selector(text: &str, at: usize) -> bool {
    let before = &text.as_bytes()[at.saturating_sub(80)..at];
    if matches!(before.last(), Some(b'.' | b'#')) {
        return true;
    }
    for &byte in before.iter().rev() {
        match byte {
            b'[' => return true,
            b']' | b'{' | b'}' | b';' | b'<' | b'>' => return false,
            _ => {}
        }
    }
    false
}

/// `selector` split at commas outside brackets.
fn alternatives(selector: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut level, mut from) = (0usize, 0usize);
    for (at, c) in selector.char_indices() {
        match c {
            '(' | '[' => level += 1,
            ')' | ']' => level = level.saturating_sub(1),
            ',' if level == 0 => {
                parts.push(&selector[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&selector[from..]);
    parts
}

/// `selector` split at its combinators.
fn compounds(selector: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut level, mut from) = (0usize, 0usize);
    for (at, c) in selector.char_indices() {
        match c {
            '(' | '[' => level += 1,
            ')' | ']' => level = level.saturating_sub(1),
            c if level == 0 && (c.is_whitespace() || matches!(c, '>' | '+' | '~')) => {
                parts.push(&selector[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&selector[from..]);
    parts.retain(|part| !part.is_empty());
    parts
}

/// Where `compound` lists in `:not(...)` what an element must not be.
fn excluded(compound: &str) -> Vec<(usize, usize)> {
    compound
        .match_indices(":not(")
        .map(|(at, not)| {
            let from = at + not.len();
            let mut level = 1usize;
            let to = compound[from..].char_indices().find_map(|(at, c)| {
                match c {
                    '(' => level += 1,
                    ')' => level -= 1,
                    _ => {}
                }
                (level == 0).then_some(from + at)
            });
            (from, to.unwrap_or(compound.len()))
        })
        .collect()
}

/// Whether `text` can be a selector rather than code in a string.
fn is_selector(text: &str) -> bool {
    let mut open = Vec::new();
    for c in text.chars() {
        match c {
            '(' | '[' => open.push(c),
            ')' if open.pop() != Some('(') => return false,
            ']' if open.pop() != Some('[') => return false,
            '=' | '$' | '^' | '|' if open.last() != Some(&'[') => return false,
            '`' | '?' | '!' | ';' | '%' | '/' | '@' | '&' if open.is_empty() => return false,
            _ => {}
        }
    }
    open.is_empty() && text.contains(|c: char| c.is_ascii_alphanumeric() || c == '*')
}

fn mentions_code_blocks(text: &str) -> bool {
    text.contains("md-code-block") || text.contains("data-code-block")
}

/// One selector, as code or a stylesheet uses it. A stylesheet's class names
/// are the plugin's own unless they look like the original's; code that looks
/// for a class it never sets looks for the page's.
fn target(selector: &str, names: &Names, css: bool) -> Target {
    if mentions_code_blocks(selector) || selector.contains(".code-block") {
        return Target::Provided;
    }
    let mut parsed = Vec::new();
    for part in compounds(selector) {
        let mut compound = Compound::default();
        let excluded = excluded(part);
        for token in TOKEN.captures_iter(part) {
            let text = &token[0];
            let was_own = compound.own;
            let foreign = |compound: &mut Compound| {
                compound.foreign.push_str(text);
                compound.foreign.push(' ');
            };
            if let Some(attribute) = token.get(1) {
                let name = attribute.as_str();
                let value = [2, 3, 4].iter().find_map(|at| token.get(*at)).map_or("", |value| value.as_str());
                if HOSTED_ANCHORS.contains(&name) {
                    compound.provided = true;
                } else if name == "data-slot" {
                    foreign(&mut compound);
                } else if THEME_ATTRIBUTES.contains(&name) || names.root.contains(name) {
                    compound.root = true;
                } else if name.starts_with("data-plugin")
                    || names.own_attributes.contains(name)
                    || names.makes(name)
                {
                    compound.own = true;
                } else if matches!(name, "class" | "id") {
                    if value.contains(UNKNOWN_PART) {
                        compound.unread = true;
                    } else if value.contains(['-', '_']) && names.own.iter().any(|own| own.starts_with(value)) {
                        compound.own = true;
                    } else {
                        foreign(&mut compound);
                    }
                } else if name.starts_with("data-") && !matches!(name, "data-state" | "data-side" | "data-orientation") {
                    foreign(&mut compound);
                } else {
                    compound.kind = true;
                }
            } else if let Some(id) = token.get(5) {
                if id.as_str().contains(UNKNOWN_PART) {
                    compound.unread = true;
                } else if matches!(id.as_str(), "root" | "app") {
                    foreign(&mut compound);
                } else if css || names.makes(id.as_str()) {
                    compound.own = true;
                } else {
                    foreign(&mut compound);
                }
            } else if let Some(class) = token.get(6) {
                let class = class.as_str();
                if names.root.contains(class) {
                    compound.root = true;
                } else if names.makes(class) || (css && (!MODULE_CLASS.is_match(class) || names.modules.contains(module(class)))) {
                    compound.own = true;
                } else if class.contains(UNKNOWN_PART) {
                    compound.unread = true;
                } else {
                    foreign(&mut compound);
                }
            } else if let Some(pseudo) = token.get(7) {
                if pseudo.as_str() == ":root" {
                    compound.root = true;
                } else {
                    compound.pseudo |= pseudo.as_str().starts_with("::")
                        || matches!(pseudo.as_str(), ":before" | ":after");
                }
            } else {
                match &text.to_ascii_lowercase()[..] {
                    "html" | "body" => compound.root = true,
                    name if name.contains('-') && names.own.contains(name) => compound.own = true,
                    _ => compound.kind = true,
                }
            }
            // `button:not(.its-class)` is every button but its own.
            let at = token.get(0).expect("token").start();
            if excluded.iter().any(|(from, to)| (*from..*to).contains(&at)) {
                compound.own = was_own;
            }
        }
        // A class it puts on a provided anchor is its own business.
        if compound.provided && !compound.foreign.contains('[') {
            compound.foreign.clear();
        }
        // `body.its-class` is still the page's body.
        if compound.root {
            compound.own = false;
        }
        parsed.push(compound);
    }
    let own = parsed.iter().rposition(|part| part.own);
    let foreign = parsed.iter().rposition(|part| !part.foreign.is_empty());
    if own.is_some() && own >= foreign {
        return Target::Own;
    }
    if foreign.is_some() {
        let named: String = parsed.iter().map(|part| part.foreign.as_str()).collect();
        // The page's frame itself is no region of its own.
        if matches!(named.trim(), "#root" | "#app") {
            return Target::Page(BTreeSet::new());
        }
        let regions = regions_for_selector(&named);
        // An attribute it does not know, but inside elements of its own.
        if own.is_some() && regions.is_empty() && !named.replace("[data-slot-", "").contains(['.', '#']) {
            return Target::Own;
        }
        return Target::Page(regions);
    }
    if parsed.iter().any(|part| part.unread) {
        return Target::Unread;
    }
    if parsed.iter().any(|part| part.provided) {
        return Target::Provided;
    }
    match parsed.last() {
        Some(last) if last.root && !last.kind && !last.pseudo => Target::Root,
        Some(_) => Target::Everywhere(regions_for_selector(selector)),
        None => Target::Own,
    }
}

struct Finder<'a> {
    source: &'a Source<'a>,
    names: Names<'a>,
    needs: BTreeSet<PageNeed>,
    themes: bool,
    /// Whether the code looks for something the native shell provides.
    provided: bool,
    code_blocks: bool,
}

/// Whether the code asks for one of the original's `services` by name.
fn asks_for(source: &Source, services: &[&str]) -> bool {
    let known = |name: regex::Match| services.contains(&name.as_str());
    // Names in an `inject` list are strings, which `code` leaves out.
    CONTEXT_GET.captures_iter(source.raw).any(|found| found.get(1).is_some_and(known))
        || INJECT.find_iter(source.raw).any(|list| {
            QUOTED_NAME
                .captures_iter(list.as_str())
                .any(|name| name.get(1).or(name.get(2)).is_some_and(known))
        })
}

/// What `source` does to the page. The original loads no stylesheet files of a
/// plugin; its styles are strings in the client code.
pub(crate) fn page_use(source: &Source) -> PageUse {
    let mut finder = Finder {
        names: Names::new(source),
        source,
        needs: BTreeSet::new(),
        themes: OVERRIDE_TOKENS.is_match(&source.code),
        provided: false,
        code_blocks: mentions_code_blocks(source.raw),
    };
    finder.queries();
    finder.mounts();
    finder.listeners();
    finder.root_styles();
    for &(from, to) in &source.literals {
        finder.stylesheet(&source.raw[from..to]);
    }
    for (pattern, need) in [
        (&*SERVICES, PageNeed::Services),
        (&*BROWSER_PATCH, PageNeed::BrowserPatch),
    ] {
        if pattern.is_match(&source.code) {
            finder.needs.insert(need);
        }
    }
    if asks_for(source, &ENTRY_SERVICES) {
        finder.needs.insert(PageNeed::Services);
    }
    let on_context = |found: regex::Captures| found.get(1).is_some_and(|name| PAGE_SERVICES.contains(&name.as_str()));
    if CONTEXT_MEMBER.captures_iter(&source.code).any(on_context) || asks_for(source, &PAGE_SERVICES) {
        finder.needs.insert(PageNeed::PageService);
    }
    if finder.unread_code() {
        finder.needs.insert(PageNeed::UnreadCode);
    }
    if source.unread_slot() {
        finder.needs.insert(PageNeed::UnreadSlot);
    }
    let (own_slots, nested_slots) = finder.slots_of_its_own();
    let slots: BTreeSet<String> = source.registrations().into_iter().map(|registration| registration.slot).collect();
    PageUse {
        client: true,
        slots: slots.into_iter().collect(),
        needs: finder.needs.into_iter().collect(),
        own_slots,
        nested_slots,
        themes: finder.themes,
        code_blocks: finder.code_blocks,
    }
}

impl<'a> Finder<'a> {
    fn arguments(&self, open: usize) -> Vec<(usize, usize)> {
        self.source.arguments(open)
    }

    /// The code an argument stands for: its own, or its name's definition.
    fn meaning(&self, (from, to): (usize, usize)) -> (usize, usize) {
        WHOLE_IDENT
            .captures(&self.source.code[from..to])
            .and_then(|name| self.source.definition(&name[1], from))
            .unwrap_or((from, to))
    }

    /// The string an argument stands for, with a mark for each unread part.
    fn text(&self, argument: (usize, usize)) -> Option<String> {
        let (from, to) = argument;
        let text = match self.source.string_at(from) {
            Some(_) if self.source.code[from..to].contains('+') => {
                let pieces = self.source.literals.iter().filter(|piece| from <= piece.0 && piece.1 <= to);
                let mut text = pieces.map(|&(from, to)| &self.source.raw[from..to]).collect::<Vec<_>>().join(UNKNOWN_PART);
                if !self.source.code[from..to].trim_end().ends_with(['\'', '"', '`']) {
                    text.push_str(UNKNOWN_PART);
                }
                text
            }
            Some(text) => text,
            None => {
                let name = WHOLE_IDENT.captures(&self.source.code[argument.0..argument.1])?;
                self.source.bound_string(&name[1], from)?
            }
        };
        Some(
            INTERPOLATION
                .replace_all(&text, |part: &regex::Captures| {
                    self.source
                        .bound_string(&part[1], from)
                        .unwrap_or_else(|| UNKNOWN_PART.to_owned())
                })
                .into_owned(),
        )
    }

    fn reach(&mut self, target: Target) {
        match target {
            Target::Own => {}
            Target::Provided => self.provided = true,
            Target::Root => {}
            Target::Page(regions) | Target::Everywhere(regions) if regions.is_empty() => {
                self.needs.insert(PageNeed::Elements);
            }
            Target::Page(regions) | Target::Everywhere(regions) => {
                self.needs.extend(regions.into_iter().map(PageNeed::Region));
            }
            Target::Unread => self.unread(),
        }
    }

    /// Bundlers keep selectors away from the query, so in a client that names
    /// code blocks an unread query is taken to be the one for them.
    fn unread(&mut self) {
        if self.code_blocks {
            self.provided = true;
        } else {
            self.needs.insert(PageNeed::UnreadQuery);
        }
    }

    fn queries(&mut self) {
        let code = &self.source.code;
        let mut page_calls = HashSet::new();
        for found in PAGE_QUERY.captures_iter(code) {
            let open = found.get(0).expect("match").end() - 1;
            page_calls.insert(open);
            let argument = self.arguments(open)[0];
            let method = &found[1];
            if method.ends_with("FromPoint") {
                self.needs.insert(PageNeed::Elements);
                continue;
            }
            if method == "getElementById"
                && let Some(name) = WHOLE_IDENT.captures(&code[argument.0..argument.1])
                && self.names.ids.contains(&name[1])
            {
                continue;
            }
            let text = self.text(argument).filter(|text| method != "getElementById" || !text.contains(UNKNOWN_PART));
            let Some(text) = text else {
                // The shell gives its elements no ids of its own, so an id made
                // up while running is the plugin's.
                if method != "getElementById" {
                    self.unread();
                }
                continue;
            };
            let selector = match method {
                "getElementById" => format!("#{text}"),
                "getElementsByClassName" => format!(".{}", text.trim().replace(' ', ".")),
                "getElementsByName" => format!("[name=\"{text}\"]"),
                _ => text,
            };
            for part in alternatives(&selector) {
                let element = part.trim().split(['[', '.', '#', ':', ' ']).next().unwrap_or("");
                if HEAD_ELEMENTS.contains(&element) {
                    continue;
                }
                let known_id = part
                    .trim()
                    .strip_prefix('#')
                    .is_some_and(|id| self.source.own_ids.contains(id));
                if !known_id {
                    self.reach(target(part, &self.names, false));
                }
            }
        }
        // Looking around from an element of its own is harmless until the
        // selector names a part of the shell.
        for found in ELEMENT_QUERY.find_iter(code) {
            let open = found.end() - 1;
            if page_calls.contains(&open) {
                continue;
            }
            let Some(text) = self.text(self.arguments(open)[0]) else {
                continue;
            };
            for part in alternatives(&text) {
                match target(part, &self.names, false) {
                    Target::Page(regions) if !regions.is_empty() || part.contains("data-slot") => {
                        self.reach(Target::Page(regions));
                    }
                    Target::Provided => self.provided = true,
                    _ => {}
                }
            }
        }
    }

    fn mounts(&mut self) {
        let code = &self.source.code;
        for found in BODY_MOUNT.find_iter(code) {
            let after = (found.end() + 400).min(code.len());
            let arguments = self.arguments(found.end() - 1);
            let made = arguments.iter().any(|argument| {
                let (from, to) = self.meaning(*argument);
                HEAD_ELEMENT.is_match(&self.source.raw[from..to])
            });
            if !made && !TEMPORARY.is_match(&code[found.end()..after]) {
                self.needs.insert(PageNeed::BodyMount);
            }
        }
        for found in PORTAL.find_iter(code) {
            let onto = self.arguments(found.end() - 1).get(1).map(|target| self.meaning(*target));
            if onto.is_some_and(|(from, to)| PAGE_ROOT.is_match(&code[from..to])) {
                self.needs.insert(PageNeed::BodyMount);
            }
        }
    }

    /// Whether it runs text as code or loads a file the scan cannot name.
    fn unread_code(&self) -> bool {
        let code = &self.source.code;
        UNREAD_CODE.find_iter(code).any(|found| {
            let open = found.end() - 1;
            let end = close(code.as_bytes(), open);
            // A method called `import` or `eval`, not a call.
            if code[end..].trim_start().starts_with('{') {
                return false;
            }
            let Some(text) = self.source.string_at(open + 1) else {
                // `new Function()` alone runs nothing.
                return end > open + 2;
            };
            if found.as_str().contains("import") {
                return false;
            }
            // Text in full view, such as a bundler's "return this", and the
            // schema library's `"return " + callback`.
            self.source.code[open + 1..end].contains('+') && text != "return "
        }) || self.loads_files()
    }

    /// Whether it adds a script or stylesheet file to the page.
    fn loads_files(&self) -> bool {
        let raw = self.source.raw;
        LOADED_FILE.captures_iter(raw).any(|found| &found[1] == "script" || STYLESHEET_LINK.is_match(raw))
    }

    fn listeners(&mut self) {
        let code = &self.source.code;
        for found in OBSERVE.find_iter(code) {
            let arguments = self.arguments(found.end() - 1);
            let [watched, options] = arguments[..] else {
                continue;
            };
            let (from, to) = self.meaning(watched);
            if !WHOLE_PAGE.is_match(&code[from..to]) {
                continue;
            }
            let (from, to) = self.meaning(options);
            let options = &code[from..to];
            // Attributes of the root alone tell the theme.
            let theme_only = options.contains("attributes")
                && !options.contains("childList")
                && !options.contains("subtree");
            if !theme_only && !self.provided {
                self.needs.insert(PageNeed::Watch);
            }
        }
        for found in PAGE_INPUT.find_iter(code) {
            if self.source.string_at(found.end()).is_some_and(|event| {
                matches!(
                    &event[..],
                    "paste" | "copy" | "cut" | "drop" | "dragover" | "dragenter" | "beforeinput" | "input"
                        | "selectionchange" | "compositionstart"
                )
            }) {
                self.needs.insert(PageNeed::Input);
            }
        }
    }

    fn root_styles(&mut self) {
        let code = &self.source.code;
        for found in ROOT_STYLE.captures_iter(code) {
            let end = found.get(0).expect("match").end();
            let method = &found[1];
            if &found[2] == "(" {
                match self.source.string_at(end) {
                    Some(name) if method == "setProperty" => self.root_rule(&format!("{name}:x")),
                    // A name from a table of tokens; the native shell reads those.
                    None if method == "setProperty" => self.themes = true,
                    _ => {}
                }
                continue;
            }
            let mut name = String::new();
            for c in method.chars() {
                if c.is_ascii_uppercase() {
                    name.push('-');
                }
                name.push(c.to_ascii_lowercase());
            }
            let name = name.trim_start_matches('-');
            let prefix = if name.starts_with("webkit-") { "-" } else { "" };
            let value = self.source.string_at(end - 1).unwrap_or_else(|| "x".into());
            self.root_rule(&format!("{prefix}{name}:{value}"));
        }
    }

    /// Declarations on `html`, `body` or `:root`.
    fn root_rule(&mut self, body: &str) {
        for declaration in DECLARATION.captures_iter(body) {
            let (name, value) = (&declaration[1], &declaration[2]);
            if name.starts_with("--") {
                self.themes = true;
            } else if name.starts_with("background") {
                // The native shell takes a colour or a picture, not a gradient.
                if value.contains("gradient") {
                    self.needs.insert(PageNeed::Style);
                } else {
                    self.themes = true;
                }
            } else if !PLAIN_ROOT_PROPERTIES.contains(&name) {
                self.needs.insert(PageNeed::Style);
            }
        }
    }

    fn stylesheet(&mut self, text: &str) {
        if !text.contains('{') {
            return;
        }
        let lower = text.get(..4096).unwrap_or(text).to_ascii_lowercase();
        // A document of its own (a frame) or a shadow root styles only itself.
        if ["<html", "<!doctype", "<body", ":host"].iter().any(|mark| lower.contains(mark)) {
            return;
        }
        let text = CSS_COMMENT.replace_all(text, "");
        let text = INTERPOLATION.replace_all(&text, UNKNOWN_PART);
        for block in CSS_BLOCK.captures_iter(&text) {
            let selector = block[1].rsplit(';').next().unwrap_or("").trim();
            let body = &block[2];
            if selector.is_empty()
                || selector.starts_with('@')
                || !DECLARATION.is_match(body)
            {
                continue;
            }
            for part in alternatives(selector) {
                let part = part.trim();
                if !is_selector(part) || matches!(part, "from" | "to") {
                    continue;
                }
                match target(part, &self.names, true) {
                    Target::Root => self.root_rule(body),
                    Target::Everywhere(_) if styles_everything(part, body) => {
                        self.needs.insert(PageNeed::Style);
                    }
                    Target::Page(regions) if regions.is_empty() => {
                        self.needs.insert(PageNeed::Style);
                    }
                    Target::Page(regions) => {
                        self.needs.extend(regions.into_iter().map(PageNeed::Region));
                    }
                    _ => {}
                }
            }
        }
    }

    /// The slots its entries open, and the slots those entries sit in.
    fn slots_of_its_own(&self) -> (Vec<String>, Vec<String>) {
        let (raw, code) = (self.source.raw, &self.source.code);
        let registrations = self.source.registrations();
        let mut own = BTreeSet::new();
        let mut nested = BTreeSet::new();
        for found in REGISTER.find_iter(code) {
            let open = found.end() - 1;
            let (from, to) = self.meaning(self.arguments(open)[0]);
            let Some(object) = code[from..to].find('{').map(|at| from + at) else {
                continue;
            };
            for children in CHILDREN.find_iter(&code[object..to]) {
                if depth(code.as_bytes(), object, object + children.start()) != 1 {
                    continue;
                }
                let start = object + children.end() - 1;
                let end = close(code.as_bytes(), start).min(to);
                let names: BTreeMap<usize, &str> = CHILD_SLOT
                    .captures_iter(&raw[start..end])
                    .map(|name| name.get(1).expect("name"))
                    .filter(|name| depth(code.as_bytes(), start, start + name.start()) == 1)
                    .map(|name| (name.start(), name.as_str()))
                    .collect();
                own.extend(names.into_values().map(str::to_owned));
                nested.extend(
                    registrations
                        .iter()
                        .filter(|slot| slot.span.0 <= open && open < slot.span.1)
                        .map(|slot| slot.slot.clone()),
                );
            }
        }
        (own.into_iter().collect(), nested.into_iter().collect())
    }
}

/// Whether a rule for elements by kind changes how they look. The usual
/// `box-sizing` reset does not.
fn styles_everything(selector: &str, body: &str) -> bool {
    let subject = compounds(selector).pop().unwrap_or("");
    let kind = subject.starts_with(['*', '[', ':'])
        || subject
            .split(|c: char| !c.is_ascii_alphanumeric())
            .find(|word| !word.is_empty())
            .is_some_and(|word| ELEMENTS.contains(&&word.to_ascii_lowercase()[..]));
    kind && DECLARATION.captures_iter(body).any(|declaration| &declaration[1] != "box-sizing")
}

/// Elements a page-wide rule can restyle; anything else is not a stylesheet.
const ELEMENTS: [&str; 43] = [
    "a", "article", "aside", "blockquote", "body", "button", "canvas", "code", "details", "dialog", "div", "footer",
    "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hr", "html", "img", "input", "kbd", "label", "li", "main",
    "nav", "ol", "p", "pre", "section", "select", "span", "summary", "svg", "table", "td", "textarea", "th", "ul",
    "video",
];
