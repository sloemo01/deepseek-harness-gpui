//! Leptos browser presentation for the exact oracle agent-preset surfaces.

use leptos::portal::Portal;
use leptos::prelude::*;

use crate::browser_model::{
    BrowserAgentPresetDocument, BrowserAgentPresetRow, guide_keys, guide_plain_text,
    is_built_in_preset, message, preset_display_text, section_rows, selectable_menu_rows,
};

pub const AGENT_PRESET_BROWSER_CSS: &str = include_str!("browser.css");

fn browse_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4.9375 5.90295H11.0625" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M4.9375 9.02991H8.27841" stroke="currentColor"></path><path d="M12.5 1.32617C13.3039 1.32617 14 1.95171 14 2.77637V13.2246C13.9996 14.0489 13.3036 14.6738 12.5 14.6738H3.5C2.69637 14.6738 2.00042 14.0489 2 13.2246V2.77637C2 1.95171 2.69613 1.32617 3.5 1.32617H12.5ZM3.5 2.32617C3.1993 2.32617 3 2.55186 3 2.77637V13.2246C3.00044 13.4489 3.19963 13.6738 3.5 13.6738H12.5C12.8004 13.6738 12.9996 13.4489 13 13.2246V2.77637C13 2.55186 12.8007 2.32617 12.5 2.32617H3.5Z" fill="currentColor"></path></svg> }
}

fn plus_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8 2V14"></path><path vector-effect="non-scaling-stroke" d="M2 8H14"></path></svg> }
}

fn close_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4 4L12 12M12 4L4 12"></path></svg> }
}

pub fn agent_preset_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path d="M6.51867 12.3282C7.29816 12.6011 8.16475 12.6514 9.02269 12.4216C9.57879 12.2726 10.0784 12.0185 10.5087 11.6888C10.7819 12.0555 11.1606 12.3304 11.5913 12.4805C10.9688 13.029 10.2149 13.4478 9.35911 13.6771C8.13946 14.0038 6.90632 13.8971 5.82126 13.4533C6.15821 13.1562 6.4021 12.7652 6.51867 12.3282ZM9.17629 2.89409C11.1101 3.34433 12.739 4.81872 13.2889 6.87043C13.4219 7.3665 13.4811 7.8649 13.4774 8.35466C13.0924 8.13213 12.6422 8.01837 12.1741 8.05276L12.1711 8.05257C12.1539 7.77199 12.109 7.48889 12.0334 7.20684C11.6363 5.72533 10.5048 4.6372 9.13549 4.22844C9.25559 3.87667 9.29214 3.49087 9.22309 3.09892C9.2108 3.02922 9.19451 2.96108 9.17629 2.89409ZM4.7311 3.89107L4.78302 4.11879C4.87648 4.4488 5.04146 4.74263 5.25579 4.98896C3.98078 6.01355 3.35848 7.72904 3.8089 9.41059C3.81828 9.44559 3.82866 9.48025 3.83885 9.51479C3.38217 9.61268 2.98548 9.84137 2.68107 10.1556C2.63414 10.022 2.5897 9.88632 2.55244 9.74726C1.93301 7.43489 2.86717 5.07173 4.71504 3.76697L4.7311 3.89107Z" fill="currentColor"></path><path vector-effect="non-scaling-stroke" d="M7.99136 5.28105C8.87501 5.28105 9.59136 4.56471 9.59136 3.68105C9.59136 2.7974 8.87501 2.08105 7.99136 2.08105C7.1077 2.08105 6.39136 2.7974 6.39136 3.68105C6.39136 4.56471 7.1077 5.28105 7.99136 5.28105Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M3.94009 12.9417C4.82374 12.9417 5.54009 12.2254 5.54009 11.3417C5.54009 10.458 4.82374 9.7417 3.94009 9.7417C3.05643 9.7417 2.34009 10.458 2.34009 11.3417C2.34009 12.2254 3.05643 12.9417 3.94009 12.9417Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.0851 12.9417C12.9688 12.9417 13.6851 12.2254 13.6851 11.3417C13.6851 10.458 12.9688 9.7417 12.0851 9.7417C11.2015 9.7417 10.4851 10.458 10.4851 11.3417C10.4851 12.2254 11.2015 12.9417 12.0851 12.9417Z" stroke="currentColor"></path></svg> }
}

