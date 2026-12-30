//! Web search and fetch settings page (`packages/client/ui-settings-web-search`).
//!
//! Manages provider selection (`web`), DeepSeek Search/Fetch API settings
//! (`web-deepseek-api`), and legacy Messages search settings + credential
//! reference (`web-search-deepseek`), registering into `plugins.item` at order 20.

pub mod locales;

use dsh_ui_prelude::menu_style::{self, MenuStyle};
use std::cell::RefCell;
use std::rc::Rc;

use dsh_ui_prelude::gpui::{
    AnyElement, App, CursorStyle, Div, FontWeight, Rgba, Window, prelude::*, relative,
};
use dsh_ui_prelude::{ActiveTheme, Appearance, FocusRing, Locale, div, icon, metrics::radius, px};

pub const LOCALE_NAMESPACE: &str = "settings.webSearch";
pub const WEB_NS: &str = "web";
pub const WEB_API_NS: &str = "web-deepseek-api";
pub const WEB_SEARCH_NS: &str = "web-search-deepseek";
pub const SLOT: &str = "plugins.item";
pub const ENTRY_ID: &str = "web-search";
pub const ORDER: i32 = 20;

pub const PROVIDER_API_SEARCH: &str = "deepseek-search-api";
pub const PROVIDER_LEGACY_SEARCH: &str = "deepseek-official";
pub const PROVIDER_LOCAL_FETCH: &str = "http";
pub const PROVIDER_API_FETCH: &str = "deepseek-fetch-api";
pub const DEFAULT_API_KEY_REF: &str = "DEEPSEEK_API_KEY";
pub const AUTO_ID: &str = "";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    #[default]
    Loading,
    Ready,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WebBilling {
    #[default]
    Auto,
    Account,
    ApiKey,
}

