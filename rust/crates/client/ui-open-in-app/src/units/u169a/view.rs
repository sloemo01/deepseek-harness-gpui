//! Shared file and directory opener: one default action, application menu,
//! and one reported outcome per gesture. Native GPUI port of
//! `OpenTargetButton.tsx` with the `OpenTargetButton.module.css` geometry.

use std::{rc::Rc, time::Instant};

use dsh_prelude::futures::future::LocalBoxFuture;
use dsh_ui_prelude::{
    ActiveTheme, Catalog, Locale,
    gpui::{
        ClickEvent, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ObjectFit,
        ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, StyledImage,
        Window, div, img, prelude::FluentBuilder, px, relative,
    },
    icon,
    metrics::radius,
};

use super::{
    locales::{message, message_with},
    outcome::OpenInAppOutcome,
};

/// Application metadata supplied by either the directory catalog or a file
/// association query.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenTargetApplication {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

/// Opening intent; default selection remains owned by the target's adapter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OpenTargetOperation {
    Default,
    Application(String),
    Reveal,
}

/// `'file' | 'directory'`: file reveal always stays last and is the default
/// only when no application is registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenTargetKind {
    File,
    Directory,
}

/// Gesture executor supplied by the target adapter. Resolves every gesture to
/// an outcome, including Host and transport failures; never rejects.
pub type Execute = Rc<dyn Fn(OpenTargetOperation) -> LocalBoxFuture<'static, OpenInAppOutcome>>;
/// Announcement seat each settled outcome is reported to; it outlives the control.
pub type Report = Rc<dyn Fn(OpenInAppOutcome)>;

/// Inputs shared by both target adapters and the file empty-state action.
pub struct OpenTargetSpec {
    pub kind: OpenTargetKind,
    pub applications: Vec<OpenTargetApplication>,
    pub default_id: Option<String>,
    pub failed: bool,
    pub busy: bool,
    pub loading: bool,
    pub prominent: bool,
    /// Keys hint shown beside the tooltip, e.g. the `workspace.openLocal` chord.
    pub shortcut_keys: Option<SharedString>,
    pub execute: Execute,
    pub report: Report,
    pub refresh: Option<Rc<dyn Fn()>>,
}

/// Native split button for files and directories.
///
/// Serialize gestures exactly like `useOpenTargetGesture`: a second gesture is
/// dropped while one is in flight, and the control stays disabled until the
/// executor settles.
pub struct OpenTargetButton {
    spec: OpenTargetSpec,
    menu_open: bool,
    pending: bool,
    in_flight: bool,
    /// Hover anchor of the tooltip delay (`Tooltip` `delayMs: 500`).
    hovering_since: Option<Instant>,
    /// Keyboard owner for the open menu. Created lazily so the public
    /// constructor remains independent of GPUI's render context.
    focus: Option<FocusHandle>,
    /// Current arrow-walk row over the selectable applications plus file reveal.
    highlight: Option<usize>,
}

impl OpenTargetButton {
    pub fn new(spec: OpenTargetSpec) -> Self {
        Self {
            spec,
            menu_open: false,
            pending: false,
            in_flight: false,
            hovering_since: None,
            focus: None,
            highlight: None,
        }
    }

    /// Replace adapter inputs (new file, fresh associations) without losing
    /// the in-flight serialization of the control.
    pub fn update_spec(&mut self, spec: OpenTargetSpec, cx: &mut Context<Self>) {
        self.spec = spec;
        cx.notify();
    }

    /// Files open through an application whenever one is registered: the
    /// OS-marked default when the Host reported one, else the first entry in
    /// the Shell's preference order. Reveal is only promoted with no
    /// registered application, so a missing default marker never hides the
    /// applications behind it.
    fn preferred(&self) -> Option<&OpenTargetApplication> {
        let apps = &self.spec.applications;
        let marked = self
            .spec
            .default_id
            .as_deref()
            .and_then(|id| apps.iter().find(|app| app.id == id));
        match self.spec.kind {
            OpenTargetKind::File => marked.or(apps.first()),
            OpenTargetKind::Directory => marked,
        }
    }

