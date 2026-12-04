//! Native rendering of the install wizard's states and dialogs.

use dsh_ui_prelude::{
    ActiveTheme,
    composer::ComposerInput,
    div,
    gpui::{AnyElement, App, Entity, FontWeight, Hsla, SharedString, deferred, prelude::*},
    icon,
    metrics::radius,
    px,
};

use crate::units::u153b::{
    effects::Action as ManagerAction,
    offered_registries,
    state::{InstallPhase, InstallRun, InstallState, RegistryChoice},
};

use super::{
    page_model::{
        failure_text, input_problem_sentence, install_attempt_line, install_screen_facts,
        subject_lines,
    },
    page_view::{
        ButtonSize, ButtonTone, Dispatch, ModalShell, PageGesture, button, button_element,
        button_sized, modal_shell, state_dot_sized, text, tr, tr0,
    },
    style,
};

fn subject_card(
    install: &InstallState,
    locale: dsh_ui_prelude::Locale,
    cx: &App,
) -> Option<AnyElement> {
    let t = |key: &str, params: &[(&str, &str)]| tr(locale, key, params);
    let lines = subject_lines(install, &t)?;
    let p = cx.theme().palette;
    let mut card = div()
        .flex()
        .flex_col()
        .items_center()
        .min_w_0()
        .gap(px(6.0))
        .p(px(16.0))
        .rounded(px(radius::LG))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .child(
            div()
                .text_size(px(15.0))
                .line_height(px(22.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(lines.title),
        );
    if let Some(description) = lines.description {
        card = card.child(text(description, 13.0, 20.0, p.alias_label_secondary));
    }
    if let Some(version) = lines.version {
        card = card.child(text(
            tr(locale, "installVersion", &[("version", &version)]),
            12.0,
            18.0,
            p.alias_label_tertiary,
        ));
    }
    if lines.show_spec {
        card = card.child(
            text(lines.spec, 12.0, 18.0, p.alias_label_tertiary).font_family("monospace"),
        );
    }
    Some(card.into_any_element())
}

fn terminal(
    run: &InstallRun,
    index: usize,
    total: usize,
    locale: dsh_ui_prelude::Locale,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let lines: Vec<&str> = run.output.lines().collect();
    let omitted = lines.len().saturating_sub(12);
    let visible: Vec<String> = if lines.len() <= 12 {
        lines.iter().map(|line| (*line).to_owned()).collect()
    } else {
        let mut shown = lines[..6]
            .iter()
            .map(|line| (*line).to_owned())
            .collect::<Vec<_>>();
        shown.push(tr(locale, "terminalCollapse", &[]));
        shown.extend(
            lines[lines.len() - 6..]
                .iter()
                .map(|line| (*line).to_owned()),
        );
        shown
    };
    let status = if run.exit_code.is_none() {
        tr0(locale, "terminalRunning")
    } else {
        match run.exit_code.flatten() {
            Some(0) => tr0(locale, "terminalDone"),
            Some(code) => tr(locale, "terminalExitCode", &[("code", &code.to_string())]),
            None => tr0(locale, "terminalNoExitCode"),
        }
    };
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(px(radius::SM))
        .bg(p.alias_bg_module_platform)
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l2)
        .child(
            div()
                .flex()
                .justify_between()
                .px(px(10.0))
                .py(px(6.0))
                .text_size(px(11.0))
                .text_color(p.alias_label_tertiary)
                .child(format!("{} {index}/{total}", run.command))
                .child(status),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .px(px(10.0))
                .py(px(8.0))
                .font_family("monospace")
                .text_size(px(11.5))
                .line_height(px(17.0))
                .text_color(p.alias_label_secondary)
                .children(visible.into_iter().map(|line| div().min_w_0().child(line)))
                .when(omitted > 0, |el| el),
        )
        .into_any_element()
}

fn guide_example(
    key: &'static str,
    title_key: &'static str,
    example_key: &'static str,
    hint_key: &'static str,
    locale: dsh_ui_prelude::Locale,
    checking: bool,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let example = tr0(locale, example_key);
    // Oracle `.guideItem`: the title, hint and example beside a small Fill
    // button centred on them; the text column is the taller, so centring the
    // row places both as the oracle's start-aligned row with a centred button.
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .py(px(8.0))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    text(tr0(locale, title_key), 13.0, 20.0, p.alias_label_primary)
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    text(
                        tr0(locale, hint_key),
                        style::install::HINT_FONT,
                        style::install::HINT_LINE,
                        p.alias_label_tertiary,
                    )
                    .mt(px(6.0)),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        // The width of the space after the label.
                        .gap(px(3.0))
                        .text_size(px(12.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_tertiary)
                        .child(tr0(locale, "installGuideExampleLabel"))
                        .child(div().font_family(cx.theme().typography.code_family.clone()).child(example.clone())),
                ),
        )
        .child(
            div().flex_none().child(button_sized(
                SharedString::from(format!("install-guide-{key}")),
                tr0(locale, "installGuideFill"),
                false,
                ButtonSize::Small,
                ButtonTone::Normal,
                !checking,
                PageGesture::Manager(ManagerAction::EditInstall(example)),
                dispatch,
                cx,
            )),
        )
        .into_any_element()
}

