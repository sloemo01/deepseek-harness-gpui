//! Oracle-exact General-settings control inventory and behavior reducer.
//!
//! The oracle General page is one flat slot-computed column, not a set of
//! product-owned group cards. Several contributions expand to more than one
//! visual row (font settings and transcript preferences), and several rows are
//! lifetime-gated. This module is the platform-neutral contract consumed by
//! native and browser shells: row ordering/visibility, accepted values, and
//! the exact settings write each control requests. Shells own transport and
//! asynchronous acceptance; this reducer owns the user-intent semantics that
//! must not be reimplemented decoratively at each rendering layer.

/// Host settings namespaces written by the oracle rows.
pub mod settings_namespaces {
    pub const PERMISSION: &str = "permission";
    pub const LOCALE: &str = "locale";
    pub const THEME: &str = "ui-theme";
    pub const CHAT: &str = "ui-chat";
    pub const DEVELOPER_TOOLS: &str = "ui-settings";
    pub const CONVERSATION: &str = "ui-conversation";
    pub const ACTION_CARDS: &str = "action-cards";
    pub const SESSION_LOG: &str = "session-log-deepseek";
}

/// Permission preset which must pass the explicit risk-confirmation gate.
pub const FULL_ACCESS_PRESET: &str = "danger-full-access";

/// Registered language ids in oracle registration order. zh/en are built in;
/// the remaining packs are registered by the locale plugin in this order.
pub const LANGUAGE_OPTIONS: [&str; 8] = ["zh", "en", "ja", "es", "fr", "de", "ru", "pt"];

/// JSON-shaped scalar carried by one settings write. Keeping this type local
/// lets WASM and native shells map it onto their own transport value type
/// without giving this presentation contract a transport dependency.
#[derive(Clone, Debug, PartialEq)]
pub enum GeneralSettingsValue {
    Bool(bool),
    Number(u32),
    Text(String),
}

/// One `settings/mutate` set operation requested by a control.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneralSettingsMutation {
    pub namespace: &'static str,
    pub path: Vec<&'static str>,
    pub value: GeneralSettingsValue,
}

impl GeneralSettingsMutation {
    fn text(namespace: &'static str, field: &'static str, value: impl Into<String>) -> Self {
        Self {
            namespace,
            path: vec![field],
            value: GeneralSettingsValue::Text(value.into()),
        }
    }

    fn bool(namespace: &'static str, field: &'static str, value: bool) -> Self {
        Self {
            namespace,
            path: vec![field],
            value: GeneralSettingsValue::Bool(value),
        }
    }

    fn number(namespace: &'static str, field: &'static str, value: u32) -> Self {
        Self {
            namespace,
            path: vec![field],
            value: GeneralSettingsValue::Number(value),
        }
    }
}