    fn has_menu(&self) -> bool {
        let reveal_row = usize::from(self.spec.kind == OpenTargetKind::File);
        self.spec.loading || self.spec.failed || self.spec.applications.len() + reveal_row > 1
    }

    fn disabled(&self) -> bool {
        self.pending || self.spec.busy || self.spec.loading
    }

    /// Selectable menu rows: every application, then the file-only reveal
    /// footer. The failure row is disabled in the oracle and never joins the walk.
    fn selectable_menu_rows(&self) -> usize {
        self.spec.applications.len() + usize::from(self.spec.kind == OpenTargetKind::File)
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.highlight = None;
        cx.notify();
    }

    fn activate_menu_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(application) = self.spec.applications.get(index) {
            let id = application.id.clone();
            self.act(OpenTargetOperation::Application(id), cx);
        } else if self.spec.kind == OpenTargetKind::File && index == self.spec.applications.len() {
            self.act(OpenTargetOperation::Reveal, cx);
        }
    }

    fn menu_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.control
            || event.keystroke.modifiers.alt
            || event.keystroke.modifiers.platform
        {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" if !event.is_held => self.close_menu(cx),
            "tab" if event.keystroke.modifiers.shift => self.close_menu(cx),
            "tab" => {
                if let Some(index) = self.highlight {
                    self.activate_menu_row(index, cx);
                } else if self.selectable_menu_rows() > 0 {
                    self.highlight = Some(0);
                    cx.notify();
                }
            }
            "up" | "down" | "home" | "end" => {
                let rows = self.selectable_menu_rows();
                if rows == 0 {
                    return;
                }
                let current = self.highlight.filter(|index| *index < rows);
                self.highlight = Some(match event.keystroke.key.as_str() {
                    "home" => 0,
                    "end" => rows - 1,
                    "up" => current.map_or(rows - 1, |index| (index + rows - 1) % rows),
                    _ => current.map_or(0, |index| (index + 1) % rows),
                });
                cx.notify();
            }
            "enter" | "space" if !event.is_held => {
                if let Some(index) = self.highlight {
                    self.activate_menu_row(index, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn reveal_default(&self) -> bool {
        self.spec.kind == OpenTargetKind::File && self.preferred().is_none() && !self.spec.loading
    }

    /// The guarded action callback: drop overlapping gestures, report the
    /// settled outcome, then re-enable.
    fn act(&mut self, operation: OpenTargetOperation, cx: &mut Context<Self>) {
        if self.in_flight {
            return;
        }
        self.in_flight = true;
        self.pending = true;
        self.menu_open = false;
        self.highlight = None;
        cx.notify();
        let execute = Rc::clone(&self.spec.execute);
        let report = Rc::clone(&self.spec.report);
        cx.spawn(async move |entity, cx| {
            let outcome = execute(operation).await;
            report(outcome);
            if let Some(entity) = entity.upgrade() {
                let _ = entity.update(cx, |this, cx| {
                    this.in_flight = false;
                    this.pending = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The Host's default marker is best effort. With none, request the
    /// application this control names instead of letting the OS resolve the
    /// association again.
    fn primary_operation(&self) -> OpenTargetOperation {
        if self.reveal_default() {
            return OpenTargetOperation::Reveal;
        }
        if let Some(preferred) = self.preferred() {
            if Some(preferred.id.as_str()) != self.spec.default_id.as_deref() {
                return OpenTargetOperation::Application(preferred.id.clone());
            }
        }
        OpenTargetOperation::Default
    }

    fn primary_label(&self, locale: Locale) -> String {
        match self.preferred() {
            None => message(locale, "path.reveal"),
            Some(preferred) => message_with(locale, "open.title", &[("app", &preferred.name)]),
        }
    }
}

/// One application image with a per-image fallback glyph, shared by main and
/// menu buttons (`ApplicationIcon`).
fn application_icon(
    source: Option<&str>,
    size: f32,
    color: impl Into<dsh_ui_prelude::gpui::Hsla> + Copy + 'static,
) -> impl IntoElement {
    match source {
        None | Some("") => icon("right-up-outline")
            .size(size)
            .color(color)
            .into_any_element(),
        Some(source) => img(SharedString::from(source.to_string()))
            .size(px(size))
            .object_fit(ObjectFit::Contain)
            .with_fallback(move || {
                icon("right-up-outline")
                    .size(size)
                    .color(color)
                    .into_any_element()
            })
            .into_any_element(),
    }
}

impl Render for OpenTargetButton {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let locale = cx.global::<Catalog>().locale();
        let prominent = self.spec.prominent;
        let disabled = self.disabled();
        let has_menu = self.has_menu();
        let menu_open = self.menu_open && !disabled && has_menu;
        let reveal_default = self.reveal_default();
        let preferred_id = self.preferred().map(|app| app.id.clone());
        let primary_label = self.primary_label(locale);
        if self
            .hovering_since
            .is_some_and(|since| since.elapsed().as_millis() < 500)
        {
            // Poll the 500ms tooltip delay.
            window.request_animation_frame();
        }

        // Geometry from OpenTargetButton.module.css: compact rows sit within
        // the document header's 28px control row at 24px height; the
        // unpreviewable empty state uses a 36px labeled variant.
        let (height, rounding, icon_size, font_size, pad_main_x, pad_main_y, pad_chev, gap) =
            if prominent {
                (
                    36.0,
                    radius::MD,
                    18.0,
                    14.0,
                    14.0,
                    6.0,
                    (6.0, 10.0, 6.0, 10.0),
                    6.0,
                )
            } else {
                (
                    24.0,
                    radius::SM,
                    13.0,
                    11.0,
                    5.0,
                    3.0,
                    (3.0, 4.0, 3.0, 3.0),
                    4.0,
                )
            };
        let chevron_size = if prominent { 14.0 } else { 10.0 };

        let loading_skeleton = self.spec.loading && preferred_id.is_none();
        let preferred_icon = self
            .preferred()
            .and_then(|app| app.icon.as_deref().map(str::to_owned));
        let main_label = if prominent {
            Some(if reveal_default {
                message(locale, "path.reveal")
            } else {
                message(locale, "path.open")
            })
        } else {
            None
        };

        let primary = cx.listener(|this, _: &ClickEvent, _window, cx| {
            if this.disabled() {
                return;
            }
            let operation = this.primary_operation();
            this.act(operation, cx);
        });

        let mut main = div()
            .id("open-target-main")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .min_w(px(24.0))
            .gap(px(gap))
            .px(px(pad_main_x))
            .py(px(pad_main_y))
            .text_color(p.alias_label_primary)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.hovering_since = if *over { Some(Instant::now()) } else { None };
                cx.notify();
            }))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(primary)
            });
        if loading_skeleton {
            main = main.child(
                div()
                    .flex_none()
                    .size(px(if prominent { 18.0 } else { 13.0 }))
                    .rounded(px(radius::XS))
                    .bg(p.alias_interactive_bg_hover),
            );
        } else if reveal_default {
            main = main.child(
                icon("folder-open-outline")
                    .size(icon_size)
                    .color(p.alias_label_primary),
            );
        } else {
            main = main.child(application_icon(
                preferred_icon.as_deref(),
                icon_size,
                p.alias_label_primary,
            ));
        }
        if let Some(label) = main_label {
            main = main.child(label);
        }

        let mut split = div()
            .id("open-target-split")
            .flex()
            .flex_none()
            .items_center()
            .h(px(height))
            .overflow_hidden()
            .rounded(px(rounding))
            .border(px(0.5))
            .border_color(if prominent {
                p.alias_border_l2
            } else {
                p.alias_border_l4
            })
            .text_size(px(font_size))
            // OpenTargetButton.module.css keeps `line-height: 16px` on both
            // compact and large variants; the large variant changes only font,
            // padding, height, gap, and radius.
            .line_height(px(16.0))
            .child(main);

        if has_menu {
            let chevron = cx.listener(|this, _: &ClickEvent, window, cx| {
                if this.disabled() {
                    return;
                }
                if !this.menu_open {
                    if let Some(refresh) = &this.spec.refresh {
                        refresh();
                    }
                    this.highlight = (this.selectable_menu_rows() > 0).then_some(0);
                    if let Some(focus) = &this.focus {
                        window.focus(focus);
                    }
                } else {
                    this.highlight = None;
                }
                this.menu_open = !this.menu_open;
                cx.notify();
            });
            let mut chevron_button = div()
                .id("open-target-chevron")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .min_w(px(24.0))
                // Compact chevron padding is `3px 4px 3px 3px`; the large
                // variant is `6px 10px`. GPUI's symmetric px helper cannot
                // express the compact asymmetric inline padding.
                .pt(px(pad_chev.0))
                .pr(px(pad_chev.1))
                .pb(px(pad_chev.2))
                .pl(px(pad_chev.3))
                .border_l(px(0.5))
                .border_color(p.alias_border_l4)
                .text_color(p.alias_label_secondary)
                .child(
                    icon("chevron-down-outline")
                        .size(chevron_size)
                        .color(p.alias_label_secondary),
                );
            if !disabled {
                chevron_button = chevron_button
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(chevron);
            }
            split = split.child(chevron_button);
        }

        let mut root = div().id("open-target").flex_none().child(split);

        if self.focus.is_none() {
            self.focus = Some(cx.focus_handle());
        }
        if menu_open {
            root = root
                .relative()
                .child(gpui_deferred_menu(self, window, cx, locale));
        } else if let Some(since) = self.hovering_since {
            // `Tooltip` side="bottom" delayMs={500}: the hint appears only
            // after the hover settles, and hides with the menu or the pointer.
            if since.elapsed().as_millis() >= 500 && !disabled {
                let shortcut = self.spec.shortcut_keys.clone();
                root = root.relative().child(gpui_deferred_tooltip(
                    primary_label.clone(),
                    shortcut,
                    cx,
                ));
            }
        }

        root.on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            if this.menu_open {
                this.menu_key(event, cx);
            }
        }))
    }
}