impl WebBilling {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Account => "account",
            Self::ApiKey => "api-key",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "auto" => Some(Self::Auto),
            "account" => Some(Self::Account),
            "api-key" => Some(Self::ApiKey),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    Search,
    Fetch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebSearchKind {
    DeepSeek,
    Legacy,
    Plugin,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebFetchKind {
    Local,
    DeepSeek,
    Plugin,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WebSearchField {
    Count,
    MessagesBaseUrl,
    MaxUses,
    LegacyApiKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DropdownKind {
    SearchProvider,
    SearchBilling,
    FetchProvider,
    FetchBilling,
}

/// Component-local dropdown visibility. GPUI render functions are recreated
/// every frame, while the oracle keeps this state inside the React component;
/// the controller-owned shared cell is the native equivalent of that lifetime.
#[derive(Clone, Debug, Default)]
pub struct DropdownOpenState {
    inner: Rc<RefCell<[bool; 4]>>,
    /// The choices a menu showed when its Retry was pressed, while it spins.
    held: Rc<RefCell<[Option<Vec<(String, String)>>; 4]>>,
}

impl DropdownOpenState {
    const fn index(kind: DropdownKind) -> usize {
        match kind {
            DropdownKind::SearchProvider => 0,
            DropdownKind::SearchBilling => 1,
            DropdownKind::FetchProvider => 2,
            DropdownKind::FetchBilling => 3,
        }
    }

    pub fn is_open(&self, kind: DropdownKind) -> bool {
        self.inner.borrow()[Self::index(kind)]
    }

    pub fn set_open(&self, kind: DropdownKind, open: bool) {
        self.inner.borrow_mut()[Self::index(kind)] = open;
    }

    pub fn toggle(&self, kind: DropdownKind) {
        let index = Self::index(kind);
        let mut inner = self.inner.borrow_mut();
        inner[index] = !inner[index];
    }

    fn held(&self, kind: DropdownKind) -> Option<Vec<(String, String)>> {
        self.held.borrow()[Self::index(kind)].clone()
    }

    fn set_held(&self, kind: DropdownKind, items: Option<Vec<(String, String)>>) {
        self.held.borrow_mut()[Self::index(kind)] = items;
    }

    fn snapshot(&self) -> [bool; 4] {
        *self.inner.borrow()
    }
}

impl PartialEq for DropdownOpenState {
    fn eq(&self, other: &Self) -> bool {
        self.snapshot() == other.snapshot()
    }
}

impl Eq for DropdownOpenState {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebProviderInfo {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderList {
    pub search: Vec<WebProviderInfo>,
    pub fetch: Vec<WebProviderInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebProviderOption {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebBillingState {
    pub value: WebBilling,
    pub overridden: bool,
    pub advanced_override: Vec<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldState {
    pub text: String,
    pub overridden: bool,
    pub invalid: bool,
    pub dirty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebApiKeyState {
    pub text: String,
    pub configured: bool,
    pub writable: bool,
    pub ref_name: String,
    pub dirty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebProviderSectionState<K> {
    pub selected: String,
    pub options: Vec<WebProviderOption>,
    pub kind: K,
    pub auto: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebNamespaceSnapshot {
    pub availability: Availability,
    pub writable: bool,
    pub revision: Option<u64>,
    pub search_provider: Option<String>,
    pub base_search_provider: Option<String>,
    pub fetch_provider: Option<String>,
    pub base_fetch_provider: Option<String>,
}

/// Exact user-layer presence for provider selections. Host integration should
/// publish this whenever the settings view exposes the user layer; without it
/// the controller falls back to value/base inequality and cannot distinguish
/// inherited unequal values from stored overrides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WebProviderUserOverrides {
    pub search_provider: bool,
    pub fetch_provider: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebApiSnapshot {
    pub availability: Availability,
    pub writable: bool,
    pub revision: Option<u64>,
    pub count: Option<i64>,
    pub base_count: Option<i64>,
    pub count_overridden: bool,
    pub search_billing: Option<WebBilling>,
    pub base_search_billing: Option<WebBilling>,
    pub search_billing_overridden: bool,
    pub fetch_billing: Option<WebBilling>,
    pub base_fetch_billing: Option<WebBilling>,
    pub fetch_billing_overridden: bool,
    pub search_base_url: Option<String>,
    pub search_api_key_env: Option<String>,
    pub fetch_base_url: Option<String>,
    pub fetch_api_key_env: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebLegacySnapshot {
    pub availability: Availability,
    pub writable: bool,
    pub revision: Option<u64>,
    pub api_key_env: Option<String>,
    pub base_url: Option<String>,
    pub base_base_url: Option<String>,
    pub base_url_overridden: bool,
    pub max_uses: Option<i64>,
    pub base_max_uses: Option<i64>,
    pub max_uses_overridden: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialStatus {
    pub configured: bool,
    pub writable: bool,
}

impl Default for CredentialStatus {
    fn default() -> Self {
        Self {
            configured: false,
            writable: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSearchCardState {
    pub available: bool,
    pub writable: bool,
    pub dirty: bool,
    pub invalid: bool,
    pub saving: bool,
    pub failed: bool,
    pub selection_blocked: bool,
    pub providers_failed: bool,
    pub providers_loading: bool,
    pub search: WebProviderSectionState<WebSearchKind>,
    pub fetch: WebProviderSectionState<WebFetchKind>,
    pub count: FieldState,
    pub search_billing: Option<WebBillingState>,
    pub fetch_billing: Option<WebBillingState>,
    pub legacy_key: Option<WebApiKeyState>,
    pub messages_base_url: FieldState,
    pub max_uses: FieldState,
    pub dropdown_open: DropdownOpenState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveMutation {
    SetProvider {
        capability: Capability,
        provider: Option<String>,
        expected_revision: Option<u64>,
    },
    SetCount {
        value: Option<i64>,
        expected_revision: Option<u64>,
    },
    SetBilling {
        capability: Capability,
        billing: Option<WebBilling>,
        expected_revision: Option<u64>,
    },
    SetLegacyBaseUrl {
        value: Option<String>,
        expected_revision: Option<u64>,
    },
    SetLegacyMaxUses {
        value: Option<i64>,
        expected_revision: Option<u64>,
    },
    WriteCredential {
        ref_name: String,
        secret: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TextDraft {
    text: String,
    clear: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ParsedValue {
    Clear,
    Text(String),
    Number(i64),
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PlannedValue {
    None,
    Clear,
    Text(String),
    Number(i64),
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct InspectedField {
    state: FieldState,
    planned: PlannedValue,
}

fn ecmascript_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000d}'
            | '\u{0020}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

fn js_trim(text: &str) -> &str {
    text.trim_matches(ecmascript_whitespace)
}

/// The useful subset of JavaScript's `Number(string)` grammar these settings
/// accept: decimal/exponent literals, signed Infinity, and binary/octal/hex
/// integer literals. Non-finite results are rejected by the field validators.
fn parse_js_number(text: &str) -> Option<f64> {
    let trimmed = js_trim(text);
    if trimmed.is_empty() {
        return Some(0.0);
    }
    match trimmed {
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    let unsigned = trimmed;
    let radix = match unsigned.as_bytes().get(..2) {
        Some(b"0x" | b"0X") => Some(16),
        Some(b"0b" | b"0B") => Some(2),
        Some(b"0o" | b"0O") => Some(8),
        _ => None,
    };
    if let Some(radix) = radix {
        let digits = &unsigned[2..];
        if digits.is_empty() {
            return None;
        }
        return digits.chars().try_fold(0.0, |acc, digit| {
            Some(acc * f64::from(radix) + f64::from(digit.to_digit(radix)?))
        });
    }
    trimmed.parse::<f64>().ok()
}

fn parse_count(text: &str) -> ParsedValue {
    let trimmed = js_trim(text);
    if trimmed.is_empty() {
        return ParsedValue::Clear;
    }
    let Some(value) = parse_js_number(trimmed) else {
        return ParsedValue::Invalid;
    };
    if value.is_finite() && value.fract() == 0.0 && (1.0..=50.0).contains(&value) {
        ParsedValue::Number(value as i64)
    } else {
        ParsedValue::Invalid
    }
}

fn parse_positive_integer(text: &str) -> ParsedValue {
    let trimmed = js_trim(text);
    if trimmed.is_empty() {
        return ParsedValue::Clear;
    }
    let Some(value) = parse_js_number(trimmed) else {
        return ParsedValue::Invalid;
    };
    if value.is_finite() && value.fract() == 0.0 && value >= 1.0 && value <= i64::MAX as f64 {
        ParsedValue::Number(value as i64)
    } else {
        ParsedValue::Invalid
    }
}

fn parse_text(text: &str) -> ParsedValue {
    let trimmed = js_trim(text);
    if trimmed.is_empty() {
        ParsedValue::Clear
    } else {
        ParsedValue::Text(trimmed.to_string())
    }
}

fn inspect_field(
    effective_text: String,
    user_overridden: bool,
    draft: Option<&TextDraft>,
    parse: fn(&str) -> ParsedValue,
) -> InspectedField {
    let Some(draft) = draft else {
        return InspectedField {
            state: FieldState {
                text: effective_text,
                overridden: user_overridden,
                invalid: false,
                dirty: false,
            },
            planned: PlannedValue::None,
        };
    };
    if draft.clear {
        let planned = if user_overridden {
            PlannedValue::Clear
        } else {
            PlannedValue::None
        };
        return InspectedField {
            state: FieldState {
                text: draft.text.clone(),
                overridden: false,
                invalid: false,
                dirty: planned != PlannedValue::None,
            },
            planned,
        };
    }

    let parsed = parse(&draft.text);
    let parsed_overridden = matches!(parsed, ParsedValue::Text(_) | ParsedValue::Number(_));
    if draft.text == effective_text {
        return InspectedField {
            state: FieldState {
                text: draft.text.clone(),
                overridden: parsed_overridden,
                invalid: false,
                dirty: false,
            },
            planned: PlannedValue::None,
        };
    }
    let (planned, invalid) = match parsed {
        ParsedValue::Clear => (PlannedValue::Clear, false),
        ParsedValue::Text(value) => (PlannedValue::Text(value), false),
        ParsedValue::Number(value) => (PlannedValue::Number(value), false),
        ParsedValue::Invalid => (PlannedValue::Invalid, true),
    };
    InspectedField {
        state: FieldState {
            text: draft.text.clone(),
            overridden: parsed_overridden && !invalid,
            invalid,
            dirty: true,
        },
        planned,
    }
}

fn number_text(value: Option<i64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn billing_text(value: WebBilling) -> String {
    value.as_str().to_string()
}

fn order_options(
    providers: Option<&[WebProviderInfo]>,
    official: &[&str],
    selected: &str,
) -> Vec<WebProviderOption> {
    let Some(registered) = providers else {
        return if selected.is_empty() {
            Vec::new()
        } else {
            vec![WebProviderOption {
                id: selected.to_string(),
                title: None,
                description: None,
                missing: false,
            }]
        };
    };
    let mut out = Vec::new();
    for id in official {
        out.extend(
            registered
                .iter()
                .filter(|info| info.id == *id)
                .map(|info| WebProviderOption {
                    id: info.id.clone(),
                    title: info.title.clone(),
                    description: info.description.clone(),
                    missing: false,
                }),
        );
    }
    for info in registered {
        if !official.contains(&info.id.as_str()) {
            out.push(WebProviderOption {
                id: info.id.clone(),
                title: info.title.clone(),
                description: info.description.clone(),
                missing: false,
            });
        }
    }
    if !selected.is_empty() && !registered.iter().any(|info| info.id == selected) {
        out.push(WebProviderOption {
            id: selected.to_string(),
            title: None,
            description: None,
            missing: true,
        });
    }
    out
}

#[derive(Default)]
pub struct WebSearchCardController {
    web: WebNamespaceSnapshot,
    api: WebApiSnapshot,
    legacy: WebLegacySnapshot,
    providers: Option<ProviderList>,
    providers_failed: bool,
    providers_loading: bool,
    credential: CredentialStatus,
    web_user_overrides: Option<WebProviderUserOverrides>,

    draft_search_provider: Option<TextDraft>,
    draft_fetch_provider: Option<TextDraft>,
    draft_count: Option<TextDraft>,
    draft_search_billing: Option<TextDraft>,
    draft_fetch_billing: Option<TextDraft>,
    draft_base_url: Option<TextDraft>,
    draft_max_uses: Option<TextDraft>,
    draft_api_key: Option<(String, String)>,

    baseline_web_revision: Option<u64>,
    baseline_api_revision: Option<u64>,
    baseline_legacy_revision: Option<u64>,
    saving: bool,
    failed: bool,
    dropdown_open: DropdownOpenState,
}

impl WebSearchCardController {
    pub fn new(web: WebNamespaceSnapshot, api: WebApiSnapshot, legacy: WebLegacySnapshot) -> Self {
        Self {
            web,
            api,
            legacy,
            ..Self::default()
        }
    }

    pub fn publish_web(&mut self, web: WebNamespaceSnapshot) {
        self.web = web;
        self.drop_stale_key_draft();
    }

    pub fn publish_web_user_overrides(&mut self, overrides: WebProviderUserOverrides) {
        self.web_user_overrides = Some(overrides);
    }

    pub fn publish_api(&mut self, api: WebApiSnapshot) {
        self.api = api;
        self.drop_stale_key_draft();
    }

    pub fn publish_legacy(&mut self, legacy: WebLegacySnapshot) {
        let prev_ref = self.current_api_key_ref().to_string();
        self.legacy = legacy;
        if self.current_api_key_ref() != prev_ref {
            self.draft_api_key = None;
            self.credential = CredentialStatus::default();
        }
        self.drop_stale_key_draft();
    }

    pub fn publish_providers(&mut self, providers: ProviderList) {
        self.providers = Some(providers);
        self.providers_failed = false;
        self.providers_loading = false;
        self.drop_stale_key_draft();
    }

    pub fn set_providers_loading(&mut self) {
        self.providers_loading = true;
    }

    pub fn set_providers_failed(&mut self, failed: bool) {
        self.providers_failed = failed;
        self.providers_loading = false;
    }

    pub fn publish_credential(&mut self, status: CredentialStatus) {
        self.credential = status;
    }

    fn current_api_key_ref(&self) -> &str {
        self.legacy
            .api_key_env
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_API_KEY_REF)
    }

    fn ensure_web_baseline(&mut self) {
        if self.baseline_web_revision.is_none() {
            self.baseline_web_revision = self.web.revision;
        }
    }

    fn ensure_api_baseline(&mut self) {
        if self.baseline_api_revision.is_none() {
            self.baseline_api_revision = self.api.revision;
        }
    }

    fn ensure_legacy_baseline(&mut self) {
        if self.baseline_legacy_revision.is_none() {
            self.baseline_legacy_revision = self.legacy.revision;
        }
    }

    fn selected_search(&self) -> String {
        self.draft_search_provider
            .as_ref()
            .map(|draft| draft.text.clone())
            .or_else(|| self.web.search_provider.clone())
            .unwrap_or_default()
    }

    fn registered(&self, capability: Capability, id: &str) -> bool {
        match (&self.providers, capability) {
            (None, _) => true,
            (Some(providers), Capability::Search) => {
                providers.search.iter().any(|provider| provider.id == id)
            }
            (Some(providers), Capability::Fetch) => {
                providers.fetch.iter().any(|provider| provider.id == id)
            }
        }
    }

    fn search_kind_for(&self, selected: &str) -> WebSearchKind {
        if selected.is_empty() || !self.registered(Capability::Search, selected) {
            return WebSearchKind::None;
        }
        if selected == PROVIDER_API_SEARCH {
            return if self.api.availability == Availability::Ready {
                WebSearchKind::DeepSeek
            } else {
                WebSearchKind::None
            };
        }
        if selected == PROVIDER_LEGACY_SEARCH {
            return if self.legacy.availability == Availability::Ready {
                WebSearchKind::Legacy
            } else {
                WebSearchKind::None
            };
        }
        if self.providers.is_some() {
            WebSearchKind::Plugin
        } else {
            WebSearchKind::None
        }
    }

    fn fetch_kind_for(&self, selected: &str) -> WebFetchKind {
        if selected.is_empty() || !self.registered(Capability::Fetch, selected) {
            return WebFetchKind::None;
        }
        if selected == PROVIDER_LOCAL_FETCH {
            return WebFetchKind::Local;
        }
        if selected == PROVIDER_API_FETCH {
            return if self.api.availability == Availability::Ready {
                WebFetchKind::DeepSeek
            } else {
                WebFetchKind::None
            };
        }
        if self.providers.is_some() {
            WebFetchKind::Plugin
        } else {
            WebFetchKind::None
        }
    }

    fn search_kind(&self) -> WebSearchKind {
        self.search_kind_for(&self.selected_search())
    }

    fn key_shown(&self) -> bool {
        self.search_kind() == WebSearchKind::Legacy
    }

    fn drop_stale_key_draft(&mut self) {
        let Some((draft_ref, text)) = &self.draft_api_key else {
            return;
        };
        if text.is_empty() || (self.key_shown() && *draft_ref == self.current_api_key_ref()) {
            return;
        }
        self.draft_api_key = None;
    }

    pub fn select_provider(&mut self, capability: Capability, provider_id: String) {
        if self.saving || !self.web.writable {
            return;
        }
        self.ensure_web_baseline();
        let (base, draft) = match capability {
            Capability::Search => (
                self.web.base_search_provider.clone(),
                &mut self.draft_search_provider,
            ),
            Capability::Fetch => (
                self.web.base_fetch_provider.clone(),
                &mut self.draft_fetch_provider,
            ),
        };
        if provider_id.is_empty() || base.as_deref() == Some(provider_id.as_str()) {
            *draft = Some(TextDraft {
                text: base.unwrap_or_default(),
                clear: true,
            });
        } else {
            *draft = Some(TextDraft {
                text: provider_id,
                clear: false,
            });
        }
        self.failed = false;
        self.drop_stale_key_draft();
    }

    pub fn select_billing(&mut self, capability: Capability, billing: WebBilling) {
        if self.saving || !self.api.writable {
            return;
        }
        self.ensure_api_baseline();
        let (base, draft) = match capability {
            Capability::Search => (
                self.api.base_search_billing.unwrap_or(WebBilling::Auto),
                &mut self.draft_search_billing,
            ),
            Capability::Fetch => (
                self.api.base_fetch_billing.unwrap_or(WebBilling::Auto),
                &mut self.draft_fetch_billing,
            ),
        };
        if base == billing {
            *draft = Some(TextDraft {
                text: billing_text(base),
                clear: true,
            });
        } else {
            *draft = Some(TextDraft {
                text: billing_text(billing),
                clear: false,
            });
        }
        self.failed = false;
    }

    pub fn edit(&mut self, field: WebSearchField, text: String) {
        if self.saving {
            return;
        }
        match field {
            WebSearchField::Count => {
                if self.api.writable {
                    self.ensure_api_baseline();
                    self.draft_count = Some(TextDraft { text, clear: false });
                }
            }
            WebSearchField::MessagesBaseUrl => {
                if self.legacy.writable {
                    self.ensure_legacy_baseline();
                    self.draft_base_url = Some(TextDraft { text, clear: false });
                }
            }
            WebSearchField::MaxUses => {
                if self.legacy.writable {
                    self.ensure_legacy_baseline();
                    self.draft_max_uses = Some(TextDraft { text, clear: false });
                }
            }
            WebSearchField::LegacyApiKey => {
                if self.key_shown() && self.credential.writable {
                    self.ensure_web_baseline();
                    let ref_name = self.current_api_key_ref().to_string();
                    self.draft_api_key = Some((ref_name, text));
                }
            }
        }
        self.failed = false;
    }

    pub fn reset_field(&mut self, field: WebSearchField) {
        if self.saving {
            return;
        }
        match field {
            WebSearchField::Count if self.api.writable => {
                self.ensure_api_baseline();
                self.draft_count = Some(TextDraft {
                    text: number_text(self.api.base_count),
                    clear: true,
                });
            }
            WebSearchField::MessagesBaseUrl if self.legacy.writable => {
                self.ensure_legacy_baseline();
                self.draft_base_url = Some(TextDraft {
                    text: self.legacy.base_base_url.clone().unwrap_or_default(),
                    clear: true,
                });
            }
            WebSearchField::MaxUses if self.legacy.writable => {
                self.ensure_legacy_baseline();
                self.draft_max_uses = Some(TextDraft {
                    text: number_text(self.legacy.base_max_uses),
                    clear: true,
                });
            }
            WebSearchField::LegacyApiKey => {
                self.draft_api_key = None;
            }
            _ => {}
        }
        self.failed = false;
    }

    pub fn discard(&mut self) {
        self.draft_search_provider = None;
        self.draft_fetch_provider = None;
        self.draft_count = None;
        self.draft_search_billing = None;
        self.draft_fetch_billing = None;
        self.draft_base_url = None;
        self.draft_max_uses = None;
        self.draft_api_key = None;
        self.baseline_web_revision = None;
        self.baseline_api_revision = None;
        self.baseline_legacy_revision = None;
        self.failed = false;
    }

    fn web_search_overridden(&self) -> bool {
        self.web_user_overrides
            .map(|overrides| overrides.search_provider)
            .unwrap_or_else(|| self.web.search_provider != self.web.base_search_provider)
    }

    fn web_fetch_overridden(&self) -> bool {
        self.web_user_overrides
            .map(|overrides| overrides.fetch_provider)
            .unwrap_or_else(|| self.web.fetch_provider != self.web.base_fetch_provider)
    }

    fn search_provider_field(&self) -> InspectedField {
        inspect_field(
            self.web.search_provider.clone().unwrap_or_default(),
            self.web_search_overridden(),
            self.draft_search_provider.as_ref(),
            parse_text,
        )
    }

    fn fetch_provider_field(&self) -> InspectedField {
        inspect_field(
            self.web.fetch_provider.clone().unwrap_or_default(),
            self.web_fetch_overridden(),
            self.draft_fetch_provider.as_ref(),
            parse_text,
        )
    }

    fn count_field(&self) -> InspectedField {
        inspect_field(
            number_text(self.api.count),
            self.api.count_overridden,
            self.draft_count.as_ref(),
            parse_count,
        )
    }

    fn billing_field(&self, capability: Capability) -> InspectedField {
        let (effective, overridden, draft) = match capability {
            Capability::Search => (
                self.api.search_billing.unwrap_or(WebBilling::Auto),
                self.api.search_billing_overridden,
                self.draft_search_billing.as_ref(),
            ),
            Capability::Fetch => (
                self.api.fetch_billing.unwrap_or(WebBilling::Auto),
                self.api.fetch_billing_overridden,
                self.draft_fetch_billing.as_ref(),
            ),
        };
        inspect_field(billing_text(effective), overridden, draft, parse_text)
    }

    fn base_url_field(&self) -> InspectedField {
        inspect_field(
            self.legacy.base_url.clone().unwrap_or_default(),
            self.legacy.base_url_overridden,
            self.draft_base_url.as_ref(),
            parse_text,
        )
    }

    fn max_uses_field(&self) -> InspectedField {
        inspect_field(
            number_text(self.legacy.max_uses),
            self.legacy.max_uses_overridden,
            self.draft_max_uses.as_ref(),
            parse_positive_integer,
        )
    }

    pub fn state(&self) -> WebSearchCardState {
        let search_provider = self.search_provider_field();
        let fetch_provider = self.fetch_provider_field();
        let count = self.count_field();
        let search_billing_field = self.billing_field(Capability::Search);
        let fetch_billing_field = self.billing_field(Capability::Fetch);
        let base_url = self.base_url_field();
        let max_uses = self.max_uses_field();
        let key_dirty = self
            .draft_api_key
            .as_ref()
            .is_some_and(|(_, text)| !js_trim(text).is_empty());

        let web_dirty = search_provider.state.dirty || fetch_provider.state.dirty || key_dirty;
        let api_dirty = count.state.dirty
            || search_billing_field.state.dirty
            || fetch_billing_field.state.dirty;
        let legacy_dirty = base_url.state.dirty || max_uses.state.dirty;
        let invalid = (self.api.availability == Availability::Ready && count.state.invalid)
            || (self.legacy.availability == Availability::Ready && max_uses.state.invalid);

        let search_selected = search_provider.state.text.clone();
        let fetch_selected = fetch_provider.state.text.clone();
        let search_kind = self.search_kind_for(&search_selected);
        let fetch_kind = self.fetch_kind_for(&fetch_selected);

        let search_options = order_options(
            self.providers.as_ref().map(|list| list.search.as_slice()),
            &[PROVIDER_API_SEARCH, PROVIDER_LEGACY_SEARCH],
            &search_selected,
        );
        let fetch_options = order_options(
            self.providers.as_ref().map(|list| list.fetch.as_slice()),
            &[PROVIDER_LOCAL_FETCH, PROVIDER_API_FETCH],
            &fetch_selected,
        );

        let search_billing = (search_kind == WebSearchKind::DeepSeek).then(|| {
            let mut advanced_override = Vec::new();
            if self
                .api
                .search_base_url
                .as_ref()
                .is_some_and(|text| !text.is_empty())
            {
                advanced_override.push("searchBaseURL");
            }
            if self
                .api
                .search_api_key_env
                .as_ref()
                .is_some_and(|text| !text.is_empty())
            {
                advanced_override.push("searchApiKeyEnv");
            }
            WebBillingState {
                value: WebBilling::parse(&search_billing_field.state.text)
                    .unwrap_or(WebBilling::Auto),
                overridden: search_billing_field.state.overridden,
                advanced_override,
            }
        });
        let fetch_billing = (fetch_kind == WebFetchKind::DeepSeek).then(|| {
            let mut advanced_override = Vec::new();
            if self
                .api
                .fetch_base_url
                .as_ref()
                .is_some_and(|text| !text.is_empty())
            {
                advanced_override.push("fetchBaseURL");
            }
            if self
                .api
                .fetch_api_key_env
                .as_ref()
                .is_some_and(|text| !text.is_empty())
            {
                advanced_override.push("fetchApiKeyEnv");
            }
            WebBillingState {
                value: WebBilling::parse(&fetch_billing_field.state.text)
                    .unwrap_or(WebBilling::Auto),
                overridden: fetch_billing_field.state.overridden,
                advanced_override,
            }
        });

        let legacy_key = (search_kind == WebSearchKind::Legacy).then(|| {
            let ref_name = self.current_api_key_ref().to_string();
            let text = self
                .draft_api_key
                .as_ref()
                .filter(|(reference, _)| *reference == ref_name)
                .map(|(_, text)| text.clone())
                .unwrap_or_default();
            WebApiKeyState {
                dirty: !js_trim(&text).is_empty(),
                text,
                configured: self.credential.configured,
                writable: self.credential.writable,
                ref_name,
            }
        });

        let writable = [
            (self.web.availability, self.web.writable),
            (self.api.availability, self.api.writable),
            (self.legacy.availability, self.legacy.writable),
        ]
        .into_iter()
        .filter(|(availability, _)| *availability == Availability::Ready)
        .all(|(_, writable)| writable);
        let available = self.web.availability == Availability::Ready;
        let dirty = (available && web_dirty)
            || (self.api.availability == Availability::Ready && api_dirty)
            || (self.legacy.availability == Availability::Ready && legacy_dirty);

        WebSearchCardState {
            available,
            writable,
            dirty,
            invalid,
            saving: self.saving,
            failed: self.failed,
            selection_blocked: invalid || self.failed,
            providers_failed: self.providers_failed,
            providers_loading: self.providers_loading,
            search: WebProviderSectionState {
                selected: search_selected,
                options: search_options,
                kind: search_kind,
                auto: self.web.base_search_provider.is_none(),
            },
            fetch: WebProviderSectionState {
                selected: fetch_selected,
                options: fetch_options,
                kind: fetch_kind,
                auto: self.web.base_fetch_provider.is_none(),
            },
            count: count.state,
            search_billing,
            fetch_billing,
            legacy_key,
            messages_base_url: base_url.state,
            max_uses: max_uses.state,
            dropdown_open: self.dropdown_open.clone(),
        }
    }

    pub fn begin_save(&mut self) -> Option<Vec<SaveMutation>> {
        let st = self.state();
        if !st.available || st.invalid || self.saving {
            return None;
        }
        let search_provider = self.search_provider_field();
        let fetch_provider = self.fetch_provider_field();
        let count = self.count_field();
        let search_billing = self.billing_field(Capability::Search);
        let fetch_billing = self.billing_field(Capability::Fetch);
        let base_url = self.base_url_field();
        let max_uses = self.max_uses_field();

        let mut api_out = Vec::new();
        if self.api.availability == Availability::Ready && self.api.writable {
            for (capability, field) in [
                (Capability::Search, &search_billing),
                (Capability::Fetch, &fetch_billing),
            ] {
                match &field.planned {
                    PlannedValue::Clear => api_out.push(SaveMutation::SetBilling {
                        capability,
                        billing: None,
                        expected_revision: self.baseline_api_revision,
                    }),
                    PlannedValue::Text(value) => api_out.push(SaveMutation::SetBilling {
                        capability,
                        billing: WebBilling::parse(value),
                        expected_revision: self.baseline_api_revision,
                    }),
                    _ => {}
                }
            }
            match count.planned {
                PlannedValue::Clear => api_out.push(SaveMutation::SetCount {
                    value: None,
                    expected_revision: self.baseline_api_revision,
                }),
                PlannedValue::Number(value) => api_out.push(SaveMutation::SetCount {
                    value: Some(value),
                    expected_revision: self.baseline_api_revision,
                }),
                _ => {}
            }
        }

        let mut legacy_out = Vec::new();
        if self.legacy.availability == Availability::Ready && self.legacy.writable {
            match base_url.planned {
                PlannedValue::Clear => legacy_out.push(SaveMutation::SetLegacyBaseUrl {
                    value: None,
                    expected_revision: self.baseline_legacy_revision,
                }),
                PlannedValue::Text(value) => legacy_out.push(SaveMutation::SetLegacyBaseUrl {
                    value: Some(value),
                    expected_revision: self.baseline_legacy_revision,
                }),
                _ => {}
            }
            match max_uses.planned {
                PlannedValue::Clear => legacy_out.push(SaveMutation::SetLegacyMaxUses {
                    value: None,
                    expected_revision: self.baseline_legacy_revision,
                }),
                PlannedValue::Number(value) => legacy_out.push(SaveMutation::SetLegacyMaxUses {
                    value: Some(value),
                    expected_revision: self.baseline_legacy_revision,
                }),
                _ => {}
            }
        }

        let mut provider_out = Vec::new();
        if self.web.availability == Availability::Ready && self.web.writable {
            for (capability, field) in [
                (Capability::Search, &search_provider),
                (Capability::Fetch, &fetch_provider),
            ] {
                match &field.planned {
                    PlannedValue::Clear => provider_out.push(SaveMutation::SetProvider {
                        capability,
                        provider: None,
                        expected_revision: self.baseline_web_revision,
                    }),
                    PlannedValue::Text(value) => provider_out.push(SaveMutation::SetProvider {
                        capability,
                        provider: Some(value.clone()),
                        expected_revision: self.baseline_web_revision,
                    }),
                    _ => {}
                }
            }
            if let Some((ref_name, secret)) = &self.draft_api_key {
                let secret = js_trim(secret);
                if !secret.is_empty() {
                    provider_out.push(SaveMutation::WriteCredential {
                        ref_name: ref_name.clone(),
                        secret: secret.to_string(),
                    });
                }
            }
        }

        let mut out = Vec::new();
        out.extend(api_out);
        out.extend(legacy_out);
        out.extend(provider_out);
        if out.is_empty() {
            return None;
        }
        self.saving = true;
        self.failed = false;
        Some(out)
    }

    pub fn finish_save(&mut self, accepted: bool) {
        if !self.saving {
            return;
        }
        self.saving = false;
        if accepted {
            self.discard();
        } else {
            self.failed = true;
        }
    }
}

pub trait Registry {
    type Registration;
    fn register_locale(
        &mut self,
        namespace: &'static str,
        lookup: fn(Locale, &str) -> Option<&'static str>,
    ) -> Self::Registration;
    fn bind_scope(&mut self, namespace: &'static str) -> Self::Registration;
    fn while_served(&mut self, namespace: &'static str, entry: Entry) -> Self::Registration;
}

pub struct Entry {
    pub slot: &'static str,
    pub id: &'static str,
    pub order: i32,
    pub locale: &'static str,
    pub label: fn(Locale) -> &'static str,
}

pub fn mount<R: Registry>(registry: &mut R) -> [R::Registration; 5] {
    [
        registry.register_locale(LOCALE_NAMESPACE, locales::lookup),
        registry.bind_scope(WEB_NS),
        registry.bind_scope(WEB_API_NS),
        registry.bind_scope(WEB_SEARCH_NS),
        registry.while_served(
            WEB_NS,
            Entry {
                slot: SLOT,
                id: ENTRY_ID,
                order: ORDER,
                locale: LOCALE_NAMESPACE,
                label: |locale| copy(locale, "title"),
            },
        ),
    ]
}

fn copy(locale: Locale, key: &str) -> &'static str {
    locales::lookup(locale, key).expect("owned web search settings copy")
}

fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

pub fn render_summary(locale: Locale) -> &'static str {
    copy(locale, "description")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
    SelectProvider {
        capability: Capability,
        provider_id: String,
    },
    SelectBilling {
        capability: Capability,
        billing: WebBilling,
    },
    Edit {
        field: WebSearchField,
        text: String,
    },
    ResetField(WebSearchField),
    RetryProviders,
    Save,
    Discard,
}

pub type Dispatch = Rc<dyn Fn(Gesture, &mut Window, &mut App)>;

pub trait Input {
    fn render(
        &self,
        spec: InputSpec<'_>,
        dispatch: &Dispatch,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement;
}

pub struct InputSpec<'a> {
    pub field: WebSearchField,
    pub id: &'static str,
    pub label: &'static str,
    pub text: &'a str,
    pub secret: bool,
    pub writable: bool,
    pub invalid: bool,
    pub border: Rgba,
    pub fill: Rgba,
    pub ink: Rgba,
}

fn keyboard_or_click(
    element: dsh_ui_prelude::gpui::Stateful<Div>,
    action: Rc<dyn Fn(&mut Window, &mut App)>,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let click = action.clone();
    element
        .on_click(move |_, window, cx| click(window, cx))
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                action(window, cx);
            }
        })
}

fn provider_label(locale: Locale, option: &WebProviderOption) -> String {
    let base = match option.id.as_str() {
        PROVIDER_API_SEARCH => copy(locale, "providerDeepSeek").to_string(),
        PROVIDER_LEGACY_SEARCH => copy(locale, "providerLegacy").to_string(),
        PROVIDER_LOCAL_FETCH => copy(locale, "providerLocal").to_string(),
        PROVIDER_API_FETCH => copy(locale, "providerDeepSeekFetch").to_string(),
        _ => option.title.clone().unwrap_or_else(|| option.id.clone()),
    };
    if option.missing {
        copy(locale, "providerMissing").replace("{id}", &base)
    } else {
        base
    }
}

fn menu_row(
    menu: DropdownKind,
    index: usize,
    id: String,
    label: String,
    selected: bool,
    open_state: DropdownOpenState,
    on_select: Rc<dyn Fn(String, &mut Window, &mut App)>,
    cx: &App,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let p = cx.theme().palette;
    let choose = Rc::new(move |window: &mut Window, cx: &mut App| {
        open_state.set_open(menu, false);
        window.refresh();
        if !selected {
            on_select(id.clone(), window, cx);
        }
    });
    let mut row = div()
        .id(("web-search-menu-row", index))
        .menu_row()
        .w_full()
        .text_color(p.alias_label_primary)
        .cursor_pointer()
        .tab_index(0)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .focus(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label),
        );
    if selected {
        row = row.child(
            div().flex_none().size(px(14.0)).child(
                icon("check-outline")
                    .size(14.0)
                    .color(p.alias_label_primary),
            ),
        );
    }
    keyboard_or_click(row, choose)
}

/// The state of the request a menu's choices come from.
struct ListRead {
    locale: Locale,
    failed: bool,
    loading: bool,
    retry: Rc<dyn Fn(&mut Window, &mut App)>,
}

#[allow(clippy::too_many_arguments)]
fn render_dropdown(
    kind: DropdownKind,
    id: &'static str,
    menu_id: &'static str,
    items: Vec<(String, String)>,
    selected_id: String,
    value_label: String,
    disabled: bool,
    open_state: DropdownOpenState,
    on_select: Rc<dyn Fn(String, &mut Window, &mut App)>,
    read: Option<ListRead>,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    let shown = open_state.is_open(kind) && !disabled;
    let mut trigger = div()
        .id(id)
        .flex()
        .w_full()
        .h(px(34.0))
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(12.0))
        .border(px(1.0))
        .border_color(p.alias_border_l4)
        .rounded(px(radius::MD))
        .bg(p.alias_bg_layer_3)
        .text_size(px(13.0))
        .line_height(px(19.5))
        .text_color(if disabled {
            p.alias_label_tertiary
        } else {
            p.alias_label_primary
        })
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(value_label),
        )
        .child(
            div()
                .flex_none()
                .text_color(p.alias_label_tertiary)
                .child(icon("chevron-down-outline")),
        );
    if disabled {
        trigger = trigger.cursor_default();
    } else {
        let toggle_click = open_state.clone();
        let toggle_key = open_state.clone();
        trigger = trigger
            .cursor_pointer()
            .tab_index(0)
            .focus_ring(cx)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(move |_, window, _| {
                toggle_click.toggle(kind);
                window.refresh();
            })
            .on_key_down(move |event, window, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    toggle_key.toggle(kind);
                    window.refresh();
                }
            });
    }

    let mut root = div().relative().w_full().child(trigger);
    if shown {
        let close = open_state.clone();
        let close_key = open_state.clone();
        let mut rows = div().flex().flex_col().gap(px(menu_style::GAP));
        let held = open_state.held(kind);
        let read = read.filter(|read| read.failed || read.loading || held.is_some());
        let footer = read.map(|read| {
            let busy = read.loading || held.is_some();
            let message = if read.failed || held.is_some() { "providersFailed" } else { "providersLoading" };
            let row = dsh_ui_prelude::retry_row::retry_row(
                ("web-search-menu-retry", DropdownOpenState::index(kind)),
                copy(read.locale, message),
                copy(read.locale, "retry"),
                busy,
                cx,
            )
            .tab_index(0);
            let state = open_state.clone();
            let before = items.clone();
            let retry = read.retry;
            keyboard_or_click(
                row,
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    if busy || state.held(kind).is_some() {
                        return;
                    }
                    state.set_held(kind, Some(before.clone()));
                    retry(window, cx);
                    let state = state.clone();
                    window
                        .spawn(cx, async move |cx| {
                            cx.background_executor().timer(dsh_ui_prelude::retry_row::RETRY_SPIN).await;
                            let _ = cx.update(|window, _| {
                                state.set_held(kind, None);
                                window.refresh();
                            });
                        })
                        .detach();
                    window.refresh();
                }),
            )
        });
        for (index, (item_id, label)) in held.unwrap_or(items).into_iter().enumerate() {
            rows = rows.child(menu_row(
                kind,
                index,
                item_id.clone(),
                label,
                item_id == selected_id,
                open_state.clone(),
                on_select.clone(),
                cx,
            ));
        }
        if let Some(footer) = footer {
            rows = rows.child(footer);
        }
        let popup = div()
            .id(menu_id)
            .occlude()
            .absolute()
            .top(relative(1.0))
            .left_0()
            .mt(px(menu_style::ANCHOR))
            .w_full()
            .max_w_full()
            .menu_card()
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.menu_surface_fill)
            .shadow(
                cx.theme()
                    .elevation_prominent(if cx.theme().appearance == Appearance::Dark {
                        p.alias_border_l3
                    } else {
                        p.alias_border_l1
                    }),
            )
            .on_mouse_down_out(move |_, window, _| {
                close.set_open(kind, false);
                window.refresh();
            })
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" && !event.is_held {
                    cx.stop_propagation();
                    close_key.set_open(kind, false);
                    window.refresh();
                }
            })
            .child(rows);
        root = root.child(dsh_ui_prelude::gpui::deferred(dsh_ui_prelude::surface::surface(
            format!("web-search-menu-{kind:?}"),
            dsh_ui_prelude::surface::From::Pointer,
            popup,
        )).with_priority(1100));
    }
    root
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TagTone {
    Neutral,
    Quiet,
}

/// The neutral and quiet arms of `tag` transcribed from
/// `ui-primitives/src/units/u146c/atoms.rs`.
fn tag(tone: TagTone, label: impl IntoElement, cx: &App) -> Div {
    let p = cx.theme().palette;
    let element = div()
        .flex()
        .flex_none()
        .items_center()
        .rounded(px(radius::PILL))
        .py(px(1.0))
        .px(px(8.0))
        .text_size(px(11.0))
        .line_height(px(17.0))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap();
    match tone {
        TagTone::Neutral => element
            .bg(p.alias_bg_module_platform)
            .text_color(p.alias_label_secondary),
        TagTone::Quiet => element.text_color(p.alias_label_tertiary),
    }
    .child(label)
}

/// The outline/small arm of `button` transcribed from
/// `ui-primitives/src/units/u146c/atoms.rs`.
fn outline_small_button(
    id: &'static str,
    label: impl IntoElement,
    disabled: bool,
    on_click: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    cx: &App,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let p = cx.theme().palette;
    let mut element = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(radius::SM))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_primary)
        .bg(dsh_ui_prelude::gpui::rgba(0x00000000))
        .border(px(0.5))
        .border_color(p.alias_border_l3);
    if disabled {
        element = element.cursor(CursorStyle::Arrow).opacity(0.4);
    } else {
        element = element
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover));
        if let Some(on_click) = on_click {
            element = element.on_click(move |_, window, cx| on_click(window, cx));
        }
    }
    element.child(label)
}

fn hint(text: impl Into<String>, color: Rgba) -> Div {
    div()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(color)
        .child(text.into())
}

#[allow(clippy::too_many_arguments)]
fn render_reset(
    id: &'static str,
    label: &'static str,
    disabled: bool,
    gesture: Gesture,
    dispatch: &Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let reset = div()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_secondary)
        .child(label);
    if disabled {
        return reset.cursor_default().into_any_element();
    }
    let action = dispatch.clone();
    keyboard_or_click(
        reset
            .id(id)
            .cursor_pointer()
            .tab_index(0)
            .focus_ring(cx)
            .hover(move |style| style.text_color(p.alias_label_primary)),
        Rc::new(move |window, cx| action(gesture.clone(), window, cx)),
    )
    .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_value_field(
    field: WebSearchField,
    input_id: &'static str,
    label: &'static str,
    hint_text: String,
    invalid_label: &'static str,
    state: &FieldState,
    numeric: bool,
    border_top: bool,
    disabled: bool,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let _ = numeric;
    let p = cx.theme().palette;
    let mut head = div().flex().items_center().gap(px(8.0)).child(
        div()
            .flex_1()
            .min_w_0()
            .text_size(px(13.0))
            .line_height(px(19.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.alias_label_primary)
            .child(label),
    );
    if state.overridden {
        head = head.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(tag(TagTone::Neutral, copy(locale, "overridden"), cx))
                .child(render_reset(
                    match field {
                        WebSearchField::Count => "web-search-count-reset",
                        WebSearchField::MessagesBaseUrl => "web-search-endpoint-reset",
                        WebSearchField::MaxUses => "web-search-max-uses-reset",
                        WebSearchField::LegacyApiKey => "web-search-key-reset",
                    },
                    copy(locale, "reset"),
                    disabled,
                    Gesture::ResetField(field),
                    dispatch,
                    cx,
                )),
        );
    }

    let mut out = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .py(px(12.0))
        .when(border_top, |element| {
            element.border_t(px(0.5)).border_color(p.alias_border_l2)
        })
        .child(head)
        .child(input.render(
            InputSpec {
                field,
                id: input_id,
                label,
                text: &state.text,
                secret: false,
                writable: !disabled,
                invalid: state.invalid,
                border: if state.invalid {
                    p.alias_state_error_primary
                } else {
                    p.alias_border_l4
                },
                fill: p.alias_bg_layer_3,
                ink: if disabled {
                    p.alias_label_tertiary
                } else {
                    p.alias_label_primary
                },
            },
            dispatch,
            window,
            cx,
        ));
    if state.invalid {
        out = out.child(hint(invalid_label, p.alias_state_error_primary));
    } else if !hint_text.is_empty() {
        out = out.child(hint(hint_text, p.alias_label_tertiary));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_secret_field(
    input_id: &'static str,
    label: &'static str,
    hint_text: String,
    state: &WebApiKeyState,
    disabled: bool,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.0))
                        .line_height(px(19.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(label),
                )
                .child(tag(
                    if state.configured {
                        TagTone::Neutral
                    } else {
                        TagTone::Quiet
                    },
                    copy(
                        locale,
                        if state.configured {
                            "apiKeySet"
                        } else {
                            "apiKeyUnsetApi"
                        },
                    ),
                    cx,
                )),
        )
        .child(input.render(
            InputSpec {
                field: WebSearchField::LegacyApiKey,
                id: input_id,
                label,
                text: &state.text,
                secret: true,
                writable: !disabled,
                invalid: false,
                border: p.alias_border_l4,
                fill: p.alias_bg_layer_3,
                ink: if disabled {
                    p.alias_label_tertiary
                } else {
                    p.alias_label_primary
                },
            },
            dispatch,
            window,
            cx,
        ))
        .child(hint(hint_text, p.alias_label_tertiary))
}

fn billing_copy(mode: WebBilling) -> (&'static str, &'static str) {
    match mode {
        WebBilling::Auto => ("billingAuto", "billingAutoHint"),
        WebBilling::Account => ("billingAccount", "billingAccountHint"),
        WebBilling::ApiKey => ("billingApiKey", "billingApiKeyHint"),
    }
}

fn field_separator(locale: Locale) -> &'static str {
    match locale {
        Locale::Zh | Locale::Ja => "、",
        _ => ", ",
    }
}

#[allow(clippy::too_many_arguments)]
fn render_billing_field(
    capability: Capability,
    billing: &WebBillingState,
    disabled: bool,
    border_top: bool,
    locale: Locale,
    open_state: DropdownOpenState,
    dispatch: &Dispatch,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    let (id, kind) = match capability {
        Capability::Search => (
            "plugin-config-web-search-billing",
            DropdownKind::SearchBilling,
        ),
        Capability::Fetch => (
            "plugin-config-web-fetch-billing",
            DropdownKind::FetchBilling,
        ),
    };
    let label = copy(locale, "billing");
    let mut head = div().flex().items_center().gap(px(8.0)).child(
        div()
            .flex_1()
            .min_w_0()
            .text_size(px(13.0))
            .line_height(px(19.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.alias_label_primary)
            .child(label),
    );
    if !billing.advanced_override.is_empty() {
        let fields = billing.advanced_override.join(field_separator(locale));
        head = head.child(tag(
            TagTone::Neutral,
            interpolate(
                copy(locale, "billingAdvancedOverride"),
                &[("fields", &fields)],
            ),
            cx,
        ));
    }
    let items = [WebBilling::Auto, WebBilling::Account, WebBilling::ApiKey]
        .into_iter()
        .map(|mode| {
            (
                mode.as_str().to_string(),
                copy(locale, billing_copy(mode).0).to_string(),
            )
        })
        .collect();
    let select_dispatch = dispatch.clone();
    let on_select = Rc::new(move |id: String, window: &mut Window, cx: &mut App| {
        let Some(mode) = WebBilling::parse(&id) else {
            return;
        };
        select_dispatch(
            Gesture::SelectBilling {
                capability,
                billing: mode,
            },
            window,
            cx,
        );
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .py(px(12.0))
        .when(border_top, |element| {
            element.border_t(px(0.5)).border_color(p.alias_border_l2)
        })
        .child(head)
        .child(render_dropdown(
            kind,
            id,
            match capability {
                Capability::Search => "plugin-config-web-search-billing-menu",
                Capability::Fetch => "plugin-config-web-fetch-billing-menu",
            },
            items,
            billing.value.as_str().to_string(),
            copy(locale, billing_copy(billing.value).0).to_string(),
            disabled || !billing.advanced_override.is_empty(),
            open_state,
            on_select,
            None,
            cx,
        ))
        .child(hint(
            copy(locale, billing_copy(billing.value).1),
            p.alias_label_tertiary,
        ))
}

fn render_read_failure(locale: Locale, dispatch: &Dispatch, cx: &App) -> Div {
    let p = cx.theme().palette;
    let retry_dispatch = dispatch.clone();
    let on_retry = Rc::new(move |window: &mut Window, cx: &mut App| {
        retry_dispatch(Gesture::RetryProviders, window, cx);
    });
    let retry = outline_small_button(
        "web-providers-retry",
        copy(locale, "retry"),
        false,
        Some(on_retry.clone()),
        cx,
    )
    .tab_index(0)
    .focus_ring(cx)
    .on_key_down(move |event, window, cx| {
        if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
            cx.stop_propagation();
            on_retry(window, cx);
        }
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_state_error_primary)
        .child(copy(locale, "providersFailed"))
        .child(retry)
}

#[allow(clippy::too_many_arguments)]
fn render_provider_select(
    capability: Capability,
    section: &WebProviderSectionState<WebSearchKind>,
    fetch_section: Option<&WebProviderSectionState<WebFetchKind>>,
    disabled: bool,
    providers_failed: bool,
    providers_loading: bool,
    description: Option<String>,
    hint_node: Option<AnyElement>,
    locale: Locale,
    open_state: DropdownOpenState,
    dispatch: &Dispatch,
    cx: &App,
) -> Div {
    let (id, menu_id, kind) = match capability {
        Capability::Search => (
            "plugin-config-web-search-provider",
            "plugin-config-web-search-provider-menu",
            DropdownKind::SearchProvider,
        ),
        Capability::Fetch => (
            "plugin-config-web-fetch-provider",
            "plugin-config-web-fetch-provider-menu",
            DropdownKind::FetchProvider,
        ),
    };
    let (selected, auto, options) = if let Some(fetch) = fetch_section {
        (&fetch.selected, fetch.auto, &fetch.options)
    } else {
        (&section.selected, section.auto, &section.options)
    };
    let current = options.iter().find(|option| option.id == *selected);
    let mut items = Vec::new();
    if auto {
        items.push((
            AUTO_ID.to_string(),
            copy(locale, "providerAuto").to_string(),
        ));
    }
    items.extend(
        options
            .iter()
            .map(|option| (option.id.clone(), provider_label(locale, option))),
    );
    let value_label = current
        .map(|option| provider_label(locale, option))
        .unwrap_or_else(|| copy(locale, "providerAuto").to_string());
    let select_dispatch = dispatch.clone();
    let on_select = Rc::new(
        move |provider_id: String, window: &mut Window, cx: &mut App| {
            select_dispatch(
                Gesture::SelectProvider {
                    capability,
                    provider_id,
                },
                window,
                cx,
            );
        },
    );
    let mut out = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .pt(px(8.0))
        .pb(px(12.0))
        .child(render_dropdown(
            kind,
            id,
            menu_id,
            items,
            selected.clone(),
            value_label,
            disabled,
            open_state,
            on_select,
            Some(ListRead {
                locale,
                failed: providers_failed,
                loading: providers_loading,
                retry: {
                    let dispatch = dispatch.clone();
                    Rc::new(move |window: &mut Window, cx: &mut App| {
                        dispatch(Gesture::RetryProviders, window, cx)
                    })
                },
            }),
            cx,
        ));
    let tertiary = cx.theme().palette.alias_label_tertiary;
    if let Some(description) = description.filter(|text| !text.is_empty()) {
        out = out.child(hint(description, tertiary));
    }
    if let Some(hint_node) = hint_node {
        out = out.child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .child(hint_node),
        );
    }
    // A menu that cannot be opened has no row for this.
    if providers_failed && disabled {
        out = out.child(render_read_failure(locale, dispatch, cx));
    }
    out
}

fn render_guide_link(locale: Locale, color: Rgba, cx: &App) -> AnyElement {
    let url = copy(locale, "searchGuideUrl");
    let label = copy(locale, "searchGuide");
    let click_url = url;
    let key_url = url;
    div()
        .id("web-search-guide")
        .cursor_pointer()
        .tab_index(0)
        .focus_ring(cx)
        .text_color(color)
        .hover(|style| style.underline())
        .child(label)
        .on_click(move |_, _, cx| cx.open_url(click_url))
        .on_key_down(move |event, _, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                cx.open_url(key_url);
            }
        })
        .into_any_element()
}

pub fn render_page(
    state: &WebSearchCardState,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    if !state.available {
        return div()
            .mb(px(12.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary)
            .child(copy(locale, "unavailable"));
    }

    let disabled = !state.writable || state.saving;
    let menu_disabled = disabled || state.selection_blocked;
    let mut root = div().flex().flex_col().w_full();
    if !state.writable {
        root = root.child(
            div()
                .mb(px(12.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_tertiary)
                .child(copy(locale, "readOnly")),
        );
    }

    let describe = |section_selected: &str, options: &[WebProviderOption]| {
        options
            .iter()
            .find(|option| option.id == section_selected)
            .and_then(|option| option.description.clone())
            .filter(|text| !text.is_empty())
    };

    let search_auto = state.search.auto && state.search.selected == AUTO_ID;
    let search_hint = if state.search.kind == WebSearchKind::DeepSeek || search_auto {
        Some(render_guide_link(locale, p.alias_link, cx))
    } else if state.search.kind == WebSearchKind::Plugin {
        Some(
            div()
                .text_color(p.alias_label_tertiary)
                .child(copy(locale, "pluginProviderHint"))
                .into_any_element(),
        )
    } else {
        None
    };

    let mut search_section = div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(copy(locale, "searchSection")),
        )
        .child(render_provider_select(
            Capability::Search,
            &state.search,
            None,
            menu_disabled,
            state.providers_failed,
            state.providers_loading,
            if search_auto {
                Some(copy(locale, "searchAutoHint").to_string())
            } else {
                describe(&state.search.selected, &state.search.options)
            },
            search_hint,
            locale,
            state.dropdown_open.clone(),
            dispatch,
            cx,
        ));

    if state.search.kind == WebSearchKind::DeepSeek {
        let mut panel = div()
            .flex()
            .flex_col()
            .px(px(16.0))
            .rounded(px(radius::MD))
            .bg(p.alias_bg_module_platform)
            .child(render_value_field(
                WebSearchField::Count,
                "plugin-config-web-search-count",
                copy(locale, "count"),
                copy(locale, "countHint").to_string(),
                copy(locale, "invalidCount"),
                &state.count,
                true,
                false,
                disabled,
                locale,
                input,
                dispatch,
                window,
                cx,
            ));
        if let Some(billing) = &state.search_billing {
            panel = panel.child(render_billing_field(
                Capability::Search,
                billing,
                disabled,
                true,
                locale,
                state.dropdown_open.clone(),
                dispatch,
                cx,
            ));
        }
        search_section = search_section.child(panel);
    } else if state.search.kind == WebSearchKind::Legacy {
        if let Some(key_state) = &state.legacy_key {
            let key_hint = interpolate(
                copy(locale, "legacyKeyHint"),
                &[("ref", key_state.ref_name.as_str())],
            );
            let endpoint_hint = interpolate(copy(locale, "baseUrlHint"), &[("path", "/messages")]);
            let panel = div()
                .flex()
                .flex_col()
                .px(px(16.0))
                .rounded(px(radius::MD))
                .bg(p.alias_bg_module_platform)
                .child(render_secret_field(
                    "plugin-config-web-search-key",
                    copy(locale, "credential"),
                    key_hint,
                    key_state,
                    !key_state.writable || state.saving,
                    locale,
                    input,
                    dispatch,
                    window,
                    cx,
                ))
                .child(render_value_field(
                    WebSearchField::MessagesBaseUrl,
                    "plugin-config-web-search-endpoint",
                    copy(locale, "baseUrl"),
                    endpoint_hint,
                    copy(locale, "invalidNumber"),
                    &state.messages_base_url,
                    false,
                    true,
                    disabled,
                    locale,
                    input,
                    dispatch,
                    window,
                    cx,
                ))
                .child(render_value_field(
                    WebSearchField::MaxUses,
                    "plugin-config-web-search-max-uses",
                    copy(locale, "maxUses"),
                    copy(locale, "maxUsesHint").to_string(),
                    copy(locale, "invalidMaxUses"),
                    &state.max_uses,
                    true,
                    true,
                    disabled,
                    locale,
                    input,
                    dispatch,
                    window,
                    cx,
                ));
            search_section = search_section.child(panel);
        }
    }
    root = root.child(search_section);

    let fetch_hint = if state.fetch.kind == WebFetchKind::Plugin {
        Some(
            div()
                .text_color(p.alias_label_tertiary)
                .child(copy(locale, "pluginProviderHint"))
                .into_any_element(),
        )
    } else {
        None
    };
    let mut fetch_section = div().flex().flex_col().mt(px(32.0)).child(
        div()
            .text_size(px(14.0))
            .line_height(px(20.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.alias_label_primary)
            .child(copy(locale, "fetchSection")),
    );
    let provider_block = render_provider_select(
        Capability::Fetch,
        // The search-shaped parameter is unused when a fetch section is
        // supplied; keeping one helper preserves identical layout logic.
        &state.search,
        Some(&state.fetch),
        menu_disabled,
        state.providers_failed,
        state.providers_loading,
        describe(&state.fetch.selected, &state.fetch.options),
        fetch_hint,
        locale,
        state.dropdown_open.clone(),
        dispatch,
        cx,
    );
    fetch_section = fetch_section.child(provider_block);
    if let Some(billing) = &state.fetch_billing {
        fetch_section = fetch_section.child(
            div()
                .flex()
                .flex_col()
                .px(px(16.0))
                .rounded(px(radius::MD))
                .bg(p.alias_bg_module_platform)
                .child(render_billing_field(
                    Capability::Fetch,
                    billing,
                    disabled,
                    false,
                    locale,
                    state.dropdown_open.clone(),
                    dispatch,
                    cx,
                )),
        );
    }
    root = root.child(fetch_section);

    let blocked = !state.dirty || state.invalid || state.saving;
    let mut footer = div().flex().items_center().gap(px(8.0)).pt(px(16.0));
    if state.failed {
        footer = footer.child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_state_error_primary)
                .child(copy(locale, "saveFailed")),
        );
    }
    let save_label = if state.saving {
        copy(locale, "saving")
    } else {
        copy(locale, "save")
    };
    let mut save = div()
        .id("web-search-save")
        .px(px(14.0))
        .py(px(5.0))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(dsh_ui_prelude::gpui::rgba(0x00000000))
        .text_size(px(13.0))
        .line_height(px(19.5))
        .bg(p.alias_label_primary)
        .text_color(p.alias_bg_layer_3)
        .child(save_label);
    if blocked {
        // A disabled button fades as a whole, so its label keeps its color
        // against the page.
        save = save
            .bg(dsh_ui_prelude::gpui::Hsla::from(p.alias_label_primary).opacity(0.4))
            .cursor_default();
    } else {
        let save_click = dispatch.clone();
        let save_key = dispatch.clone();
        save = save
            .cursor_pointer()
            .tab_index(0)
            .focus_ring(cx)
            .on_click(move |_, window, cx| save_click(Gesture::Save, window, cx))
            .on_key_down(move |event, window, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    save_key(Gesture::Save, window, cx);
                }
            });
    }
    root.child(footer.child(save))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready_snapshots() -> (WebNamespaceSnapshot, WebApiSnapshot, WebLegacySnapshot) {
        (
            WebNamespaceSnapshot {
                availability: Availability::Ready,
                writable: true,
                revision: Some(1),
                search_provider: Some(PROVIDER_API_SEARCH.into()),
                base_search_provider: Some(PROVIDER_API_SEARCH.into()),
                fetch_provider: Some(PROVIDER_LOCAL_FETCH.into()),
                base_fetch_provider: Some(PROVIDER_LOCAL_FETCH.into()),
            },
            WebApiSnapshot {
                availability: Availability::Ready,
                writable: true,
                revision: Some(2),
                count: Some(10),
                base_count: Some(10),
                ..Default::default()
            },
            WebLegacySnapshot {
                availability: Availability::Ready,
                writable: true,
                revision: Some(3),
                max_uses: Some(5),
                base_max_uses: Some(5),
                ..Default::default()
            },
        )
    }

    fn shipped_providers() -> ProviderList {
        ProviderList {
            search: vec![
                WebProviderInfo {
                    id: PROVIDER_API_SEARCH.into(),
                    title: None,
                    description: None,
                },
                WebProviderInfo {
                    id: PROVIDER_LEGACY_SEARCH.into(),
                    title: None,
                    description: None,
                },
            ],
            fetch: vec![
                WebProviderInfo {
                    id: PROVIDER_LOCAL_FETCH.into(),
                    title: None,
                    description: None,
                },
                WebProviderInfo {
                    id: PROVIDER_API_FETCH.into(),
                    title: None,
                    description: None,
                },
            ],
        }
    }

    #[test]
    fn all_eight_locales_cover_all_keys() {
        for locale in [
            Locale::En,
            Locale::Zh,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            for key in locales::KEYS {
                assert!(locales::lookup(locale, key).is_some(), "missing {key}");
            }
        }
    }

    #[test]
    fn a_new_read_of_the_provider_list_shows_as_loading_until_it_is_answered() {
        let (web, api, legacy) = ready_snapshots();
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        ctrl.set_providers_failed(true);
        ctrl.set_providers_loading();
        assert!(ctrl.state().providers_failed && ctrl.state().providers_loading);
        ctrl.publish_providers(shipped_providers());
        assert!(!ctrl.state().providers_failed && !ctrl.state().providers_loading);
    }

    #[test]
    fn unread_provider_list_shows_selected_id_without_marking_it_missing() {
        let (web, api, legacy) = ready_snapshots();
        let ctrl = WebSearchCardController::new(web, api, legacy);
        let state = ctrl.state();
        assert_eq!(state.search.options.len(), 1);
        assert_eq!(state.search.options[0].id, PROVIDER_API_SEARCH);
        assert!(!state.search.options[0].missing);
        assert_eq!(state.search.kind, WebSearchKind::DeepSeek);
    }

    #[test]
    fn provider_kinds_wait_for_registration_and_distinguish_plugins() {
        let (web, api, legacy) = ready_snapshots();
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        ctrl.publish_providers(ProviderList {
            search: vec![WebProviderInfo {
                id: "exa".into(),
                title: Some("Exa".into()),
                description: None,
            }],
            fetch: vec![WebProviderInfo {
                id: PROVIDER_LOCAL_FETCH.into(),
                title: None,
                description: None,
            }],
        });
        let state = ctrl.state();
        assert_eq!(state.search.kind, WebSearchKind::None);
        assert!(state.search.options.iter().any(|option| option.missing));
        ctrl.select_provider(Capability::Search, "exa".into());
        assert_eq!(ctrl.state().search.kind, WebSearchKind::Plugin);
    }

    #[test]
    fn count_accepts_only_javascript_integer_numbers_from_one_to_fifty() {
        let (web, api, legacy) = ready_snapshots();
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        for invalid in ["0", "51", "1.5", "many", "Infinity"] {
            ctrl.edit(WebSearchField::Count, invalid.into());
            assert!(ctrl.state().invalid, "{invalid}");
            assert!(ctrl.begin_save().is_none());
        }
        ctrl.edit(WebSearchField::Count, "0x32".into());
        assert!(!ctrl.state().invalid);
        let mutations = ctrl.begin_save().expect("hex count is a JavaScript number");
        assert!(mutations.contains(&SaveMutation::SetCount {
            value: Some(50),
            expected_revision: Some(2),
        }));
    }

    #[test]
    fn selecting_composed_provider_stages_clear_and_preserves_revision_baseline() {
        let (mut web, api, legacy) = ready_snapshots();
        web.search_provider = Some(PROVIDER_LEGACY_SEARCH.into());
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        ctrl.publish_providers(shipped_providers());
        ctrl.select_provider(Capability::Search, PROVIDER_API_SEARCH.into());
        let state = ctrl.state();
        assert!(state.dirty);
        assert_eq!(state.search.selected, PROVIDER_API_SEARCH);
        let mutations = ctrl.begin_save().expect("clear mutation");
        assert!(mutations.contains(&SaveMutation::SetProvider {
            capability: Capability::Search,
            provider: None,
            expected_revision: Some(1),
        }));
    }

    #[test]
    fn reset_without_a_stored_override_is_not_dirty() {
        let (web, api, legacy) = ready_snapshots();
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        ctrl.reset_field(WebSearchField::Count);
        assert!(!ctrl.state().dirty);
        assert!(ctrl.begin_save().is_none());
    }

    #[test]
    fn stored_override_equal_to_default_still_reads_overridden() {
        let (web, mut api, legacy) = ready_snapshots();
        api.count_overridden = true;
        let ctrl = WebSearchCardController::new(web, api, legacy);
        assert!(ctrl.state().count.overridden);
    }

    #[test]
    fn whitespace_endpoint_fields_lock_billing_exactly_like_the_oracle() {
        let (web, mut api, legacy) = ready_snapshots();
        api.search_base_url = Some(" ".into());
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        ctrl.publish_providers(shipped_providers());
        let state = ctrl.state();
        assert_eq!(
            state.search_billing.expect("billing").advanced_override,
            vec!["searchBaseURL"]
        );
    }

    #[test]
    fn key_draft_drops_when_legacy_is_deselected_and_trims_on_write() {
        let (mut web, api, legacy) = ready_snapshots();
        web.search_provider = Some(PROVIDER_LEGACY_SEARCH.into());
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        ctrl.publish_web_user_overrides(WebProviderUserOverrides::default());
        ctrl.publish_providers(shipped_providers());
        ctrl.edit(WebSearchField::LegacyApiKey, "  secret  ".into());
        assert!(ctrl.state().dirty);
        ctrl.select_provider(Capability::Search, PROVIDER_API_SEARCH.into());
        assert!(ctrl.state().legacy_key.is_none());
        assert!(!ctrl.state().dirty);
    }

    #[test]
    fn save_orders_api_legacy_then_selection_and_credential() {
        let (mut web, api, legacy) = ready_snapshots();
        web.search_provider = Some(PROVIDER_LEGACY_SEARCH.into());
        let mut ctrl = WebSearchCardController::new(web, api, legacy);
        ctrl.publish_providers(shipped_providers());
        ctrl.edit(WebSearchField::Count, "20".into());
        ctrl.edit(WebSearchField::MaxUses, "8".into());
        ctrl.select_provider(Capability::Fetch, PROVIDER_API_FETCH.into());
        ctrl.edit(WebSearchField::LegacyApiKey, " key ".into());
        let mutations = ctrl.begin_save().expect("mutations");
        let kinds: Vec<&'static str> = mutations
            .iter()
            .map(|mutation| match mutation {
                SaveMutation::SetCount { .. } => "count",
                SaveMutation::SetLegacyMaxUses { .. } => "maxUses",
                SaveMutation::SetProvider { .. } => "provider",
                SaveMutation::WriteCredential { .. } => "credential",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, vec!["count", "maxUses", "provider", "credential"]);
        assert!(mutations.contains(&SaveMutation::WriteCredential {
            ref_name: DEFAULT_API_KEY_REF.into(),
            secret: "key".into(),
        }));
    }
}