fn chevron_down_icon(size: u32) -> impl IntoView {
    view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M4 6L8 10L12 6"></path></svg> }
}

#[component]
pub fn AgentPresetBrowserStyles() -> impl IntoView {
    view! { <style>{AGENT_PRESET_BROWSER_CSS}</style> }
}

#[component]
fn AgentPresetCard(
    row: BrowserAgentPresetRow,
    locale: Signal<String>,
    saving: Signal<bool>,
    read_only: Signal<bool>,
    on_make_default: Callback<String>,
    on_view: Callback<String>,
    guide: RwSignal<Option<(String, String)>>,
) -> impl IntoView {
    let id = row.id.clone();
    let system = is_built_in_preset(&row);
    let active_locale = locale.get_untracked();
    let text = preset_display_text(&row, &active_locale);
    let broken = row.broken.clone();
    let selection_action = if broken.is_some() {
        message(&active_locale, "brokenBadge")
    } else {
        message(
            &active_locale,
            if row.is_default {
                "inUse"
            } else {
                "setDefault"
            },
        )
    };
    let aria = format!("{selection_action}: {}", text.name);
    let card_class = format!(
        "dsh-ap-card{}{}",
        if broken.is_some() {
            " dsh-ap-card-broken"
        } else {
            ""
        },
        if row.is_default {
            " dsh-ap-card-active"
        } else {
            ""
        }
    );
    let tag_text = message(
        &active_locale,
        if row.is_default {
            "inUse"
        } else if system {
            "builtInGroup"
        } else {
            "customGroup"
        },
    );
    let tag_class = if row.is_default {
        "dsh-ap-tag dsh-ap-tag-solid"
    } else {
        "dsh-ap-tag dsh-ap-tag-outline"
    };
    let description = text
        .description
        .clone()
        .unwrap_or_else(|| message(&active_locale, "noDescription"));
    let guide_keys = guide_keys(&row.id, system);
    let click_default = {
        let id = id.clone();
        let broken = broken.clone();
        move |_| {
            if broken.is_none() {
                on_make_default.run(id.clone());
            }
        }
    };
    let click_view = {
        let id = id.clone();
        move |_| on_view.run(id.clone())
    };
    let broken_for_disabled = broken.clone();
    view! {
        <li data-agent-preset-id=id.clone() class=card_class>
            <button type="button" class="dsh-ap-card-main" aria-pressed=row.is_default.to_string() disabled=move || row.is_default || read_only.get() || (broken_for_disabled.is_none() && saving.get()) aria-disabled=broken.is_some().to_string() aria-label=aria title=selection_action on:click=click_default>
                <span class="dsh-ap-card-head">
                    <span class="dsh-ap-card-identity">
                        <span class="dsh-ap-card-name" title=text.name.clone()>{text.name.clone()}</span>
                        {broken.clone().map(|reason| view! { <span class="dsh-ap-broken-badge">{move || message(&locale.get(), "brokenBadge")}<span class="dsh-ap-broken-tip" aria-hidden="true">{reason}</span></span> })}
                        <span class=tag_class>{tag_text}</span>
                    </span>
                    <code class="dsh-ap-card-id" title=id.clone()>{id.clone()}</code>
                </span>
                <span class="dsh-ap-card-desc" title="">{description}</span>
                {row.broken.clone().map(|reason| view! { <span class="dsh-ap-card-broken-reason" role="alert">{reason}</span> })}
            </button>
            <div class="dsh-ap-card-foot">
                {guide_keys.map(|_| view! {
                    <div class="dsh-ap-card-help">
                        <button type="button" class="dsh-ap-help-button" aria-label=format!("{}: {}", message(&locale.get_untracked(), "modeExplanation"), text.name.clone()) on:click={let preset=id.clone(); move |_| guide.set(Some((preset.clone(), "explanation".to_owned())))}>{move || message(&locale.get(), "modeExplanation")}</button>
                        <button type="button" class="dsh-ap-help-button" aria-label=format!("{}: {}", message(&locale.get_untracked(), "howToUse"), text.name.clone()) on:click={let preset=id.clone(); move |_| guide.set(Some((preset.clone(), "usage".to_owned())))}>{move || message(&locale.get(), "howToUse")}</button>
                    </div>
                })}
                <button type="button" class="dsh-ap-icon-button" disabled=move || read_only.get() data-tip=move || message(&locale.get(), "view") aria-label=format!("{}: {}", message(&locale.get_untracked(), "view"), text.name.clone()) on:click=click_view>{browse_icon(16)}</button>
            </div>
        </li>
    }
}