macro_rules! string_enum {
    ($type:ident, $($variant:ident => $value:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $type { $($variant),+ }
        impl $type {
            pub const ALL: [Self; 0 $(+ { let _ = Self::$variant; 1 })+] = [$(Self::$variant),+];
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
            pub fn parse(value: &str) -> Option<Self> {
                match value { $($value => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

string_enum!(ThemePreference, Light => "light", Dark => "dark", System => "system");
string_enum!(TranscriptViewMode, Compact => "compact", Standard => "standard", Detailed => "detailed", Verbose => "verbose");
string_enum!(CollapseTiming, Completion => "completion", NextInput => "next-input");
string_enum!(FoldedReplies, All => "all", Final => "final");
string_enum!(LinkOpening, Sidebar => "sidebar", NewTab => "new-tab");
string_enum!(BusyEnterBehavior, Queue => "queue", Steer => "steer");
string_enum!(PerformanceUsageMode, Compact => "compact", Detailed => "detailed");

/// Independently configurable font roles in the oracle expansion order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontRole {
    Text,
    Code,
    Terminal,
}

impl FontRole {
    pub const ALL: [Self; 3] = [Self::Text, Self::Code, Self::Terminal];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Code => "code",
            Self::Terminal => "terminal",
        }
    }

    pub const fn size_spec(self) -> FontSizeSpec {
        match self {
            Self::Text => FontSizeSpec {
                field: "fontSize",
                min: 10,
                max: 22,
                default: 14,
            },
            Self::Code => FontSizeSpec {
                field: "codeFontSize",
                min: 10,
                max: 16,
                default: 11,
            },
            Self::Terminal => FontSizeSpec {
                field: "terminalFontSize",
                min: 10,
                max: 20,
                default: 13,
            },
        }
    }

    pub const fn family_field(self) -> &'static str {
        match self {
            Self::Text => "textFontFamily",
            Self::Code => "codeFontFamily",
            Self::Terminal => "terminalFontFamily",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontSizeSpec {
    pub field: &'static str,
    pub min: u32,
    pub max: u32,
    pub default: u32,
}

fn css_family_safe_name(name: &str) -> String {
    let without_forbidden: String = name
        .chars()
        .filter(|ch| {
            !matches!(
                ch,
                '"' | '\'' | '\\' | '<' | '>' | '\u{0}'..='\u{1f}' | '\u{7f}'
            )
        })
        .collect();
    without_forbidden
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Normalize user input exactly as `normalizeFontFamily` in the oracle theme
/// package: comma-separated names, forbidden characters dropped, whitespace
/// collapsed, generic keywords unquoted, all other names double-quoted.
pub fn normalize_font_family(value: &str) -> String {
    const GENERICS: [&str; 15] = [
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "system-ui",
        "ui-serif",
        "ui-sans-serif",
        "ui-monospace",
        "ui-rounded",
        "emoji",
        "math",
        "fangsong",
        "-apple-system",
        "blinkmacsystemfont",
    ];
    value
        .split(',')
        .map(css_family_safe_name)
        .filter(|name| !name.is_empty())
        .map(|name| {
            if GENERICS
                .iter()
                .any(|generic| *generic == name.to_ascii_lowercase())
            {
                name
            } else {
                format!("\"{name}\"")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Oracle `RiskConfirmation` state for the permission row. `acknowledged` is
/// the checkbox; the confirm action is inert until it is true.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PermissionRiskConfirmation {
    pub acknowledged: bool,
}

/// Live accepted values read by the General controls. Feature selectors which
/// the oracle publishes optimistically are updated by the reducer; controlled
/// switches are not flipped here because the oracle repaints them only from
/// accepted configuration-form state.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneralControlsState {
    pub permission: Option<String>,
    /// Client-side full-access risk dialog state. This gate is not an
    /// authorization boundary; it only reproduces the oracle's explicit
    /// acknowledgement interaction before the preference write is requested.
    pub permission_confirmation: Option<PermissionRiskConfirmation>,
    pub language: String,
    pub theme: ThemePreference,
    pub text_font_size: u32,
    pub code_font_size: u32,
    pub terminal_font_size: u32,
    pub text_font_family: String,
    pub code_font_family: String,
    pub terminal_font_family: String,
    pub fonts_open: bool,
    pub transcript_view: TranscriptViewMode,
    pub collapse_timing: CollapseTiming,
    pub folded_replies: FoldedReplies,
    pub developer_tools: bool,
    pub link_opening: LinkOpening,
    pub busy_enter: BusyEnterBehavior,
    pub performance_usage: PerformanceUsageMode,
    pub action_cards: bool,
    pub session_log_upload: bool,
}

impl Default for GeneralControlsState {
    /// Web-client oracle defaults. Desktop shells construct with
    /// [`GeneralControlsState::for_client`] because transcript defaulting is
    /// platform-specific (`standard` on desktop, `detailed` on web).
    fn default() -> Self {
        Self::for_client(false)
    }
}

impl GeneralControlsState {
    pub fn for_client(desktop: bool) -> Self {
        Self {
            permission: None,
            permission_confirmation: None,
            language: "en".into(),
            theme: ThemePreference::System,
            text_font_size: FontRole::Text.size_spec().default,
            code_font_size: FontRole::Code.size_spec().default,
            terminal_font_size: FontRole::Terminal.size_spec().default,
            text_font_family: String::new(),
            code_font_family: String::new(),
            terminal_font_family: String::new(),
            fonts_open: false,
            transcript_view: if desktop {
                TranscriptViewMode::Standard
            } else {
                TranscriptViewMode::Detailed
            },
            collapse_timing: CollapseTiming::Completion,
            folded_replies: FoldedReplies::All,
            developer_tools: false,
            link_opening: LinkOpening::Sidebar,
            busy_enter: BusyEnterBehavior::Queue,
            performance_usage: PerformanceUsageMode::Detailed,
            action_cards: false,
            session_log_upload: false,
        }
    }

    pub fn font_size(&self, role: FontRole) -> u32 {
        match role {
            FontRole::Text => self.text_font_size,
            FontRole::Code => self.code_font_size,
            FontRole::Terminal => self.terminal_font_size,
        }
    }

    fn set_font_size(&mut self, role: FontRole, px: u32) {
        match role {
            FontRole::Text => self.text_font_size = px,
            FontRole::Code => self.code_font_size = px,
            FontRole::Terminal => self.terminal_font_size = px,
        }
    }

    pub fn font_family(&self, role: FontRole) -> &str {
        match role {
            FontRole::Text => &self.text_font_family,
            FontRole::Code => &self.code_font_family,
            FontRole::Terminal => &self.terminal_font_family,
        }
    }

    fn set_font_family(&mut self, role: FontRole, value: String) {
        match role {
            FontRole::Text => self.text_font_family = value,
            FontRole::Code => self.code_font_family = value,
            FontRole::Terminal => self.terminal_font_family = value,
        }
    }
}

/// Adopt a durable transcript value. The legacy `normal` and `expanded` values
/// are read as Detailed but are never selectable or written back.
pub fn adopt_transcript_view(saved: Option<&str>, desktop: bool) -> TranscriptViewMode {
    match saved {
        Some("normal") | Some("expanded") => TranscriptViewMode::Detailed,
        Some(value) => TranscriptViewMode::parse(value).unwrap_or(if desktop {
            TranscriptViewMode::Standard
        } else {
            TranscriptViewMode::Detailed
        }),
        None => {
            if desktop {
                TranscriptViewMode::Standard
            } else {
                TranscriptViewMode::Detailed
            }
        }
    }
}

/// Composer submit gestures distinguished by the oracle submission policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerSubmitGesture {
    Enter,
    ModifiedEnter,
}

/// Effective submit operation after running/steering constraints are applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputSubmitMode {
    Queue,
    Steer,
}

/// Oracle `resolveSubmitMode`: without a running steer-capable turn every
/// gesture queues; unmodified Enter uses the user's preference while the
/// modified chord selects the opposite operation.
pub fn resolve_submit_mode(
    preferred: BusyEnterBehavior,
    running: bool,
    gesture: ComposerSubmitGesture,
    steering_available: bool,
) -> InputSubmitMode {
    if !running || !steering_available {
        return InputSubmitMode::Queue;
    }
    if gesture == ComposerSubmitGesture::Enter {
        return match preferred {
            BusyEnterBehavior::Queue => InputSubmitMode::Queue,
            BusyEnterBehavior::Steer => InputSubmitMode::Steer,
        };
    }
    match preferred {
        BusyEnterBehavior::Queue => InputSubmitMode::Steer,
        BusyEnterBehavior::Steer => InputSubmitMode::Queue,
    }
}

/// Effective destination for one ordinary Chat HTTP(S) link click. A saved
/// sidebar preference degrades to the default browser when the built-in
/// browser tab contribution is absent; it never strands the click.
pub fn resolve_chat_link_destination(
    preference: LinkOpening,
    browser_available: bool,
) -> LinkOpening {
    match (preference, browser_available) {
        (LinkOpening::Sidebar, true) => LinkOpening::Sidebar,
        _ => LinkOpening::NewTab,
    }
}

/// Local busy/error lifecycle of the developer-tools and action-cards switch
/// rows. The displayed checked value remains Host-accepted state; this model
/// only controls disabled state and the row's `role="alert"` failure copy.
///
/// Disabled composition is row-specific in the oracle and must not be folded
/// into this lifecycle: the developer-tools row disables on `busy` alone,
/// while the action-cards and session-log rows disable on
/// `busy || settings.status !== 'ready' || !settings.writable` — the mirror
/// must have published a ready value and the namespace must be writable before
/// the switch accepts input at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwitchWriteLifecycle {
    pub busy: bool,
    pub failed: bool,
}

/// Result of the ordered settings write. ConfigForm returns `false` for a
/// revision refusal and rejects only for transport/implementation failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchWriteSettlement {
    Accepted,
    Refused,
    TransportFailed,
}

impl SwitchWriteLifecycle {
    /// Oracle switch gesture prologue: clear stale failure copy and disable
    /// the controlled switch until the ordered write settles.
    pub fn begin(&mut self) {
        self.failed = false;
        self.busy = true;
    }

    /// Oracle settlement: both refusal and transport failure display the row
    /// error; busy always clears in the promise `finally` path.
    pub fn settle(&mut self, settlement: SwitchWriteSettlement) {
        self.failed = settlement != SwitchWriteSettlement::Accepted;
        self.busy = false;
    }
}

/// Oracle `code_work_view_toggle` analytics decision for the developer-tools
/// write (`ui-settings-general/src/client/index.ts`): after the ordered write
/// settles, the event fires only when the pre-write mirror held a value, the
/// requested state differs from it, and the post-write mirror now repaints the
/// requested state. The oracle captures the event timestamp immediately BEFORE
/// issuing the write, so the shell must do the same; this predicate answers
/// only whether the settled write is trackable. `previous` and `accepted` are
/// mirror reads of the `ui-settings` `enabled` field — `None` when the mirror
/// has not published a value yet.
pub fn should_track_code_work_view_toggle(
    previous: Option<bool>,
    requested: bool,
    accepted: Option<bool>,
) -> bool {
    previous.is_some_and(|before| before != requested) && accepted == Some(requested)
}

/// Session-log upload mutation state shared by the row and the shell toast.
/// Unlike the other switches, row failure copy is absent; every settlement
/// publishes a persistent toast outcome and increments its identity sequence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionLogUploadMutation {
    pub busy: bool,
    pub notice: Option<SessionLogUploadNotice>,
    pub sequence: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionLogUploadNotice {
    Saved,
    Failed,
}

impl SessionLogUploadMutation {
    /// `setEnabled` ignores a second gesture while the ordered write is busy.
    /// Returns whether this caller owns the in-flight write.
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.notice = None;
        true
    }

    pub fn settle(&mut self, accepted: bool) {
        self.busy = false;
        self.notice = Some(if accepted {
            SessionLogUploadNotice::Saved
        } else {
            SessionLogUploadNotice::Failed
        });
        self.sequence += 1;
    }

    pub fn dismiss(&mut self) {
        self.notice = None;
    }
}

/// Facts outside the flat inventory that decide whether a row exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneralControlAvailability {
    pub permission_available: bool,
    pub browser_available: bool,
    pub action_cards_served: bool,
    pub session_log_served: bool,
    pub desktop_channel_available: bool,
    pub current_version_available: bool,
}

impl Default for GeneralControlAvailability {
    fn default() -> Self {
        Self {
            permission_available: true,
            browser_available: false,
            action_cards_served: true,
            session_log_served: true,
            desktop_channel_available: false,
            current_version_available: true,
        }
    }
}

/// Visual control kind. The names are deliberately behavioral rather than
/// presentational; renderers may use their native widget implementations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneralControlKind {
    PermissionSelector,
    LanguageSelector,
    AppearanceCubes,
    FontSize { role: FontRole, expander: bool },
    FontFamily { role: FontRole },
    TranscriptViewSelector,
    CollapseTimingSelector,
    FoldedRepliesSelector,
    DeveloperToolsSwitch,
    ShortcutEditorButton,
    LinkOpeningSelector,
    BusyEnterSelector,
    PerformanceUsageSelector,
    ActionCardsSwitch,
    SessionLogSwitch,
    DesktopChannelSelector,
    CurrentVersionText,
}

/// GeneralSection's ordered outlets. A group with no visible rows is omitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GeneralGroup {
    Preferences,
    Display,
    Interaction,
    Notifications,
    Data,
    Updates,
}

impl GeneralGroup {
    pub const ALL: [Self; 6] = [Self::Preferences, Self::Display, Self::Interaction,
        Self::Notifications, Self::Data, Self::Updates];

    pub fn title(self) -> &'static str {
        match self {
            Self::Preferences => "general.group.general",
            Self::Display => "general.group.display",
            Self::Interaction => "general.group.interaction",
            Self::Notifications => "general.group.notifications",
            Self::Data => "general.group.data",
            Self::Updates => "general.group.updates",
        }
    }
}