/// The bottom-anchored tooltip: primary label plus the optional shortcut
/// chord, matching `Tooltip` portal rendering in the web control.
fn gpui_deferred_tooltip(
    label: String,
    shortcut: Option<SharedString>,
    cx: &mut Context<OpenTargetButton>,
) -> impl IntoElement {
    let p = cx.theme().palette;
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .whitespace_nowrap()
        .child(label);
    if let Some(keys) = shortcut {
        row = row.child(
            div()
                .flex_none()
                .text_color(p.alias_label_caption)
                .child(keys),
        );
    }
    let tip = div()
        .id("open-target-tooltip")
        .absolute()
        .top(relative(1.0))
        .left_1_2()
        .mt(px(6.0))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(radius::SM))
        .bg(p.alias_bg_layer_3)
        .shadow(cx.theme().elevation_soft(p.alias_border_l2))
        .text_size(px(11.0))
        .line_height(px(16.0))
        .text_color(p.alias_label_primary)
        .child(row);
    dsh_ui_prelude::gpui::deferred(tip)
}

/// The dense dropdown: applications in catalog order, the disabled failure row
/// when the association query failed, and — files only — the reveal row pinned
/// last. Labels and ordering mirror `OpenTargetButton.tsx`'s `Menu` items.
fn gpui_deferred_menu(
    entity: &OpenTargetButton,
    window: &mut Window,
    cx: &mut Context<OpenTargetButton>,
    locale: Locale,
) -> impl IntoElement {
    let p = cx.theme().palette;
    let preferred_id = entity.preferred().map(|app| app.id.clone());
    let kind = entity.spec.kind;
    let focus = entity.focus.clone();

    let mut items = div().flex().flex_col();
    for (index, app) in entity.spec.applications.iter().enumerate() {
        let label = if Some(app.id.as_str()) == preferred_id.as_deref() {
            message_with(locale, "path.appDefault", &[("app", &app.name)])
        } else {
            app.name.clone()
        };
        let id = app.id.clone();
        let icon_source = app.icon.clone();
        let row = div()
            .id(SharedString::from(format!("open-target-app:{}", app.id)))
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_h(px(30.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .whitespace_nowrap()
            .text_color(p.alias_label_primary)
            .when(entity.highlight == Some(index), |row| {
                row.bg(p.alias_interactive_bg_hover)
            })
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(
                div()
                    .flex_none()
                    .size(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.alias_menu_icon)
                    .child(application_icon(
                        icon_source.as_deref(),
                        14.0,
                        p.alias_menu_icon,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let operation = OpenTargetOperation::Application(id.clone());
                this.act(operation, cx);
            }));
        items = items.child(row);
    }
    if entity.spec.failed {
        items = items.child(
            div()
                .id("open-target-unavailable")
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_h(px(30.0))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(radius::MD))
                .whitespace_nowrap()
                .opacity(0.4)
                .text_color(p.alias_label_primary)
                .child(message(locale, "path.appsError")),
        );
    }

    let scrollable = div()
        .id("open-target-menu-scroll")
        .flex_col()
        .min_h_0()
        .overflow_y_scroll()
        .child(items);

    let footer = (kind == OpenTargetKind::File).then(|| {
        let label = if entity.reveal_default() {
            let reveal = message(locale, "path.reveal");
            message_with(locale, "path.appDefault", &[("app", &reveal)])
        } else {
            message(locale, "path.reveal")
        };
        let reveal = div()
            .id("open-target-reveal")
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(4.0))
            .min_h(px(30.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .whitespace_nowrap()
            .text_color(p.alias_label_primary)
            .when(
                entity.highlight == Some(entity.spec.applications.len()),
                |row| row.bg(p.alias_interactive_bg_hover),
            )
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .child(
                div()
                    .flex_none()
                    .size(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        icon("folder-open-outline")
                            .size(14.0)
                            .color(p.alias_menu_icon),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.act(OpenTargetOperation::Reveal, cx);
            }));
        // In the oracle the border belongs to Menu's pinned footer container,
        // not to the reveal row, so it spans the card edge-to-edge.
        div()
            .flex_none()
            .flex_col()
            .mt(px(3.0))
            .pt(px(3.0))
            .border_t(px(0.5))
            .border_color(p.alias_border_l2)
            .child(reveal)
    });

    let mut menu = div()
        .id("open-target-menu")
        .when_some(focus, |menu, focus| menu.track_focus(&focus))
        .absolute()
        .top(relative(1.0))
        .right_0()
        .mt(px(4.0))
        .p(px(4.0))
        .flex()
        .flex_col()
        .min_w(px(144.0).min(window.viewport_size().width - px(24.0)))
        .max_w(px(360.0).min(window.viewport_size().width - px(24.0)))
        .max_h(window.viewport_size().height - px(24.0))
        .rounded(px(radius::LG))
        .bg(p.specific_menu)
        .shadow(cx.theme().elevation_panel(p.alias_border_l1))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.menu_key(event, cx);
        }))
        .child(scrollable);
    if let Some(footer) = footer {
        menu = menu.child(footer);
    }
    let menu = menu.on_mouse_down_out(cx.listener(|this, _, _, cx| {
        this.close_menu(cx);
    }));

    dsh_ui_prelude::gpui::deferred(menu)
}

