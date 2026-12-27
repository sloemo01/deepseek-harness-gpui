//! The window while the original's full Web client paints it, and what the
//! native window says about that client. The way back is drawn by the native
//! window and takes its click there, so it works whatever the page does.

use dsh_ui_prelude::{ActiveTheme, Locale, components::hairline, hint, icon};
use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};

use dsh_client_ui_primitives::units::u131b::controls::{SegmentedTab, segmented_control, switch_control};
use dsh_host_plugin_inventory::approval_answerers;
use dsh_host_plugin_inventory::tier_index::level::{Level, PluginChoice, Reason};

use super::Hero;
use super::plugin_bridge::{self, Failure, Notice};
use super::session_menu::local_copy;

type Copy = &'static [(Locale, &'static str)];

const USE_NATIVE: Copy = &[(Locale::En, "Use native interface"), (Locale::Zh, "使用原生界面")];
const INTERFACES: Copy = &[(Locale::En, "DSH's own window"), (Locale::Zh, "DSH 原生窗口")];
const VISIT: Copy = &[(Locale::En, "Show it for now"), (Locale::Zh, "暂时显示")];
const RETURN: Copy = &[(Locale::En, "Back to the original interface"), (Locale::Zh, "返回原版界面")];
const FILES: Copy = &[
    (Locale::En, "Added files will be lost. Click again to switch"),
    (Locale::Zh, "已添加的文件将丢失，再次点击即可切换"),
];
const STUCK: Copy = &[
    (Locale::En, "Not responding. Use native interface"),
    (Locale::Zh, "页面无响应，使用原生界面"),
];
const UNUSABLE: Copy = &[
    (Locale::En, "The original interface did not open, so DSH shows its own."),
    (Locale::Zh, "原版界面未能打开，已改用原生界面。"),
];
const ENDED: Copy = &[
    (Locale::En, "The original interface stopped working, so DSH shows its own."),
    (Locale::Zh, "原版界面意外退出，已改用原生界面。"),
];
const ENABLED: Copy = &[(Locale::En, "Enabled plugins:"), (Locale::Zh, "已启用的插件：")];
const READY: Copy = &[
    (Locale::En, "The original interface is ready for your plugins."),
    (Locale::Zh, "插件所需的原版界面已就绪。"),
];
const OPEN: Copy = &[(Locale::En, "Open it"), (Locale::Zh, "打开")];
const AGAIN: Copy = &[(Locale::En, "Try again"), (Locale::Zh, "重试")];
const PLUGINS: Copy = &[(Locale::En, "Open Plugins"), (Locale::Zh, "打开插件页")];

const INTERFACE: Copy = &[(Locale::En, "Interface"), (Locale::Zh, "界面")];
const AUTOMATIC: Copy = &[(Locale::En, "Automatic"), (Locale::Zh, "自动")];
const ORIGINAL: Copy = &[(Locale::En, "Original"), (Locale::Zh, "原版")];
const NATIVE: Copy = &[(Locale::En, "Native"), (Locale::Zh, "原生")];
const NEEDS_NATIVE: Copy = &[
    (Locale::En, "Automatic keeps the native interface for this plugin."),
    (Locale::Zh, "自动模式下，此插件使用原生界面。"),
];
const NEEDS_ORIGINAL: Copy = &[
    (Locale::En, "Automatic opens the original interface for this plugin, because it"),
    (Locale::Zh, "自动模式下，此插件会打开原版界面，因为它"),
];
const WINDOW_WIDE: Copy = &[
    (Locale::En, "The whole window uses the original interface as long as one enabled plugin needs it."),
    (Locale::Zh, "只要有一个已启用的插件需要原版界面，整个窗口就会使用原版界面。"),
];

const APPROVALS: Copy = &[(Locale::En, "Answer approval requests"), (Locale::Zh, "代为回答审批请求")];
const APPROVALS_OFF: Copy = &[
    (Locale::En, "If you turn this on, this plugin can approve commands and file changes without asking you, including its own. For now, it isn't asked."),
    (Locale::Zh, "开启后，此插件可以不经询问就批准命令和文件更改，包括它自己的请求。目前不会询问它。"),
];
const APPROVALS_ON: Copy = &[
    (Locale::En, "This plugin can approve commands and file changes without asking you, including its own. It isn't asked about control of your Mac."),
    (Locale::Zh, "此插件可以不经询问就批准命令和文件更改，包括它自己的请求。对 Mac 的控制不会询问它。"),
];