/// The spec screen (oracle `InstallDialog` idle and checking): the field, the
/// guide and registry toggles, then the safety note above a wide Install.
fn spec_screen(
    install: &InstallState,
    locale: dsh_ui_prelude::Locale,
    viewport: (f32, f32),
    spec_focused: bool,
    guide_open: bool,
    spec_editor: Option<Entity<ComposerInput>>,
    registry_editor: Option<Entity<ComposerInput>>,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let checking = install.phase == InstallPhase::Checking;
    let empty = install.spec.trim().is_empty();
    let resolved = install.registries.as_ref().and_then(|r| r.resolved.as_deref());
    let t = |key: &str, params: &[(&str, &str)]| tr(locale, key, params);
    let invalid = install.input_error.is_some();
    let business: Hsla = p.alias_state_business_primary.into();
    let field_border: Hsla = if invalid {
        p.alias_state_error_primary.into()
    } else if spec_focused {
        business
    } else {
        p.alias_border_l4.into()
    };
    let field = div()
        .flex()
        .items_center()
        .h(px(style::install::INPUT_HEIGHT))
        .px(px(style::install::INPUT_PAD_X))
        .rounded(px(radius::MD))
        // The focused field's half-pixel border and inset half-pixel ring.
        .border(if spec_focused && !invalid {
            px(1.0)
        } else {
            dsh_ui_prelude::components::hairline()
        })
        .border_color(field_border)
        .bg(p.alias_bg_layer_3)
        .text_size(px(style::install::INPUT_FONT))
        .text_color(p.alias_label_primary)
        .child(
            div().flex_1().min_w_0().child(
                spec_editor
                    .map(IntoElement::into_any_element)
                    .unwrap_or_else(|| install.spec.clone().into_any_element()),
            ),
        );
    let mut body = div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(style::install::BODY_GAP))
        .child(div().flex().flex_col().gap(px(style::install::FIELD_GAP)).child(field));
    if let Some(error) = &install.input_error {
        let sentence = input_problem_sentence(
            &error.problem,
            &error.reason,
            error.registries.as_deref(),
            resolved,
            &t,
        );
        body = body.child(
            text(sentence, 12.0, 18.0, p.alias_state_error_primary).mt(px(-4.0)),
        );
    } else {
        let hint_key = if install.spec == tr0(locale, "installGuideGitExample") {
            Some("installGitTemplateHint")
        } else if install.spec == tr0(locale, "installGuidePathExample") {
            Some("installPathTemplateHint")
        } else {
            None
        };
        if let Some(key) = hint_key {
            body = body.child(text(tr0(locale, key), 12.0, 18.0, p.alias_label_secondary).mt(px(-4.0)));
        }
    }
    let chevron = |open: bool| {
        let glyph = if open { "chevron-up-outline" } else { "chevron-down-outline" };
        icon(glyph).size(14.0).color(p.alias_label_secondary)
    };
    let guide_toggle = div()
        .id("install-guide-toggle")
        .focusable()
        .tab_index(0)
        .flex()
        .items_center()
        .gap(px(4.0))
        .mt(px(4.0))
        .text_size(px(style::install::GUIDE_FONT))
        .text_color(p.alias_label_secondary)
        .cursor_pointer()
        .hover(move |style| style.text_color(p.alias_label_primary))
        .child(chevron(guide_open))
        .child(tr0(
            locale,
            if guide_open {
                "installGuideHide"
            } else {
                "installGuideToggle"
            },
        ))
        .on_click({
            let dispatch = dispatch.clone();
            move |_, window, cx| dispatch(PageGesture::InstallGuideToggle, window, cx)
        });
    let chosen = match &install.registry {
        RegistryChoice::Custom(_) => tr0(locale, "registryCustom"),
        RegistryChoice::Offered(registry) => {
            crate::units::u153b::presentation::registry_text(registry.as_deref(), resolved, &t).0
        }
    };
    let registry_open = install.registry_open && install.phase == InstallPhase::Idle;
    let registry_toggle = div()
        .id("install-registry-toggle")
        .focusable()
        .tab_index(0)
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .pl(px(10.0))
        .pr(px(8.0))
        .rounded(px(radius::MD))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(if registry_open {
            p.alias_border_l3
        } else {
            p.alias_border_l4
        })
        .bg(if registry_open {
            p.alias_bg_layer_3
        } else {
            p.alias_bg_layer_2
        })
        .text_size(px(style::install::GUIDE_FONT))
        .text_color(p.alias_label_secondary)
        .when(checking, |toggle| toggle.opacity(0.6))
        .when(!checking, |toggle| {
            let dispatch = dispatch.clone();
            toggle
                .cursor_pointer()
                .hover(move |style| style.text_color(p.alias_label_primary))
                .on_click(move |_, window, cx| {
                    dispatch(PageGesture::Manager(ManagerAction::ToggleRegistry), window, cx)
                })
        })
        .child(tr0(locale, "registryToggle"))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(chosen),
        )
        .child(chevron(registry_open));
    let mut registry_anchor = div().relative().child(registry_toggle);
    if registry_open {
        registry_anchor = registry_anchor.child(registry_panel(
            install,
            locale,
            viewport,
            registry_editor,
            dispatch.clone(),
            cx,
        ));
    }
    body = body.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(px(12.0))
            .gap_y(px(8.0))
            .child(guide_toggle)
            .child(registry_anchor),
    );
    if guide_open {
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .py(px(8.0))
                .px(px(14.0))
                .rounded(px(radius::LG))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_layer_1)
                .child(guide_example(
                    "id",
                    "installGuideIdTitle",
                    "installGuideIdExample",
                    "installGuideIdHint",
                    locale,
                    checking,
                    dispatch.clone(),
                    cx,
                )),
        );
    }
    let safety = div()
        .flex()
        .items_start()
        .gap(px(style::install::SAFETY_GAP))
        .py(px(style::install::SAFETY_PAD))
        .px(px(12.0))
        .rounded(px(radius::MD))
        .bg(p.alias_state_warn_tertiary)
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_secondary)
        .child(
            div()
                .flex_none()
                .mt(px(2.0))
                .child(icon("warning-outline").size(14.0).color(p.alias_state_warn_primary)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .min_w_0()
                .child(tr0(locale, "installGuideSafety"))
                .child(tr0(locale, "installUpgradeNotice")),
        );
    let run = button_element(
        "install-run",
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .when(checking, |label| {
                label.child(state_dot_sized(
                    super::page_model::DotState::Ongoing,
                    None,
                    dsh_ui_prelude::gpui::ElementId::Name("install-checking-dot".into()),
                    cx,
                ))
            })
            .child(tr0(
                locale,
                if checking {
                    "installChecking"
                } else {
                    "installRun"
                },
            )),
        true,
        ButtonSize::Wide,
        ButtonTone::Normal,
        !checking && !empty,
        false,
        false,
        PageGesture::Manager(ManagerAction::RunInstall),
        dispatch.clone(),
        cx,
    );
    let footer = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(style::install::FOOTER_GAP))
        .child(safety)
        .child(run);
    modal_shell(
        "plugin-install-dialog",
        ModalShell {
            title: tr0(locale, "installTitle"),
            description: (!install.mirror_recovery).then(|| tr0(locale, "installDescription")),
            close_label: tr0(locale, "close"),
            dismissible: true,
            headless: false,
            width: style::install::DIALOG_WIDTH,
            viewport,
        },
        Some(body),
        Some(footer),
        PageGesture::Manager(ManagerAction::CloseInstall),
        dispatch,
        cx,
    )
}