impl GeneralControlKind {
    /// (group, contribution order); stable sorting preserves expanded subrows.
    pub fn group_order(self) -> (GeneralGroup, u8) {
        use GeneralGroup::*;
        match self {
            Self::LanguageSelector => (Preferences, 0),
            Self::AppearanceCubes => (Preferences, 1),
            Self::FontFamily { .. } | Self::FontSize { .. } => (Preferences, 2),
            Self::PermissionSelector => (Display, 0),
            Self::TranscriptViewSelector | Self::CollapseTimingSelector | Self::FoldedRepliesSelector => (Display, 12),
            Self::ActionCardsSwitch => (Display, 13),
            Self::DeveloperToolsSwitch => (Display, 15),
            Self::PerformanceUsageSelector => (Display, 30),
            Self::BusyEnterSelector => (Interaction, 0),
            Self::LinkOpeningSelector => (Interaction, 10),
            Self::ShortcutEditorButton => (Interaction, 20),
            Self::SessionLogSwitch => (Data, 90),
            Self::DesktopChannelSelector => (Updates, 100),
            Self::CurrentVersionText => (Updates, 101),
        }
    }
}

/// One visual row in oracle order. `contribution` is the slot contribution id;
/// rows expanded from one contribution share it. Locale keys are stable oracle
/// dictionary keys in the listed namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneralControlRow {
    pub row_id: &'static str,
    pub contribution: &'static str,
    pub order: i32,
    pub sequence: u32,
    pub kind: GeneralControlKind,
    pub locale_namespace: &'static str,
    pub title_key: &'static str,
    pub description_key: Option<&'static str>,
}