fn in_chinese(cx: &gpui::App) -> bool {
    cx.global::<dsh_ui_prelude::locale::Catalog>().locale() == Locale::Zh
}

/// What a plugin does that needs the original interface, to follow "it".
fn why(reason: Reason, cx: &gpui::App) -> SharedString {
    let chinese = match reason.key() {
        "draws.sidebar" => "在侧边栏中显示内容",
        "draws.right-panel" => "在右侧面板中显示内容",
        "draws.header" => "在对话标题栏中显示内容",
        "draws.replies" => "在回复中显示内容",
        "draws.message-box" => "在输入框中显示内容",
        "draws.above-message-box" => "在输入框上方显示内容",
        "draws.below-message-box" => "在输入框下方显示内容",
        "draws.start-screen" => "在起始页中显示内容",
        "draws.window" => "在窗口上方显示内容",
        "draws.own-page" => "有自己的页面",
        "draws.settings" => "在设置中显示内容",
        "draws.plugins-page" => "在插件页中显示内容",
        "draws.menus" => "在菜单中显示内容",
        "draws.other" => "在其他位置显示内容",
        "changes.sidebar" => "修改侧边栏",
        "changes.right-panel" => "修改右侧面板",
        "changes.header" => "修改对话标题栏",
        "changes.conversation" => "修改对话内容",
        "changes.message-box" => "修改输入框",
        "changes.page" => "修改页面的某些部分",
        "restyles.page" => "改变整个页面的外观",
        "watches.page" => "跟踪页面的所有变化",
        "reads.input" => "响应页面各处的粘贴、拖放、输入或选择",
        "adds.shortcuts-or-menus" => "添加快捷键、补全、预览或菜单项",
        "uses.page-services" => "使用只有原版页面才有的功能",
        "changes.start-page" => "在页面启动前修改页面",
        "opens.places" => "允许其他插件在其中显示内容",
        "patches.browser" => "修改浏览器的功能",
        _ => "包含无法识别的操作",
    };
    if in_chinese(cx) { chinese.into() } else { reason.text().into() }
}

/// "a", "a and b", "a, b and c".
fn in_a_row(parts: &[SharedString]) -> String {
    match parts {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => parts.join(""),
    }
}

/// Whether the plugin `name` gets the original interface, where what it does
/// to the page works.
pub(super) fn gets_original(name: &str) -> bool {
    plugin_bridge::plugin_page(name).is_some_and(|(choice, automatic)| match choice {
        PluginChoice::Automatic => automatic.level == Level::Original,
        choice => choice == PluginChoice::AlwaysOriginal,
    })
}

/// The setting on a plugin's page for the interface it gets.
pub(super) fn plugin_setting<V: 'static>(name: &str, cx: &mut Context<V>) -> Option<AnyElement> {
    let (choice, automatic) = plugin_bridge::plugin_page(name)?;
    // It shows nothing in either interface.
    if automatic.level == Level::Nothing {
        return None;
    }
    let p = cx.theme().palette;
    let options = [
        ("automatic", AUTOMATIC, PluginChoice::Automatic),
        ("always-original", ORIGINAL, PluginChoice::AlwaysOriginal),
        ("always-native", NATIVE, PluginChoice::AlwaysNative),
    ];
    let current = options.iter().find(|option| option.2 == choice).map_or("automatic", |option| option.0);
    let tabs = options.iter().map(|(value, copy, _)| SegmentedTab::text(*value, local_copy(copy, cx), format!("plugin-interface-{value}"), "")).collect();
    let package = name.to_owned();
    let changed = std::rc::Rc::new(move |value: String, _: &mut Window, cx: &mut gpui::App| {
        let Some((_, _, choice)) = options.iter().find(|option| option.0 == value) else { return };
        super::shared_preferences::set(super::shared_preferences::PLUGIN_PAGES, plugin_bridge::choices_with(&package, *choice));
        plugin_bridge::plugin_choices_changed(cx);
    });
    let zh = in_chinese(cx);
    let reason = if automatic.level == Level::Original {
        let whys: Vec<SharedString> = automatic.reasons.iter().take(3).map(|reason| why(*reason, cx)).collect();
        let needs = local_copy(NEEDS_ORIGINAL, cx);
        SharedString::from(if zh { format!("{needs}{}。", whys.join("、")) } else { format!("{needs} {}.", in_a_row(&whys)) })
    } else {
        local_copy(NEEDS_NATIVE, cx)
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().text_size(px(14.0)).font_weight(gpui::FontWeight::MEDIUM).text_color(p.alias_label_primary).child(local_copy(INTERFACE, cx)))
            .child(div().flex().child(segmented_control(
                "plugin-interface",
                tabs,
                current,
                false,
                crate::platform::reduced_motion(),
                changed,
            )))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .text_size(px(13.0))
                    .text_color(p.alias_label_secondary)
                    .child(reason)
                    .child(local_copy(WINDOW_WIDE, cx)),
            )
            .into_any_element(),
    )
}