/// The registry options floating from their toggle (oracle `.registry`).
fn registry_panel(
    install: &InstallState,
    locale: dsh_ui_prelude::Locale,
    viewport: (f32, f32),
    registry_editor: Option<Entity<ComposerInput>>,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let resolved = install.registries.as_ref().and_then(|r| r.resolved.as_deref());
    let t = |key: &str, params: &[(&str, &str)]| tr(locale, key, params);
    let radio = |checked: bool| {
        let brand: Hsla = p.alias_brand_primary.into();
        div()
            .flex_none()
            .mt(px(2.0))
            .size(px(16.0))
            .rounded_full()
            .border(px(if checked { 5.0 } else { 1.0 }))
            .border_color::<Hsla>(if checked {
                brand
            } else {
                p.alias_label_tertiary.into()
            })
            .bg(p.alias_bg_layer_1)
    };
    let mut panel = div()
        .id("install-registry-panel")
        .occlude()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .w(px(440.0_f32.min(viewport.0 - 24.0)))
        .p(px(8.0))
        .rounded(px(radius::LG))
        .bg(p.alias_bg_layer_2)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
        .on_click(|_, _, cx| cx.stop_propagation());
    for registry in offered_registries(install.registries.as_ref()) {
        let checked = matches!(&install.registry, RegistryChoice::Offered(current) if current == &registry);
        let (name, host) = crate::units::u153b::presentation::registry_text(registry.as_deref(), resolved, &t);
        let choose = dispatch.clone();
        let choice = RegistryChoice::Offered(registry.clone());
        panel = panel.child(
            div()
                .id(SharedString::from(format!(
                    "install-registry-{}",
                    registry.clone().unwrap_or_default()
                )))
                .flex()
                .items_start()
                .gap(px(10.0))
                .py(px(8.0))
                .px(px(10.0))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .on_click(move |_, window, cx| {
                    choose(
                        PageGesture::Manager(ManagerAction::ChooseRegistry(choice.clone())),
                        window,
                        cx,
                    )
                })
                .child(radio(checked))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_primary)
                        .child(name.clone())
                        .when(name != host, |title| {
                            title.child(text(host, 12.0, 18.0, p.alias_label_tertiary))
                        }),
                ),
        );
    }
    let custom = matches!(install.registry, RegistryChoice::Custom(_));
    let mut custom_option = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .py(px(8.0))
        .px(px(10.0))
        .rounded(px(radius::MD))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(10.0))
                .child(radio(custom))
                .child(text(tr0(locale, "registryCustom"), 13.0, 20.0, p.alias_label_primary)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .h(px(style::install::CUSTOM_FIELD_HEIGHT))
                .ml(px(26.0))
                .px(px(10.0))
                .rounded(px(radius::MD))
                .border(dsh_ui_prelude::components::hairline())
                .border_color::<Hsla>(if install.registry_error {
                    p.alias_state_error_primary.into()
                } else {
                    p.alias_border_l4.into()
                })
                .bg(p.alias_bg_layer_3)
                .text_size(px(13.0))
                .text_color(p.alias_label_primary)
                .child(div().flex_1().min_w_0().children(registry_editor)),
        );
    if install.registry_error {
        custom_option = custom_option.child(
            text(tr0(locale, "registryCustomInvalid"), 12.0, 18.0, p.alias_state_error_primary)
                .ml(px(26.0)),
        );
    }
    custom_option = custom_option.child(
        text(tr0(locale, "registryCustomHint"), 12.0, 18.0, p.alias_label_tertiary).ml(px(26.0)),
    );
    panel = panel.child(custom_option);
    deferred(div().absolute().top_full().right_0().mt(px(6.0)).child(panel))
        .with_priority(1100)
        .into_any_element()
}