#[component]
fn AgentPresetGuideDialog(
    preset: String,
    initial_page: String,
    locale: Signal<String>,
    on_close: Callback<()>,
) -> impl IntoView {
    let page = RwSignal::new(initial_page);
    let keys = guide_keys(&preset, true);
    let title = keys
        .map(|keys| message(&locale.get_untracked(), keys.0))
        .unwrap_or_else(|| preset.clone());
    let intro = RwSignal::new(
        keys.map(|keys| message(&locale.get_untracked(), keys.1))
            .unwrap_or_default(),
    );
    let explanation_selected = move || page.get() != "usage";
    view! {
        <Portal>
            <div class="dsh-ap-dialog-scrim" role="presentation" on:click=move |_| on_close.run(())>
                <section class="dsh-ap-dialog dsh-ap-guide-dialog" role="dialog" aria-modal="true" aria-label=title.clone() on:click=move |event| event.stop_propagation()>
                    <div class="dsh-ap-guide-layout" role="presentation">
                        <div class="dsh-ap-guide-header">
                            <div class="dsh-ap-guide-title-row"><h2 class="dsh-ap-guide-title">{title.clone()}</h2><button type="button" class="dsh-ap-dialog-close" aria-label=move || message(&locale.get(), "close") on:click=move |_| on_close.run(())>{close_icon(18)}</button></div>
                            <p class="dsh-ap-guide-intro">{move || intro.get()}</p>
                        </div>
                        <div class="dsh-ap-guide-tabs" role="tablist" aria-label=move || message(&locale.get(), "guideSections")>
                            <button type="button" role="tab" class=move || if explanation_selected() { "dsh-ap-guide-tab dsh-ap-guide-tab-active" } else { "dsh-ap-guide-tab" } aria-selected=move || explanation_selected().to_string() on:click=move |_| page.set("explanation".into())>{move || message(&locale.get(), "modeExplanation")}</button>
                            <button type="button" role="tab" class=move || if page.get() == "usage" { "dsh-ap-guide-tab dsh-ap-guide-tab-active" } else { "dsh-ap-guide-tab" } aria-selected=move || (page.get() == "usage").to_string() on:click=move |_| page.set("usage".into())>{move || message(&locale.get(), "howToUse")}</button>
                        </div>
                        <div class="dsh-ap-guide-panel" role="tabpanel" tabindex="0" data-guide-page=move || page.get()>
                            {move || {
                                let key = if page.get() == "usage" { keys.map(|keys| keys.3) } else { keys.map(|keys| keys.2) };
                                key.map(|key| guide_plain_text(&message(&locale.get(), key))).unwrap_or_default()
                            }}
                        </div>
                    </div>
                </section>
            </div>
        </Portal>
    }
}