fn row(
    row_id: &'static str,
    contribution: &'static str,
    order: i32,
    sequence: u32,
    kind: GeneralControlKind,
    locale_namespace: &'static str,
    title_key: &'static str,
    description_key: Option<&'static str>,
) -> GeneralControlRow {
    GeneralControlRow {
        row_id,
        contribution,
        order,
        sequence,
        kind,
        locale_namespace,
        title_key,
        description_key,
    }
}

/// Project the complete flat visual inventory. This is the ordering contract
/// extracted from the live oracle: permission, language, appearance, font
/// settings, the independent transcript selectors, coding view, shortcuts,
/// link opening, busy Enter, performance/usage, action cards, session-log
/// upload, desktop channel, then current version. No group headings or cards
/// are part of the oracle inventory.
pub fn project_general_control_rows(
    state: &GeneralControlsState,
    availability: GeneralControlAvailability,
) -> Vec<GeneralControlRow> {
    let mut rows = Vec::new();
    if availability.permission_available {
        rows.push(row(
            "permission",
            "permission",
            -20,
            0,
            GeneralControlKind::PermissionSelector,
            "settings.permission",
            "title",
            Some("description"),
        ));
    }
    rows.push(row(
        "language",
        "language",
        0,
        0,
        GeneralControlKind::LanguageSelector,
        "settings.locale",
        "language.title",
        None,
    ));
    rows.push(row(
        "appearance",
        "appearance",
        10,
        0,
        GeneralControlKind::AppearanceCubes,
        "settings.theme",
        "appearance.title",
        None,
    ));
    rows.push(row(
        "font-size-text",
        "font-size",
        11,
        0,
        GeneralControlKind::FontSize {
            role: FontRole::Text,
            expander: true,
        },
        "settings.theme",
        "fontSize.text.title",
        Some("fontSize.text.description"),
    ));
    if state.fonts_open {
        rows.extend([
            row(
                "font-family-text",
                "font-size",
                11,
                1,
                GeneralControlKind::FontFamily {
                    role: FontRole::Text,
                },
                "settings.theme",
                "fontFamily.text.title",
                Some("fontFamily.text.description"),
            ),
            row(
                "font-family-code",
                "font-size",
                11,
                2,
                GeneralControlKind::FontFamily {
                    role: FontRole::Code,
                },
                "settings.theme",
                "fontFamily.code.title",
                Some("fontFamily.code.description"),
            ),
            row(
                "font-size-code",
                "font-size",
                11,
                3,
                GeneralControlKind::FontSize {
                    role: FontRole::Code,
                    expander: false,
                },
                "settings.theme",
                "fontSize.code.title",
                Some("fontSize.code.description"),
            ),
            row(
                "font-family-terminal",
                "font-size",
                11,
                4,
                GeneralControlKind::FontFamily {
                    role: FontRole::Terminal,
                },
                "settings.theme",
                "fontFamily.terminal.title",
                Some("fontFamily.terminal.description"),
            ),
            row(
                "font-size-terminal",
                "font-size",
                11,
                5,
                GeneralControlKind::FontSize {
                    role: FontRole::Terminal,
                    expander: false,
                },
                "settings.theme",
                "fontSize.terminal.title",
                Some("fontSize.terminal.description"),
            ),
        ]);
    }
    rows.extend([
        row(
            "transcript-view",
            "transcript-view",
            12,
            0,
            GeneralControlKind::TranscriptViewSelector,
            "chat",
            "settings.transcript.title",
            Some("settings.transcript.description"),
        ),
        row(
            "collapse-timing",
            "transcript-view",
            12,
            1,
            GeneralControlKind::CollapseTimingSelector,
            "chat",
            "settings.collapse.title",
            Some("settings.collapse.description"),
        ),
    ]);
    if state.transcript_view != TranscriptViewMode::Verbose {
        rows.push(row(
            "folded-replies",
            "transcript-view",
            12,
            2,
            GeneralControlKind::FoldedRepliesSelector,
            "chat",
            "settings.foldedReplies.title",
            Some("settings.foldedReplies.description"),
        ));
    }
    rows.push(row(
        "developer-tools",
        "developer-tools",
        15,
        0,
        GeneralControlKind::DeveloperToolsSwitch,
        "settings",
        "developerTools.title",
        Some("developerTools.description"),
    ));
    rows.push(row(
        "shortcuts",
        "shortcuts",
        16,
        0,
        GeneralControlKind::ShortcutEditorButton,
        "shortcuts",
        "settings",
        Some("description"),
    ));
    if availability.browser_available {
        rows.push(row(
            "link-opening",
            "link-opening",
            17,
            0,
            GeneralControlKind::LinkOpeningSelector,
            "chat",
            "settings.links.title",
            Some("settings.links.description"),
        ));
    }
    rows.push(row(
        "composer-enter",
        "composer-enter",
        20,
        0,
        GeneralControlKind::BusyEnterSelector,
        "conversation",
        "settings.enter.title",
        Some("settings.enter.description"),
    ));
    rows.push(row(
        "performance-usage",
        "performance-usage",
        30,
        0,
        GeneralControlKind::PerformanceUsageSelector,
        "chat",
        "settings.performance.title",
        Some("settings.performance.description"),
    ));
    if availability.action_cards_served {
        rows.push(row(
            "action-cards",
            "action-cards",
            40,
            0,
            GeneralControlKind::ActionCardsSwitch,
            "actionCards",
            "settings.title",
            Some("settings.description"),
        ));
    }
    if availability.session_log_served {
        rows.push(row(
            "session-log-deepseek",
            "session-log-deepseek",
            90,
            0,
            GeneralControlKind::SessionLogSwitch,
            "settings.sessionLog",
            "title",
            Some("description"),
        ));
    }
    if availability.desktop_channel_available {
        rows.push(row(
            "desktop-update-channel",
            "desktop-update-channel",
            95,
            0,
            GeneralControlKind::DesktopChannelSelector,
            "settings",
            "desktop.channel.title",
            Some("desktop.channel.description"),
        ));
    }
    if availability.current_version_available {
        rows.push(row(
            "current-version",
            "current-version",
            100,
            0,
            GeneralControlKind::CurrentVersionText,
            "settings",
            "general.currentVersion",
            None,
        ));
    }
    rows
}