/// Render the complete install wizard for its current phase.
pub fn install_dialog(
    install: &InstallState,
    locale: dsh_ui_prelude::Locale,
    viewport: (f32, f32),
    spec_focused: bool,
    guide_open: bool,
    spec_editor: Option<Entity<ComposerInput>>,
    registry_editor: Option<Entity<ComposerInput>>,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let facts = install_screen_facts(install);
    let spec_screen = matches!(install.phase, InstallPhase::Idle | InstallPhase::Checking);
    if spec_screen {
        return self::spec_screen(
            install,
            locale,
            viewport,
            spec_focused,
            guide_open,
            spec_editor,
            registry_editor,
            dispatch,
            cx,
        );
    }
    let checking = install.phase == InstallPhase::Checking;
    let heading = tr0(locale, &facts.heading_key);
    let close_label = tr0(
        locale,
        if facts.cancellable {
            "installCloseCancels"
        } else {
            "close"
        },
    );
    let mut body = div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(style::install::BODY_GAP));
    let mut footer = div().flex().items_center().justify_end().gap(px(8.0));

    if spec_screen {
        let input_color: Hsla = if install.spec.is_empty() {
            p.alias_label_tertiary.into()
        } else {
            p.alias_label_primary.into()
        };
        body = body
            .child(text(
                tr0(locale, "installDescription"),
                13.0,
                20.0,
                p.alias_label_secondary,
            ))
            .child(
                div()
                    .h(px(style::install::INPUT_HEIGHT))
                    .px(px(style::install::INPUT_PAD_X))
                    .rounded(px(radius::MD))
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color::<Hsla>(if install.input_error.is_some() {
                        p.alias_state_error_primary.into()
                    } else {
                        p.alias_border_l2.into()
                    })
                    .text_size(px(style::install::INPUT_FONT))
                    .line_height(px(style::install::INPUT_HEIGHT - 1.0))
                    .text_color(input_color)
                    .child(
                        spec_editor
                            .map(IntoElement::into_any_element)
                            .unwrap_or_else(|| {
                                (if install.spec.is_empty() {
                                    tr0(locale, "installSpecPlaceholder")
                                } else {
                                    install.spec.clone()
                                })
                                .into_any_element()
                            }),
                    ),
            );
        if let Some(error) = &install.input_error {
            let sentence = input_problem_sentence(
                &error.problem,
                &error.reason,
                error.registries.as_deref(),
                install
                    .registries
                    .as_ref()
                    .and_then(|r| r.resolved.as_deref()),
                &|key, params| tr(locale, key, params),
            );
            body = body.child(text(sentence, 12.0, 18.0, p.alias_state_error_primary));
        }
        if install.mirror_recovery {
            body = body.child(text(
                tr0(locale, "installGithubFailedDescription"),
                12.0,
                18.0,
                p.alias_state_warn_label,
            ));
        }
        let mut options = div().flex().items_center().gap(px(10.0));
        let guide_dispatch = dispatch.clone();
        let guide_label = tr0(
            locale,
            if guide_open {
                "installGuideHide"
            } else {
                "installGuideToggle"
            },
        );
        options = options.child(button(
            "install-guide-toggle",
            guide_label,
            false,
            true,
            PageGesture::InstallGuideToggle,
            guide_dispatch,
            cx,
        ));
        options = options.child(button(
            "install-registry-toggle",
            tr(locale, "registryToggle", &[]),
            false,
            !checking,
            PageGesture::Manager(ManagerAction::ToggleRegistry),
            dispatch.clone(),
            cx,
        ));
        body = body.child(options);
        if guide_open {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .rounded(px(radius::MD))
                    .bg(p.alias_bg_layer_2)
                    .p(px(8.0))
                    .child(guide_example(
                        "git",
                        "installGuideGitTitle",
                        "installGuideGitExample",
                        "installGuideGitHint",
                        locale,
                        checking,
                        dispatch.clone(),
                        cx,
                    ))
                    .child(guide_example(
                        "path",
                        "installGuidePathTitle",
                        "installGuidePathExample",
                        "installGuidePathHint",
                        locale,
                        checking,
                        dispatch.clone(),
                        cx,
                    ))
                    .child(guide_example(
                        "id",
                        "installGuideIdTitle",
                        "installGuideIdExample",
                        "installGuideIdHint",
                        locale,
                        checking,
                        dispatch.clone(),
                        cx,
                    ))
                    .child(text(
                        tr0(locale, "installGuideSafety"),
                        12.0,
                        18.0,
                        p.alias_label_tertiary,
                    )),
            );
        }
        if install.registry_open && install.phase == InstallPhase::Idle {
            let mut panel = div()
                .flex()
                .flex_col()
                .gap(px(style::install::REGISTRY_OPTION_GAP))
                .rounded(px(radius::MD))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
                .bg(p.alias_bg_layer_1)
                .p(px(style::install::REGISTRY_PAD));
            for registry in offered_registries(install.registries.as_ref()) {
                let checked = matches!(&install.registry, RegistryChoice::Offered(current) if current == &registry);
                let label = crate::units::u153b::presentation::registry_text(
                    registry.as_deref(),
                    install
                        .registries
                        .as_ref()
                        .and_then(|r| r.resolved.as_deref()),
                    &|key, params| tr(locale, key, params),
                )
                .0;
                panel = panel.child(button(
                    SharedString::from(format!(
                        "install-registry-{}",
                        registry.clone().unwrap_or_default()
                    )),
                    format!("{} {}", if checked { "●" } else { "○" }, label),
                    false,
                    true,
                    PageGesture::Manager(ManagerAction::ChooseRegistry(RegistryChoice::Offered(
                        registry.clone(),
                    ))),
                    dispatch.clone(),
                    cx,
                ));
            }
            if let Some(editor) = registry_editor {
                panel = panel.child(
                    div()
                        .h(px(32.0))
                        .px(px(8.0))
                        .rounded(px(radius::SM))
                        .border(dsh_ui_prelude::components::hairline())
                        .border_color::<Hsla>(if install.registry_error {
                            p.alias_state_error_primary.into()
                        } else {
                            p.alias_border_l2.into()
                        })
                        .child(editor),
                );
            } else {
                panel = panel.child(text(
                    format!(
                        "{} — {}",
                        tr0(locale, "registryCustom"),
                        tr0(locale, "registryCustomHint")
                    ),
                    12.0,
                    18.0,
                    p.alias_label_secondary,
                ));
            }
            if install.registry_error {
                panel = panel.child(text(
                    tr0(locale, "registryCustomInvalid"),
                    12.0,
                    18.0,
                    p.alias_state_error_primary,
                ));
            }
            body = body.child(panel);
        }
        footer = footer
            .child(button(
                "install-cancel-spec",
                tr0(locale, "cancel"),
                false,
                true,
                PageGesture::Manager(ManagerAction::CloseInstall),
                dispatch.clone(),
                cx,
            ))
            .child(button(
                "install-run",
                tr0(
                    locale,
                    if checking {
                        "installChecking"
                    } else {
                        "install"
                    },
                ),
                true,
                !checking && !install.spec.trim().is_empty(),
                PageGesture::Manager(ManagerAction::RunInstall),
                dispatch.clone(),
                cx,
            ));
    } else {
        if let Some(card) = subject_card(install, locale, cx) {
            body = body.child(card);
        }
        if install.phase == InstallPhase::Failed {
            body = body.child(text(
                failure_text(install.failure.as_ref(), install, &|key, params| {
                    tr(locale, key, params)
                }),
                13.0,
                20.0,
                p.alias_state_error_primary,
            ));
        }
        if let Some(attempt) = install_attempt_line(install, &|key, params| tr(locale, key, params))
        {
            body = body.child(text(attempt, 12.0, 18.0, p.alias_label_tertiary));
        }
        if install.phase == InstallPhase::Unknown {
            body = body.child(text(
                tr0(locale, "installUnknownDescription"),
                13.0,
                20.0,
                p.alias_label_secondary,
            ));
        }
        if install.phase == InstallPhase::Done && install.restart_required {
            body = body.child(text(
                tr0(locale, "installDoneRestart"),
                13.0,
                20.0,
                p.alias_state_warn_label,
            ));
        }
        if facts.approvable {
            let builds = install
                .failure
                .as_ref()
                .map_or(&[][..], |f| f.pending_builds.as_slice());
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .rounded(px(radius::MD))
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_state_warn_label)
                    .p(px(12.0))
                    .child(text(
                        tr0(locale, "installApprovalTitle"),
                        14.0,
                        20.0,
                        p.alias_label_primary,
                    ))
                    .child(text(
                        tr0(locale, "installApprovalDescription"),
                        13.0,
                        20.0,
                        p.alias_label_secondary,
                    ))
                    .child(
                        div()
                            .font_family("monospace")
                            .children(builds.iter().map(|name| div().child(name.clone()))),
                    )
                    .child(text(
                        tr0(locale, "installApprovalConsequence"),
                        12.0,
                        18.0,
                        p.alias_label_tertiary,
                    ))
                    .child(text(
                        tr0(locale, "installApprovalCaution"),
                        12.0,
                        18.0,
                        p.alias_state_warn_label,
                    )),
            );
            footer = footer.child(button(
                "install-approve-builds",
                tr0(locale, "installApproveAndRetry"),
                true,
                true,
                PageGesture::Manager(ManagerAction::ApproveBuildsAndRetry),
                dispatch.clone(),
                cx,
            ));
        }
        if install.details_open {
            let total = install.runs.len().max(1);
            let mut details = div().flex().flex_col().gap(px(8.0));
            if let Some(first) = install.runs.first() {
                details = details.child(text(
                    tr(locale, "installLocation", &[("dir", &first.cwd)]),
                    12.0,
                    18.0,
                    p.alias_label_tertiary,
                ));
            } else if facts.settled_details {
                details = details.child(text(
                    tr0(locale, "installDetailsNoOutput"),
                    12.0,
                    18.0,
                    p.alias_label_tertiary,
                ));
            }
            for (index, run) in install.runs.iter().enumerate() {
                details = details.child(terminal(run, index + 1, total, locale, cx));
            }
            if let Some(path) = &install.log_path {
                details = details.child(text(
                    tr(locale, "installLogPath", &[("path", path)]),
                    12.0,
                    18.0,
                    p.alias_label_tertiary,
                ));
            }
            body = body.child(details);
        }
        footer = footer.child(button(
            "install-details-toggle",
            tr0(
                locale,
                if install.details_open {
                    "installDetailsHide"
                } else {
                    "installDetailsShow"
                },
            ),
            false,
            true,
            PageGesture::Manager(ManagerAction::ToggleInstallDetails),
            dispatch.clone(),
            cx,
        ));
        if facts.pending {
            footer = footer.child(button(
                "install-cancel-run",
                tr0(
                    locale,
                    if install.phase == InstallPhase::Cancelling {
                        "installCancelling"
                    } else {
                        "installCancel"
                    },
                ),
                false,
                facts.cancellable,
                PageGesture::Manager(ManagerAction::CancelInstall),
                dispatch.clone(),
                cx,
            ));
        }
        if install.phase == InstallPhase::Failed && !facts.approvable {
            if facts.changeable_registry {
                footer = footer.child(button(
                    "install-change-registry",
                    tr0(locale, "installChangeRegistry"),
                    false,
                    true,
                    PageGesture::Manager(ManagerAction::ChangeRegistry),
                    dispatch.clone(),
                    cx,
                ));
            }
            footer = footer.child(button(
                "install-retry",
                tr0(locale, "installRetry"),
                true,
                true,
                PageGesture::Manager(ManagerAction::RunInstall),
                dispatch.clone(),
                cx,
            ));
        }
        if install.phase == InstallPhase::Done {
            if install.installed.is_some()
                && install
                    .subject
                    .as_ref()
                    .is_some_and(|subject| subject.selection.is_none())
            {
                footer = footer.child(button(
                    "install-enable-now",
                    tr0(locale, "installEnableNow"),
                    true,
                    !install.enabling,
                    PageGesture::Manager(ManagerAction::EnableInstalled),
                    dispatch.clone(),
                    cx,
                ));
            } else {
                footer = footer.child(button(
                    "install-close-done",
                    tr0(locale, "installClose"),
                    true,
                    true,
                    PageGesture::Manager(ManagerAction::CloseInstall),
                    dispatch.clone(),
                    cx,
                ));
            }
        }
    }

    modal_shell(
        "plugin-install-dialog",
        ModalShell {
            title: heading,
            description: None,
            close_label,
            dismissible: true,
            headless: false,
            width: style::install::DIALOG_WIDTH,
            viewport,
        },
        Some(body),
        Some(footer),
        PageGesture::Manager(ManagerAction::CloseInstall),
        dispatch,
        cx,
    )
}
