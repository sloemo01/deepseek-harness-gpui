//! Rust migration crate for `packages/client/ui-settings-general`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.
//!
//! # Shell consumption contract (browser-shell / native shell lanes)
//!
//! The shell composes the oracle General column in exactly this order — the
//! contract is verified against the live oracle WebUI (`settings` panel,
//! 1440×900, dark theme, 2026 capture):
//!
//! 1. **Roster and ordering** come from
//!    [`units::u158b::general_items::project_general_items`] (contribution ids
//!    + oracle `order` values) and the flat visual expansion from
//!    [`units::u158b::general_controls::project_general_control_rows`]
//!    (font-settings expansion, verbose-hides-folded-replies, availability
//!    lifetimes). Rows render in ascending `(order, sequence)`; the section
//!    column strips only the final row's separator
//!    ([`units::u158b::general_items::general_section`]).
//! 2. **Behavior** is owned by the reducer
//!    [`units::u158b::general_controls::apply_general_control_intent`]: the
//!    shell feeds it parsed intents, performs the returned
//!    [`units::u158b::general_controls::GeneralSettingsMutation`] through its
//!    ordered settings writer, and honors the outcome flags
//!    (`open_shortcut_editor`, `confirm_full_access`, `ignored`). No control
//!    is decorative: selectors documented as optimistic repaint from reducer
//!    state, controlled switches repaint only from Host-accepted mirror state.
//! 3. **Crate-owned rows** ([`units::u158b::general_items::OwnedGeneralRow`]):
//!    - `developer-tools` (order 15): render with
//!      [`units::u158b::general_items::render_developer_tools_row`], driven by
//!      accepted `ui-settings.enabled` mirror state plus a
//!      [`units::u158b::general_controls::SwitchWriteLifecycle`] the shell
//!      settles per write. The shell captures the analytics timestamp BEFORE
//!      issuing the write and tracks `code_work_view_toggle` only when
//!      [`units::u158b::general_controls::should_track_code_work_view_toggle`]
//!      holds after the write settles.
//!    - `desktop-update-channel` (order 95, desktop bridge only):
//!      [`units::u158b::views::render_desktop_channel_row`].
//!    - `current-version` (order 100):
//!      [`units::u158b::views::render_current_version_row`], omitted entirely
//!      when build version metadata is absent.
//! 4. **Feature-owned rows** are rendered by their own crates at the projected
//!    positions: permission (`ui-permission-presets`), language (`locale`),
//!    appearance/font-size/font-family (`ui-theme`), transcript selectors and
//!    performance/usage (`ui-chat`), shortcuts (`ui-shortcuts`), link opening
//!    (`ui-chat`, only when the browser tab contribution exists), composer
//!    Enter (`ui-conversation`), action cards (`ui-action-cards`, while the
//!    namespace is served), session-log upload (`ui-settings-session-log`,
//!    while served). Their mutation field paths and acceptance semantics are
//!    fixed in [`units::u158b::general_controls`]; feature crates must not
//!    re-decide them.
//! 5. **Shell chrome** (trigger, header, close, document action, onboarding
//!    coordination, desktop update indicator/badge, host release prompt) is
//!    exported through [`units::u158a`] and [`units::u158b::views`]; panel
//!    geometry is in [`units::u158b::views::render_settings_panel`].
//!
//! Both themes are served by construction: every renderer reads the GPUI
//! `ActiveTheme` palette tokens that mirror the oracle's `--dsw-alias-*` CSS
//! variables, so light/dark paint diverges exactly where the oracle's tokens
//! diverge.

pub mod units;