/// User intents accepted by the controls. Values crossing into this reducer
/// are already parsed into the closed enums wherever the oracle exposes a
/// closed choice set.
#[derive(Clone, Debug, PartialEq)]
pub enum GeneralControlIntent {
    SelectPermission(String),
    SetFullAccessAcknowledged(bool),
    CancelFullAccessPermission,
    ConfirmFullAccessPermission,
    SelectLanguage(String),
    SelectTheme(ThemePreference),
    StepFontSize { role: FontRole, delta: i32 },
    CommitFontFamily { role: FontRole, input: String },
    ToggleFontSettings,
    SelectTranscriptView(TranscriptViewMode),
    SelectCollapseTiming(CollapseTiming),
    SelectFoldedReplies(FoldedReplies),
    SetDeveloperTools(bool),
    OpenShortcutEditor,
    SelectLinkOpening(LinkOpening),
    SelectBusyEnter(BusyEnterBehavior),
    SelectPerformanceUsage(PerformanceUsageMode),
    SetActionCards(bool),
    SetSessionLogUpload(bool),
}

/// Effects a shell must perform after applying an intent. `mutation` is the
/// exact settings write. Controlled-switch state is not changed by the
/// reducer; the Host echo repaints it. Selectors documented above as
/// optimistic have already been updated in state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeneralControlOutcome {
    pub mutation: Option<GeneralSettingsMutation>,
    pub open_shortcut_editor: bool,
    pub confirm_full_access: bool,
    pub ignored: bool,
}

/// Input rejected before a write, matching the oracle service/row boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneralControlError(pub &'static str);

fn outcome(mutation: Option<GeneralSettingsMutation>) -> GeneralControlOutcome {
    GeneralControlOutcome {
        mutation,
        ..GeneralControlOutcome::default()
    }
}

fn ignored() -> GeneralControlOutcome {
    GeneralControlOutcome {
        ignored: true,
        ..GeneralControlOutcome::default()
    }
}

fn select_permission(
    state: &mut GeneralControlsState,
    preset: String,
    bypass_gate: bool,
) -> GeneralControlOutcome {
    if state.permission.as_deref() == Some(preset.as_str()) {
        return ignored();
    }
    if preset == FULL_ACCESS_PRESET && !bypass_gate {
        state.permission_confirmation = Some(PermissionRiskConfirmation::default());
        return GeneralControlOutcome {
            confirm_full_access: true,
            ..GeneralControlOutcome::default()
        };
    }
    state.permission_confirmation = None;
    // Permission is descriptor-controlled rather than optimistic: the row's
    // accepted value changes only when the settings mirror fold is adopted.
    outcome(Some(GeneralSettingsMutation::text(
        settings_namespaces::PERMISSION,
        "defaultPreset",
        preset,
    )))
}