#[component]
pub fn AgentPresetSettingsCards(
    rows: Signal<Vec<BrowserAgentPresetRow>>,
    developer_tools: Signal<bool>,
    saving: Signal<bool>,
    error: Signal<Option<String>>,
    locale: Signal<String>,
    viewed_document: Signal<Option<BrowserAgentPresetDocument>>,
    on_load: Callback<()>,
    on_make_default: Callback<String>,
    on_view: Callback<String>,
    on_close_view: Callback<()>,
    #[prop(optional)] on_start_creator: Option<Callback<()>>,
    #[prop(optional)] on_close_settings: Option<Callback<()>>,
    #[prop(optional)] read_only: Option<Signal<bool>>,
) -> impl IntoView {
    let read_only = Signal::derive(move || read_only.is_some_and(|signal| signal.get()));
    Effect::new(move |_| on_load.run(()));
    let guide = RwSignal::new(None::<(String, String)>);
    let close_view = move |_| on_close_view.run(());
    view! {
        <section class="dsh-ap-section" data-settings-section-view="agent-presets">
            <div class="dsh-ap-section-header">
                <h2 class="dsh-ap-title">{move || message(&locale.get(), "nav")}</h2>
                <p class="dsh-ap-intro">{move || message(&locale.get(), "sectionIntro")}</p>
            </div>
            {move || error.get().map(|text| view! { <p class="dsh-ap-error" role="alert">{text}</p> })}
            {move || {
                let all_rows = rows.get();
                let tools = developer_tools.get();
                let (built_in, custom) = section_rows(&all_rows, tools);
                let creator = on_start_creator.filter(|_| !read_only.get() && all_rows.iter().any(|row| row.id == "cordis" && row.broken.is_none()));
                vec![(true, built_in, None), (false, custom, creator)].into_iter().map(|(system, group_rows, creator)| {
                    if group_rows.is_empty() && creator.is_none() {
                        return view! {}.into_any();
                    }
                    view! {
                        <section class="dsh-ap-group">
                            <h3 class="dsh-ap-group-head">{move || message(&locale.get(), if system { "builtInGroup" } else { "customGroup" })}</h3>
                            {(!group_rows.is_empty()).then(|| view! {
                                <ul class="dsh-ap-cards">
                                    {group_rows.into_iter().map(|row| view! { <AgentPresetCard row=row locale=locale saving=saving read_only=read_only on_make_default=on_make_default on_view=on_view guide=guide/> }).collect_view()}
                                </ul>
                            })}
                            {creator.map(|start| view! {
                                <button type="button" class="dsh-ap-creator-button" disabled=move || saving.get() on:click=move |_| { start.run(()); if let Some(close) = on_close_settings { close.run(()); }}>
                                    {plus_icon(14)}<span>{move || message(&locale.get(), "creatorDraft")}</span>
                                </button>
                            })}
                        </section>
                    }.into_any()
                }).collect_view()
            }}
            {move || guide.get().map(|(preset, initial)| view! { <AgentPresetGuideDialog preset=preset initial_page=initial locale=locale on_close=Callback::new(move |_| guide.set(None))/> })}
            {move || viewed_document.get().map(|document| {
                let title = rows.get().iter().find(|row| row.id == document.agent_preset).map(|row| preset_display_text(row, &locale.get()).name).or(document.name.clone()).unwrap_or_else(|| document.agent_preset.clone());
                view! {
                    <Portal><div class="dsh-ap-dialog-scrim" role="presentation" on:click=close_view>
                        <section class="dsh-ap-dialog" role="dialog" aria-modal="true" aria-label=format!("{} · {}", message(&locale.get(), "view"), title) on:click=move |event| event.stop_propagation()>
                            <header class="dsh-ap-dialog-header"><h2>{format!("{} · {}", message(&locale.get(), "view"), title)}</h2><button type="button" class="dsh-ap-dialog-close" aria-label=move || message(&locale.get(), "close") on:click=close_view>{close_icon(16)}</button></header>
                            <pre class="dsh-ap-viewer-code">{document.content.clone()}</pre>
                            <footer class="dsh-ap-viewer-footer"><button type="button" autofocus on:click=close_view>{move || message(&locale.get(), "close")}</button></footer>
                        </section>
                    </div></Portal>
                }
            })}
        </section>
    }
}