/// The `shell.overlay` toast banner: mobile handoff confirmation or a
/// native-open failure. Geometry from `Toast.module.css`; timing from
/// `Toast.tsx` (3000ms hold, 1000ms fade, then dismiss).
pub mod toast {
    use std::time::{Duration, Instant};

    use dsh_ui_prelude::{
        ActiveTheme, Catalog, Locale,
        gpui::{
            Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window, div,
            px,
        },
        icon,
        metrics::radius,
    };

    use crate::units::u169a::{
        locales::message,
        open_toast::{OpenInAppToastSource, toast_copy_key},
        outcome::OpenInAppOutcome,
    };

    /// Full-opacity hold before the fade starts (`HOLD_MS`).
    pub const HOLD: Duration = Duration::from_millis(3000);
    /// Fade duration; must agree with the stylesheet's toast-fade duration.
    pub const FADE: Duration = Duration::from_millis(1000);
    /// Slide-in duration (`dsh-toast-in`).
    pub const SLIDE_IN: Duration = Duration::from_millis(160);

    /// Floating top-center banner reading the shared outcome store.
    pub struct OpenInAppToast {
        source: std::rc::Rc<OpenInAppToastSource>,
        shown_seq: Option<u64>,
        shown_at: Instant,
    }

    impl OpenInAppToast {
        pub fn new(source: std::rc::Rc<OpenInAppToastSource>) -> Self {
            Self {
                source,
                shown_seq: None,
                shown_at: Instant::now(),
            }
        }