/// The switch that lets a plugin answer approval requests, on the page of a
/// plugin that listens for them. It starts off, and only the person turns it.
pub(super) fn approval_setting<V: 'static>(name: &str, cx: &mut Context<V>) -> Option<AnyElement> {
    let answerers = approval_answerers::current()?;
    let mut asking = plugin_bridge::answers_approvals(name);
    let known = answerers.allowed();
    if known.contains(name) && !asking.iter().any(|package| package == name) {
        asking.push(name.to_owned());
    }
    if asking.is_empty() {
        return None;
    }
    let allowed = asking.iter().any(|package| known.contains(package));
    let p = cx.theme().palette;
    let changed = move |allow: bool, window: &mut Window, _: &mut gpui::App| {
        for package in &asking {
            if let Err(error) = answerers.set(package, allow) {
                log::warn!("whether {package} may answer approvals was not saved: {error}");
            }
        }
        window.refresh();
    };
    let title = local_copy(APPROVALS, cx);
    Some(
        div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(div().text_size(px(14.0)).font_weight(gpui::FontWeight::MEDIUM).text_color(p.alias_label_primary).child(title))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(if allowed { p.alias_state_warn_label } else { p.alias_label_secondary })
                            .child(local_copy(if allowed { APPROVALS_ON } else { APPROVALS_OFF }, cx)),
                    ),
            )
            .child(switch_control("plugin-answers-approvals", allowed, false, changed, cx))
            .into_any_element(),
    )
}

/// Height of the round button, and its place in the strip beside the window's
/// own buttons.
const BUTTON: f32 = 26.0;
const TOP: f32 = 11.0;
const LEFT: f32 = 88.0;
const LEFT_FULLSCREEN: f32 = 12.0;
/// Width the button's menu needs, with its distance from the window's edge.
const MENU_ROOM: f32 = 252.0;

/// No window buttons at the left: in full screen, and in a browser.
fn bare(window: &Window) -> bool {
    !crate::platform::darwin_frame() || window.is_fullscreen()
}

/// How far the button lies from the left. A plugin's page on a phone may have a
/// control of its own in the usual place, and keeps another one free.
fn button_left(window: &Window) -> f32 {
    if bare(window) { plugin_bridge::corner().unwrap_or(LEFT_FULLSCREEN) } else { LEFT }
}

/// Press-guard id of the button's menu.
const MENU: &str = "interface-menu";