#[component]
pub fn AgentPresetMenuItems(
    rows: Signal<Vec<BrowserAgentPresetRow>>,
    current: Signal<String>,
    developer_tools: Signal<bool>,
    locale: Signal<String>,
    on_select: Callback<String>,
) -> impl IntoView {
    view! {
        <>
            {move || selectable_menu_rows(&rows.get(), developer_tools.get()).into_iter().map(|row| {
                let id = row.id.clone();
                let text = preset_display_text(&row, &locale.get());
                let description = text.description.clone().unwrap_or_else(|| message(&locale.get(), "noDescription"));
                let click = { let id = id.clone(); move |_| on_select.run(id.clone()) };
                view! {
                    <button type="button" role="menuitem" data-selected=(current.get() == id).then_some("true") on:click=click>
                        <span class="dsh-ap-menu-item"><span class="dsh-ap-menu-item-name">{text.name}</span><span class="dsh-ap-menu-item-desc">{description}</span></span>
                    </button>
                }
            }).collect_view()}
        </>
    }
}

#[component]
pub fn AgentPresetSeatButton(
    rows: Signal<Vec<BrowserAgentPresetRow>>,
    current: Signal<String>,
    developer_tools: Signal<bool>,
    locale: Signal<String>,
    busy: Signal<bool>,
    expanded: Signal<bool>,
    on_toggle: Callback<()>,
) -> impl IntoView {
    view! {
        <button type="button" class="dsh-ap-seat" aria-haspopup="menu" aria-expanded=move || expanded.get().to_string() title=move || message(&locale.get(), "seatHint") disabled=move || busy.get() || selectable_menu_rows(&rows.get(), developer_tools.get()).is_empty() on:click=move |_| on_toggle.run(())>
            <span class="dsh-ap-seat-icon">{agent_preset_icon(16)}</span>
            <span class="dsh-ap-seat-label">{move || {
                let current = current.get();
                rows.get().iter().find(|row| row.id == current).map(|row| preset_display_text(row, &locale.get()).name).unwrap_or(current)
            }}</span>
            <span class="dsh-ap-chevron">{chevron_down_icon(14)}</span>
        </button>
    }
}

#[component]
pub fn CreatePluginMenuItem(
    rows: Signal<Vec<BrowserAgentPresetRow>>,
    loading: Signal<bool>,
    unavailable: Signal<bool>,
    locale: Signal<String>,
    on_select: Callback<()>,
) -> impl IntoView {
    let enabled = move || {
        !loading.get()
            && !unavailable.get()
            && rows
                .get()
                .iter()
                .any(|row| row.id == "cordis" && row.broken.is_none())
    };
    view! {
        <button type="button" role="menuitem" disabled=move || !enabled() on:click=move |_| on_select.run(())>
            <span class="dsh-ap-seat-icon">{agent_preset_icon(14)}</span>
            <span class="dsh-ap-create-copy">
                <span>{move || message(&locale.get(), "createPlugin")}</span>
                <span class="dsh-ap-create-description" title=move || {
                    let locale = locale.get();
                    if loading.get() { message(&locale, "createPluginChecking") }
                    else if unavailable.get() { message(&locale, "createPluginUnavailable") }
                    else if !rows.get().iter().any(|row| row.id == "cordis") { message(&locale, "createPluginMissing") }
                    else { message(&locale, "createPluginDescription") }
                }>{move || {
                    let locale = locale.get();
                    if loading.get() { message(&locale, "createPluginChecking") }
                    else if unavailable.get() { message(&locale, "createPluginUnavailable") }
                    else if !rows.get().iter().any(|row| row.id == "cordis") { message(&locale, "createPluginMissing") }
                    else { message(&locale, "createPluginDescription") }
                }}</span>
            </span>
        </button>
    }
}