        /// Poll the outcome store; cheap because snapshots are stable.
        pub fn sync(&mut self, cx: &mut Context<Self>) {
            let current = self.source.toast.get();
            match current {
                Some(state) if self.shown_seq != Some(state.seq) => {
                    self.shown_seq = Some(state.seq);
                    self.shown_at = Instant::now();
                    cx.notify();
                }
                None if self.shown_seq.is_some() => {
                    self.shown_seq = None;
                    cx.notify();
                }
                _ => {}
            }
        }
    }

    impl Render for OpenInAppToast {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.sync(cx);
            let locale = cx.global::<Catalog>().locale();
            let p = cx.theme().palette;
            let empty = div().id("open-in-app-toast-empty");
            let Some(seq) = self.shown_seq else {
                return empty.into_any_element();
            };
            let Some(state) = self.source.toast.get() else {
                return empty.into_any_element();
            };
            if state.seq != seq {
                return empty.into_any_element();
            }
            let elapsed = self.shown_at.elapsed();
            // Drive the hold/fade cycle with animation frames, then dismiss at
            // hold + fade exactly like the web banner's timeout.
            window.request_animation_frame();
            let opacity = if elapsed < HOLD {
                // Slide-in ramps opacity over 160ms.
                let t = (elapsed.as_secs_f32() / SLIDE_IN.as_secs_f32()).min(1.0);
                t
            } else if elapsed < HOLD + FADE {
                1.0 - (elapsed - HOLD).as_secs_f32() / FADE.as_secs_f32()
            } else {
                self.source.dismiss();
                0.0
            };

            let failed = matches!(state.outcome, OpenInAppOutcome::Failed(_));
            let key = toast_copy_key(&state.outcome);
            let text = message(locale, key);
            let glyph = if failed {
                icon("warning-outline")
                    .size(14.0)
                    .color(p.alias_state_warn_label)
            } else {
                icon("check-circle-outline")
                    .size(14.0)
                    .color(p.alias_state_success_primary)
            };
            let _ = Locale::default();

            div()
                .id("open-in-app-toast")
                .absolute()
                .top(px(40.0))
                .left_1_2()
                .flex()
                .items_center()
                .gap(px(10.0))
                .max_w(px(640.0))
                .px(px(16.0))
                .py(px(12.0))
                .rounded(px(radius::LG))
                .bg(p.alias_toast_bg)
                .text_color(p.alias_toast_label)
                .text_size(px(14.0))
                .line_height(px(22.0))
                .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
                .opacity(opacity)
                .child(glyph)
                .child(text)
                .into_any_element()
        }
    }
}