/// The button beside the window's own.
fn round_button(id: &'static str, cx: &gpui::App) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .absolute()
        .h(px(BUTTON))
        .min_w(px(BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .rounded(px(BUTTON / 2.0))
        .occlude()
        .cursor_pointer()
        .bg(p.alias_bg_layer_1)
        .border(hairline())
        .border_color(p.alias_border_l3)
        .text_color(p.alias_label_secondary)
        .hover(move |style| style.text_color(p.alias_label_primary))
}

/// At most three names, then how many more.
fn listed(names: &[String]) -> String {
    const SHOWN: usize = 3;
    let mut text = names.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > SHOWN {
        text.push_str(&format!(" +{}", names.len() - SHOWN));
    }
    text
}

impl Hero {
    /// The window while the full Web client owns it.
    pub(super) fn full_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.sidebar_forge.stop();
        if !std::mem::replace(&mut self.full_page_shown, true) {
            cx.defer_in(window, |hero, window, cx| hero.enter_full_page(window, cx));
        }
        // As in the original, the blur lies behind the whole window and only the
        // page's sidebar is clear. In full screen that has a fill of its own.
        let blurred = (!bare(window)).then(|| gpui::Bounds::new(gpui::Point::default(), window.viewport_size()));
        window.set_background_effect_rect(blurred, px(0.0));
        plugin_bridge::sync_fullscreen(bare(window));
        div()
            .size_full()
            .relative()
            // Tints the blur like the native sidebar's.
            .bg(super::shell::sidebar_fill(cx))
            // The top strip outside the client's controls falls through the
            // web view's hit test; it moves and zooms the window as a title bar.
            .when(!bare(window), |root| {
                root.child(super::shell::window_drag_band(super::shell::FRAME_TOP_CLEARANCE))
            })
            .on_mouse_up(gpui::MouseButton::Left, |_, _, _| plugin_bridge::focus_full_client())
            .child(div().absolute().inset_0().child(plugin_bridge::shared_overlay()))
            .child(plugin_bridge::guest_pages())
            // Pages of the native Browser tabs lie over everything drawn.
            .child(super::browser::sweep())
            .child(self.way_back(window, cx))
            .children(self.way_back_menu(window, cx))
            .children(self.toast_overlay(window, cx))
            .child(hint::overlay())
            .into_any_element()
    }

    /// What the native window has and the original's page has not, and the way
    /// back for good.
    fn way_back_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // A page that answers nothing cannot be left for a while.
        if !self.full_page_menu || plugin_bridge::full_client_stuck() {
            return None;
        }
        let trash = super::pages::Panel::Trash;
        let visit = |panel: Option<super::pages::Panel>| {
            move |hero: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                hero.full_page_menu = false;
                hero.full_page_visit = panel;
                plugin_bridge::visit_native_interface(cx);
            }
        };
        let left = button_left(window).min(f32::from(window.viewport_size().width) - MENU_ROOM);
        Some(
            super::menu::surface(cx)
                .id("interface-menu")
                .absolute()
                .top(px(TOP + BUTTON + 6.0))
                .left(px(left))
                .on_mouse_down_out(cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                    super::press::dismissed(MENU, event.position);
                    hero.full_page_menu = false;
                    cx.notify();
                }))
                .child(super::menu::label(local_copy(INTERFACES, cx), cx))
                .child(super::menu::row("visit-trash", "trash-outline", trash.label(cx), Vec::new(), Some(super::menu::Tone::Normal), cx).on_click(cx.listener(visit(Some(trash)))))
                .child(super::menu::row("visit-native", "eye-outline", local_copy(VISIT, cx), Vec::new(), Some(super::menu::Tone::Normal), cx).on_click(cx.listener(visit(None))))
                .child(super::menu::separator(cx))
                .child(super::menu::row("stay-native", "pin-outline", local_copy(USE_NATIVE, cx), Vec::new(), Some(super::menu::Tone::Normal), cx).on_click(cx.listener(|hero, _, _, cx| {
                    hero.full_page_menu = false;
                    if !plugin_bridge::warn_about_files() {
                        plugin_bridge::use_native_interface(cx);
                    }
                    cx.notify();
                })))
                .into_any_element(),
        )
    }

    /// The way to the original's page while it waits behind the native window:
    /// where that page has the way back, or below the header's buttons where a
    /// header or the opener of a hidden sidebar takes that place.
    pub(super) fn return_button(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !plugin_bridge::original_waits() {
            return None;
        }
        let button = round_button("return-to-original", cx);
        let button = if !self.sidebar_open() || self.drawer() || bare(window) {
            button.top(px(TOP + BUTTON)).right(px(LEFT_FULLSCREEN))
        } else {
            button.top(px(TOP)).left(px(LEFT))
        };
        let button = button
            .on_click(|_, _, cx| plugin_bridge::return_to_original(cx))
            .child(icon("chevron-left-outline").size(14.0))
            .child(hint::hint("return-to-original-hint", local_copy(RETURN, cx), hint::Side::Bottom));
        Some(gpui::deferred(button).with_priority(1).into_any_element())
    }

    /// Above the page, which is cut out here. It says what it does in words
    /// once the page stops answering.
    fn way_back(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let words = if plugin_bridge::full_client_stuck() {
            Some(STUCK)
        } else {
            plugin_bridge::warned_about_files().then_some(FILES)
        };
        // Words take more room than the page keeps free.
        let left = if words.is_some() && bare(window) { LEFT_FULLSCREEN } else { button_left(window) };
        round_button("use-native-interface", cx)
            .top(px(TOP))
            .left(px(left))
            .when(words.is_some(), |button| button.rounded(px(10.0)))
            .on_click(cx.listener(|hero, event: &gpui::ClickEvent, _, cx| {
                if plugin_bridge::full_client_stuck() || plugin_bridge::warned_about_files() {
                    plugin_bridge::use_native_interface(cx);
                } else if !super::press::closed_by(MENU, event) {
                    hero.full_page_menu = !hero.full_page_menu;
                }
                cx.notify();
            }))
            .child(icon("window-outline").size(14.0))
            .when_some(words, |button, words| button.px(px(10.0)).text_size(px(13.0)).child(local_copy(words, cx)))
            .when(words.is_none() && !self.full_page_menu, |button| {
                button.child(hint::hint("use-native-interface-hint", local_copy(INTERFACES, cx), hint::Side::Bottom))
            })
    }

    /// Tell the bridge whether the person is in the middle of something, and
    /// show what it has to say about the full Web client.
    pub(super) fn follow_full_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.full_page_shown) {
            plugin_bridge::hide_guest_pages();
            cx.defer_in(window, |hero, window, cx| hero.leave_full_page(window, cx));
        }
        plugin_bridge::set_in_use(self.in_use(window, cx));
        let Some(notice) = plugin_bridge::take_notice() else { return };
        cx.defer_in(window, move |hero, window, cx| hero.show_full_page_notice(notice, window, cx));
    }

    /// Whether the person is in the middle of something here.
    fn in_use(&self, window: &Window, cx: &gpui::App) -> bool {
        !self.turn.draft.is_empty()
            || self.keeps_unsent_parts()
            || self.turn.busy()
            || self.turn.creating_for_person()
            || self.turn_running()
            || self.overlay_open()
            || self.pages.active.is_some()
            || self.voice.expanded()
            || !self.voice.idle()
            || self.in_voice_call()
            || self.focused_side_chat(window, cx).is_some()
    }

    /// Whether the unsent message has parts that only this window can hold.
    fn keeps_unsent_parts(&self) -> bool {
        !self.turn.quotes.is_empty() || !self.turn.attachments.is_empty() || self.turn.uploads_pending()
    }

    /// The original's page just took the window: it goes on with this chat.
    fn enter_full_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_page_toast();
        // The search belongs to this window; it is not waiting on the way back.
        if self.quick_search_open() {
            self.close_search(window, cx);
        }
        // What an earlier page said is not about this one.
        plugin_bridge::take_open_chat();
        let session = self.turn.session.clone();
        if let Some(session) = session.as_deref() {
            super::read_aloud::leave(session, cx);
        }
        let first = !std::mem::replace(&mut self.full_page_entered, true);
        if first && !self.conversing() && self.turn.draft.is_empty() && !self.keeps_unsent_parts() {
            // Nothing was done here since the start: the page keeps the chat it
            // opened itself, the last one. A plugin at the message box may have
            // given this window's empty chat its Session already.
            plugin_bridge::enter_full_client(None, None, None);
            return;
        }
        let workspace = self.session_create_destination().map(|(workspace, _)| workspace);
        let draft = (!self.keeps_unsent_parts()).then_some(self.turn.draft.as_str());
        plugin_bridge::enter_full_client(session.as_deref(), workspace, draft);
    }

    /// The window is back: go on with the chat the page showed last.
    fn leave_full_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (open, left) = plugin_bridge::take_open_chat();
        for (session, draft) in left {
            self.take_page_draft(Some(&session), draft, window, cx);
        }
        if let Some(chat) = open {
            // A new chat there is the new chat here, which may have no Session yet.
            let new_here = chat.blank && !self.conversing();
            if !new_here && self.turn.session.as_deref() != Some(chat.session.as_str()) {
                self.open_session(Some(&chat.session), window, cx);
            }
            let session = if new_here { self.turn.session.clone() } else { Some(chat.session) };
            self.take_page_draft(session.as_deref(), chat.draft, window, cx);
        }
        self.refresh_sessions(window, cx);
        self.full_page_menu = false;
        match self.full_page_visit.take() {
            Some(panel) => self.open_panel(panel, window, cx),
            None => self.focus_composer(window, cx),
        }
    }

    /// `text` is what the page last had as the unsent message of `session`, or
    /// of a new chat.
    fn take_page_draft(&mut self, session: Option<&str>, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.session.as_deref() != session {
            let kept = session.unwrap_or_default();
            if self.drafts.get(kept).is_some_and(|(_, files, quotes)| !files.is_empty() || !quotes.is_empty()) {
                return;
            }
            self.drafts.remove(kept);
            self.persist_draft(session, &text);
        } else if !self.keeps_unsent_parts() && self.turn.draft != text {
            self.persist_draft(session, &text);
            self.turn.draft = text;
            self.turn.draft_revision += 1;
            self.sync_composer(window, cx);
        }
    }

    fn show_full_page_notice(&mut self, notice: Notice, window: &mut Window, cx: &mut Context<Self>) {
        use super::toast::ToastAction::{OpenPlugins, UseOriginal};
        match notice {
            Notice::Ready => {
                self.show_page_toast(false, local_copy(READY, cx), vec![(local_copy(OPEN, cx), UseOriginal)], window, cx);
            }
            Notice::Failed(failure, names) => {
                let why = local_copy(if failure == Failure::Ended { ENDED } else { UNUSABLE }, cx);
                let text = if names.is_empty() {
                    why
                } else {
                    SharedString::from(format!("{why} {} {}", local_copy(ENABLED, cx), listed(&names)))
                };
                let links = vec![(local_copy(PLUGINS, cx), OpenPlugins), (local_copy(AGAIN, cx), UseOriginal)];
                self.show_page_toast(true, text, links, window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::listed;
    use crate::app::Hero;
    use crate::app::plugin_bridge::SlotEntry;
    use crate::platform::plugin_bridge::pretend_catalog;
    use gpui::{AppContext as _, TestAppContext};

    /// The original's page takes over a window with an empty chat DSH opened
    /// for a plugin, and waits while a sent message still gets its chat.
    #[gpui::test]
    fn only_what_the_person_does_keeps_the_page_away(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        for (plugin, message) in [(true, false), (false, true), (true, true)] {
            let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
            cx.run_until_parked();
            chat.update_in(cx, |chat, window, cx| {
                assert!(!chat.in_use(window, cx));
                chat.workspace_baseline_ready = true;
                chat.sessions.baseline_ready = true;
                chat.selected_workspace = Some("w".to_owned());
                chat.no_presets = true;
                if plugin {
                    pretend_catalog(vec![SlotEntry {
                        slot: "conversation.input.right".to_owned(),
                        id: Some("mine".to_owned()),
                        ..Default::default()
                    }]);
                    chat.open_chat_for_plugins(window, cx);
                    pretend_catalog(Vec::new());
                    assert!(chat.turn.creating);
                }
                if message {
                    chat.submit("hello", false, window, cx);
                    assert!(chat.turn.creating && chat.turn.draft.is_empty());
                }
                assert_eq!(chat.in_use(window, cx), message, "plugin {plugin}, message {message}");
            });
        }
    }

    #[test]
    fn reasons_read_as_one_sentence() {
        let parts = ["a", "b", "c"].map(gpui::SharedString::from);
        assert_eq!([1, 2, 3].map(|count| super::in_a_row(&parts[..count])), ["a", "a and b", "a, b and c"]);
        assert_eq!(super::in_a_row(&[]), "");
    }

    #[test]
    fn a_long_list_of_plugins_is_cut_short() {
        let names: Vec<String> = ["a", "b", "c", "d", "e"].map(str::to_owned).to_vec();
        assert_eq!(listed(&names[..2]), "a, b");
        assert_eq!(listed(&names), "a, b, c +2");
    }
}