/// Apply one control intent. The reducer deliberately performs no transport;
/// it returns the exact write for the shell's ordered settings writer. This
/// mirrors the oracle split where feature runtimes publish live choices and
/// ConfigForm serializes persistence.
pub fn apply_general_control_intent(
    state: &mut GeneralControlsState,
    intent: GeneralControlIntent,
) -> Result<GeneralControlOutcome, GeneralControlError> {
    match intent {
        GeneralControlIntent::SelectPermission(preset) => {
            Ok(select_permission(state, preset, false))
        }
        GeneralControlIntent::SetFullAccessAcknowledged(acknowledged) => {
            if let Some(confirmation) = &mut state.permission_confirmation {
                confirmation.acknowledged = acknowledged;
            }
            Ok(outcome(None))
        }
        GeneralControlIntent::CancelFullAccessPermission => {
            state.permission_confirmation = None;
            Ok(outcome(None))
        }
        GeneralControlIntent::ConfirmFullAccessPermission => {
            let Some(confirmation) = state.permission_confirmation else {
                return Ok(ignored());
            };
            if !confirmation.acknowledged {
                return Ok(ignored());
            }
            Ok(select_permission(
                state,
                FULL_ACCESS_PRESET.to_owned(),
                true,
            ))
        }
        GeneralControlIntent::SelectLanguage(language) => {
            if !LANGUAGE_OPTIONS.contains(&language.as_str()) {
                return Err(GeneralControlError("locale is not registered"));
            }
            state.language = language.clone();
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::LOCALE,
                "preference",
                language,
            ))))
        }
        GeneralControlIntent::SelectTheme(theme) => {
            if state.theme == theme {
                return Ok(ignored());
            }
            state.theme = theme;
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::THEME,
                "preference",
                theme.as_str(),
            ))))
        }
        GeneralControlIntent::StepFontSize { role, delta } => {
            let spec = role.size_spec();
            let current = state.font_size(role);
            let next = current
                .saturating_add_signed(delta)
                .clamp(spec.min, spec.max);
            if next == current {
                return Ok(ignored());
            }
            state.set_font_size(role, next);
            Ok(outcome(Some(GeneralSettingsMutation::number(
                settings_namespaces::THEME,
                spec.field,
                next,
            ))))
        }
        GeneralControlIntent::CommitFontFamily { role, input } => {
            let normalized = normalize_font_family(&input);
            if state.font_family(role) == normalized {
                return Ok(ignored());
            }
            state.set_font_family(role, normalized.clone());
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::THEME,
                role.family_field(),
                normalized,
            ))))
        }
        GeneralControlIntent::ToggleFontSettings => {
            state.fonts_open = !state.fonts_open;
            Ok(outcome(None))
        }
        GeneralControlIntent::SelectTranscriptView(mode) => {
            if state.transcript_view == mode {
                return Ok(ignored());
            }
            state.transcript_view = mode;
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::CHAT,
                "transcriptView",
                mode.as_str(),
            ))))
        }
        GeneralControlIntent::SelectCollapseTiming(timing) => {
            if state.collapse_timing == timing {
                return Ok(ignored());
            }
            state.collapse_timing = timing;
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::CHAT,
                "collapseTiming",
                timing.as_str(),
            ))))
        }
        GeneralControlIntent::SelectFoldedReplies(replies) => {
            if state.folded_replies == replies {
                return Ok(ignored());
            }
            state.folded_replies = replies;
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::CHAT,
                "foldedReplies",
                replies.as_str(),
            ))))
        }
        GeneralControlIntent::SetDeveloperTools(enabled) => Ok(outcome(Some(
            GeneralSettingsMutation::bool(settings_namespaces::DEVELOPER_TOOLS, "enabled", enabled),
        ))),
        GeneralControlIntent::OpenShortcutEditor => Ok(GeneralControlOutcome {
            open_shortcut_editor: true,
            ..GeneralControlOutcome::default()
        }),
        GeneralControlIntent::SelectLinkOpening(destination) => {
            state.link_opening = destination;
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::CHAT,
                "linkOpening",
                destination.as_str(),
            ))))
        }
        GeneralControlIntent::SelectBusyEnter(behavior) => {
            if state.busy_enter == behavior {
                return Ok(ignored());
            }
            state.busy_enter = behavior;
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::CONVERSATION,
                "busyEnter",
                behavior.as_str(),
            ))))
        }
        GeneralControlIntent::SelectPerformanceUsage(mode) => {
            if state.performance_usage == mode {
                return Ok(ignored());
            }
            state.performance_usage = mode;
            Ok(outcome(Some(GeneralSettingsMutation::text(
                settings_namespaces::CHAT,
                "performanceUsage",
                mode.as_str(),
            ))))
        }
        GeneralControlIntent::SetActionCards(enabled) => Ok(outcome(Some(
            GeneralSettingsMutation::bool(settings_namespaces::ACTION_CARDS, "enabled", enabled),
        ))),
        GeneralControlIntent::SetSessionLogUpload(enabled) => Ok(outcome(Some(
            GeneralSettingsMutation::bool(settings_namespaces::SESSION_LOG, "enabled", enabled),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(rows: &[GeneralControlRow]) -> Vec<&'static str> {
        rows.iter().map(|row| row.row_id).collect()
    }

    #[test]
    fn collapsed_web_inventory_matches_live_oracle_exactly() {
        let state = GeneralControlsState::default();
        let rows = project_general_control_rows(&state, GeneralControlAvailability::default());
        assert_eq!(
            ids(&rows),
            vec![
                "permission",
                "language",
                "appearance",
                "font-size-text",
                "transcript-view",
                "collapse-timing",
                "folded-replies",
                "developer-tools",
                "shortcuts",
                "composer-enter",
                "performance-usage",
                "action-cards",
                "session-log-deepseek",
                "current-version",
            ]
        );
    }

    #[test]
    fn expanded_font_inventory_matches_live_oracle_interaction() {
        let mut state = GeneralControlsState::default();
        apply_general_control_intent(&mut state, GeneralControlIntent::ToggleFontSettings)
            .expect("toggle font expansion");
        let rows = project_general_control_rows(&state, GeneralControlAvailability::default());
        assert_eq!(
            &ids(&rows)[..7],
            [
                "permission",
                "language",
                "appearance",
                "font-size-text",
                "font-family-text",
                "font-family-code",
                "font-size-code",
            ]
        );
        assert!(ids(&rows).contains(&"font-family-terminal"));
        assert!(ids(&rows).contains(&"font-size-terminal"));
        let font_index = rows
            .iter()
            .position(|row| row.row_id == "font-size-terminal")
            .expect("terminal size row");
        let transcript_index = rows
            .iter()
            .position(|row| row.row_id == "transcript-view")
            .expect("transcript row");
        assert!(font_index < transcript_index);
    }

    #[test]
    fn verbose_hides_folded_replies_until_mode_changes_back() {
        let mut state = GeneralControlsState::default();
        apply_general_control_intent(
            &mut state,
            GeneralControlIntent::SelectTranscriptView(TranscriptViewMode::Verbose),
        )
        .expect("select verbose");
        assert!(
            !project_general_control_rows(&state, GeneralControlAvailability::default())
                .iter()
                .any(|row| row.row_id == "folded-replies")
        );
        apply_general_control_intent(
            &mut state,
            GeneralControlIntent::SelectTranscriptView(TranscriptViewMode::Detailed),
        )
        .expect("select detailed");
        assert!(
            project_general_control_rows(&state, GeneralControlAvailability::default())
                .iter()
                .any(|row| row.row_id == "folded-replies")
        );
    }

    #[test]
    fn availability_gates_match_oracle_lifetimes() {
        let state = GeneralControlsState::default();
        let rows = project_general_control_rows(
            &state,
            GeneralControlAvailability {
                permission_available: false,
                browser_available: true,
                action_cards_served: false,
                session_log_served: false,
                desktop_channel_available: true,
                current_version_available: false,
            },
        );
        let ids = ids(&rows);
        assert!(!ids.contains(&"permission"));
        assert!(ids.contains(&"link-opening"));
        assert!(!ids.contains(&"action-cards"));
        assert!(!ids.contains(&"session-log-deepseek"));
        assert!(ids.contains(&"desktop-update-channel"));
        assert!(!ids.contains(&"current-version"));
    }

    #[test]
    fn language_reselects_still_write_explicit_choice() {
        let mut state = GeneralControlsState::default();
        let outcome = apply_general_control_intent(
            &mut state,
            GeneralControlIntent::SelectLanguage("en".into()),
        )
        .expect("registered language");
        assert_eq!(
            outcome.mutation,
            Some(GeneralSettingsMutation::text("locale", "preference", "en"))
        );
        assert!(
            apply_general_control_intent(
                &mut state,
                GeneralControlIntent::SelectLanguage("xx".into())
            )
            .is_err()
        );
    }

    #[test]
    fn full_access_requires_confirmation_before_write() {
        let mut state = GeneralControlsState::default();
        state.permission = Some("workspace-write".into());
        let outcome = apply_general_control_intent(
            &mut state,
            GeneralControlIntent::SelectPermission(FULL_ACCESS_PRESET.into()),
        )
        .expect("permission choice");
        assert!(outcome.confirm_full_access);
        assert!(outcome.mutation.is_none());
        assert_eq!(state.permission.as_deref(), Some("workspace-write"));
        assert_eq!(
            state.permission_confirmation,
            Some(PermissionRiskConfirmation {
                acknowledged: false
            })
        );
        assert!(
            apply_general_control_intent(
                &mut state,
                GeneralControlIntent::ConfirmFullAccessPermission,
            )
            .expect("unacknowledged confirmation")
            .ignored
        );
        apply_general_control_intent(
            &mut state,
            GeneralControlIntent::SetFullAccessAcknowledged(true),
        )
        .expect("acknowledge risk");
        let confirmed = apply_general_control_intent(
            &mut state,
            GeneralControlIntent::ConfirmFullAccessPermission,
        )
        .expect("confirmed permission");
        assert_eq!(
            confirmed.mutation,
            Some(GeneralSettingsMutation::text(
                "permission",
                "defaultPreset",
                FULL_ACCESS_PRESET,
            ))
        );
        assert_eq!(state.permission.as_deref(), Some("workspace-write"));

        let ordinary = apply_general_control_intent(
            &mut state,
            GeneralControlIntent::SelectPermission("read-only".into()),
        )
        .expect("ordinary permission");
        assert!(ordinary.mutation.is_some());
        assert_eq!(state.permission.as_deref(), Some("workspace-write"));
    }

    #[test]
    fn font_sizes_clamp_at_oracle_button_bounds() {
        let mut state = GeneralControlsState::default();
        state.text_font_size = 22;
        assert!(
            apply_general_control_intent(
                &mut state,
                GeneralControlIntent::StepFontSize {
                    role: FontRole::Text,
                    delta: 1,
                },
            )
            .expect("upper bound")
            .ignored
        );
        state.text_font_size = 21;
        let outcome = apply_general_control_intent(
            &mut state,
            GeneralControlIntent::StepFontSize {
                role: FontRole::Text,
                delta: 1,
            },
        )
        .expect("step");
        assert_eq!(state.text_font_size, 22);
        assert_eq!(
            outcome.mutation,
            Some(GeneralSettingsMutation::number("ui-theme", "fontSize", 22))
        );
    }

    #[test]
    fn font_family_normalization_matches_oracle() {
        assert_eq!(
            normalize_font_family("  Inter,  Fira   Code , monospace, \"evil\\x\", <bad> "),
            "\"Inter\", \"Fira Code\", monospace, \"evilx\", \"bad\""
        );
        assert_eq!(normalize_font_family(" ,,, "), "");
        assert_eq!(normalize_font_family("SF Mono"), "\"SF Mono\"");
        assert_eq!(
            normalize_font_family("-apple-system, BlinkMacSystemFont"),
            "-apple-system, BlinkMacSystemFont"
        );
    }

    #[test]
    fn optimistic_selectors_update_and_write_oracle_fields() {
        let mut state = GeneralControlsState::default();
        for (intent, namespace, field, value) in [
            (
                GeneralControlIntent::SelectTranscriptView(TranscriptViewMode::Compact),
                "ui-chat",
                "transcriptView",
                "compact",
            ),
            (
                GeneralControlIntent::SelectCollapseTiming(CollapseTiming::NextInput),
                "ui-chat",
                "collapseTiming",
                "next-input",
            ),
            (
                GeneralControlIntent::SelectFoldedReplies(FoldedReplies::Final),
                "ui-chat",
                "foldedReplies",
                "final",
            ),
            (
                GeneralControlIntent::SelectLinkOpening(LinkOpening::NewTab),
                "ui-chat",
                "linkOpening",
                "new-tab",
            ),
            (
                GeneralControlIntent::SelectBusyEnter(BusyEnterBehavior::Steer),
                "ui-conversation",
                "busyEnter",
                "steer",
            ),
            (
                GeneralControlIntent::SelectPerformanceUsage(PerformanceUsageMode::Compact),
                "ui-chat",
                "performanceUsage",
                "compact",
            ),
        ] {
            let outcome = apply_general_control_intent(&mut state, intent).expect("write");
            assert_eq!(
                outcome.mutation,
                Some(GeneralSettingsMutation::text(namespace, field, value))
            );
        }
    }

    #[test]
    fn controlled_switches_emit_writes_without_local_acceptance() {
        let mut state = GeneralControlsState::default();
        for (intent, namespace) in [
            (GeneralControlIntent::SetDeveloperTools(true), "ui-settings"),
            (GeneralControlIntent::SetActionCards(true), "action-cards"),
            (
                GeneralControlIntent::SetSessionLogUpload(true),
                "session-log-deepseek",
            ),
        ] {
            let outcome = apply_general_control_intent(&mut state, intent).expect("write");
            assert_eq!(
                outcome.mutation,
                Some(GeneralSettingsMutation::bool(namespace, "enabled", true))
            );
        }
        assert!(!state.developer_tools);
        assert!(!state.action_cards);
        assert!(!state.session_log_upload);
    }

    #[test]
    fn busy_enter_resolution_matches_oracle_submission_policy() {
        assert_eq!(
            resolve_submit_mode(
                BusyEnterBehavior::Steer,
                false,
                ComposerSubmitGesture::Enter,
                true,
            ),
            InputSubmitMode::Queue
        );
        assert_eq!(
            resolve_submit_mode(
                BusyEnterBehavior::Steer,
                true,
                ComposerSubmitGesture::Enter,
                false,
            ),
            InputSubmitMode::Queue
        );
        assert_eq!(
            resolve_submit_mode(
                BusyEnterBehavior::Steer,
                true,
                ComposerSubmitGesture::Enter,
                true,
            ),
            InputSubmitMode::Steer
        );
        assert_eq!(
            resolve_submit_mode(
                BusyEnterBehavior::Steer,
                true,
                ComposerSubmitGesture::ModifiedEnter,
                true,
            ),
            InputSubmitMode::Queue
        );
        assert_eq!(
            resolve_submit_mode(
                BusyEnterBehavior::Queue,
                true,
                ComposerSubmitGesture::ModifiedEnter,
                true,
            ),
            InputSubmitMode::Steer
        );
    }

    #[test]
    fn link_opening_sidebar_requires_the_browser_contribution() {
        assert_eq!(
            resolve_chat_link_destination(LinkOpening::Sidebar, true),
            LinkOpening::Sidebar
        );
        assert_eq!(
            resolve_chat_link_destination(LinkOpening::Sidebar, false),
            LinkOpening::NewTab
        );
        assert_eq!(
            resolve_chat_link_destination(LinkOpening::NewTab, true),
            LinkOpening::NewTab
        );
    }

    #[test]
    fn controlled_switch_lifecycle_matches_oracle_rows() {
        let mut lifecycle = SwitchWriteLifecycle::default();
        lifecycle.begin();
        assert!(lifecycle.busy);
        assert!(!lifecycle.failed);
        lifecycle.settle(SwitchWriteSettlement::Refused);
        assert!(!lifecycle.busy);
        assert!(lifecycle.failed);
        lifecycle.begin();
        assert!(!lifecycle.failed);
        lifecycle.settle(SwitchWriteSettlement::Accepted);
        assert!(!lifecycle.failed);
    }

    #[test]
    fn session_log_mutation_is_singleton_and_toast_sequenced() {
        let mut mutation = SessionLogUploadMutation::default();
        assert!(mutation.begin());
        assert!(!mutation.begin());
        mutation.settle(false);
        assert_eq!(mutation.notice, Some(SessionLogUploadNotice::Failed));
        assert_eq!(mutation.sequence, 1);
        assert!(mutation.begin());
        mutation.settle(true);
        assert_eq!(mutation.notice, Some(SessionLogUploadNotice::Saved));
        assert_eq!(mutation.sequence, 2);
        mutation.dismiss();
        assert_eq!(mutation.notice, None);
    }

    #[test]
    fn analytics_tracking_follows_oracle_mirror_semantics() {
        // No pre-write mirror value: the oracle never tracks.
        assert!(!should_track_code_work_view_toggle(None, true, Some(true)));
        // Unchanged value: a reselect is not a toggle.
        assert!(!should_track_code_work_view_toggle(
            Some(true),
            true,
            Some(true)
        ));
        // Accepted write repainting the requested state tracks exactly once.
        assert!(should_track_code_work_view_toggle(
            Some(false),
            true,
            Some(true)
        ));
        // Refused or shadowed writes never track: the mirror does not repaint.
        assert!(!should_track_code_work_view_toggle(
            Some(false),
            true,
            Some(false)
        ));
        assert!(!should_track_code_work_view_toggle(Some(false), true, None));
    }

    #[test]
    fn transcript_legacy_values_read_as_detailed() {
        assert_eq!(
            adopt_transcript_view(Some("normal"), false),
            TranscriptViewMode::Detailed
        );
        assert_eq!(
            adopt_transcript_view(Some("expanded"), true),
            TranscriptViewMode::Detailed
        );
        assert_eq!(
            adopt_transcript_view(None, true),
            TranscriptViewMode::Standard
        );
    }
}

#[test]
fn general_outlets_follow_the_group_ledger_and_keep_subrows_together() {
    use GeneralControlKind::*;
    use GeneralGroup::*;
    assert_eq!(GeneralGroup::ALL, [Preferences, Display, Interaction, Notifications, Data, Updates]);
    assert_eq!(PermissionSelector.group_order(), (Display, 0));
    assert_eq!(TranscriptViewSelector.group_order(), CollapseTimingSelector.group_order());
    assert!(ActionCardsSwitch.group_order() < DeveloperToolsSwitch.group_order());
    assert!(BusyEnterSelector.group_order() < LinkOpeningSelector.group_order());
    assert!(LinkOpeningSelector.group_order() < ShortcutEditorButton.group_order());
    assert_eq!(SessionLogSwitch.group_order(), (Data, 90));
    assert_eq!(CurrentVersionText.group_order(), (Updates, 101));
    for locale in dsh_ui_prelude::Locale::ALL {
        for group in GeneralGroup::ALL {
            assert!(crate::units::u158a::locales::lookup(locale, group.title()).is_some());
        }
    }
}
