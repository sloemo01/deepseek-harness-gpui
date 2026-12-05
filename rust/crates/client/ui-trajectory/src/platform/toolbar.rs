//! Browser port of `TrajectoryToolbar.tsx`: timeline mode toggle, fold
//! controls, and the live ledger search field.

use leptos::prelude::*;

use crate::units::u132a::Translator;

/// Sticky trajectory toolbar. State ownership mirrors the oracle: the view
/// owns every value and receives change callbacks.
#[component]
pub fn TrajectoryToolbar(
    t: Translator,
    #[prop(into)] actual_duration: Signal<bool>,
    on_actual_duration_change: Callback<bool>,
    #[prop(into)] actual_time: Signal<bool>,
    on_actual_time_change: Callback<bool>,
    #[prop(into)] all_turns_collapsed: Signal<bool>,
    on_toggle_all_turns: Callback<()>,
    #[prop(into)] all_assistants_collapsed: Signal<bool>,
    on_toggle_all_assistants: Callback<()>,
    #[prop(into)] all_sub_calls_collapsed: Signal<bool>,
    on_toggle_all_sub_calls: Callback<()>,
    #[prop(into)] search_query: Signal<String>,
    on_search_query_change: Callback<String>,
) -> impl IntoView {
    view! {
        <div class="tjtb-root" role="toolbar" aria-label=move || t.t("toolbar.aria", &[])>
            <div class="tjtb-inner">
                <div class="tjtb-actions">
                    <button
                        type="button"
                        class="tjtb-toggle"
                        aria-label=move || t.t("toolbar.useActualDuration", &[])
                        aria-pressed=move || actual_duration.get().to_string()
                        title=move || if actual_duration.get() {
                            t.t("toolbar.useEqualWidth", &[])
                        } else {
                            t.t("toolbar.useActualDuration", &[])
                        }
                        on:click=move |_| on_actual_duration_change.run(!actual_duration.get_untracked())
                    >
                        <svg
                            class="tjtb-toggleIcon"
                            viewBox="0 0 16 16"
                            fill="none"
                            aria-hidden="true"
                        >
                            <circle cx="8" cy="8" r="5.25"></circle>
                            <path d="M8 4.75V8l2.25 1.5"></path>
                        </svg>
                        {move || t.t("toolbar.duration", &[])}
                    </button>
                    <button
                        type="button"
                        class="tjtb-control"
                        role="switch"
                        aria-checked=move || actual_time.get().to_string()
                        hidden
                        on:click=move |_| on_actual_time_change.run(!actual_time.get_untracked())
                    >
                        <span>{move || t.t("toolbar.actualTime", &[])}</span>
                        <span class="tjtb-controlTrack" data-on=move || actual_time.get().then_some("true") aria-hidden="true">
                            <span class="tjtb-controlThumb"></span>
                        </span>
                    </button>
                    <button
                        type="button"
                        class="tjtb-action"
                        aria-label=move || if all_turns_collapsed.get() {
                            t.t("toolbar.expandTurns", &[])
                        } else {
                            t.t("toolbar.collapseTurns", &[])
                        }
                        aria-pressed=move || all_turns_collapsed.get().to_string()
                        title=move || if all_turns_collapsed.get() {
                            t.t("toolbar.expandTurns", &[])
                        } else {
                            t.t("toolbar.collapseTurns", &[])
                        }
                        on:click=move |_| on_toggle_all_turns.run(())
                    >
                        <span class="tjtb-actionIcon" aria-hidden="true">
                            {move || if all_turns_collapsed.get() { "⊞" } else { "⊟" }}
                        </span>
                        {move || t.t("toolbar.turns", &[])}
                    </button>
                    <button
                        type="button"
                        class="tjtb-action"
                        aria-label=move || if all_assistants_collapsed.get() {
                            t.t("toolbar.expandCalls", &[])
                        } else {
                            t.t("toolbar.collapseCalls", &[])
                        }
                        aria-pressed=move || all_assistants_collapsed.get().to_string()
                        title=move || if all_assistants_collapsed.get() {
                            t.t("toolbar.expandCalls", &[])
                        } else {
                            t.t("toolbar.collapseCalls", &[])
                        }
                        on:click=move |_| on_toggle_all_assistants.run(())
                    >
                        <span class="tjtb-actionIcon" aria-hidden="true">
                            {move || if all_assistants_collapsed.get() { "⊞" } else { "⊟" }}
                        </span>
                        {move || t.t("toolbar.calls", &[])}
                    </button>
                    <button
                        type="button"
                        class="tjtb-action"
                        aria-label=move || if all_sub_calls_collapsed.get() {
                            t.t("toolbar.expandSubCalls", &[])
                        } else {
                            t.t("toolbar.collapseSubCalls", &[])
                        }
                        aria-pressed=move || all_sub_calls_collapsed.get().to_string()
                        title=move || if all_sub_calls_collapsed.get() {
                            t.t("toolbar.expandSubCalls", &[])
                        } else {
                            t.t("toolbar.collapseSubCalls", &[])
                        }
                        on:click=move |_| on_toggle_all_sub_calls.run(())
                    >
                        <span class="tjtb-actionIcon" aria-hidden="true">
                            {move || if all_sub_calls_collapsed.get() { "⊞" } else { "⊟" }}
                        </span>
                        {move || t.t("toolbar.subCalls", &[])}
                    </button>
                </div>
                <div class="tjtb-search">
                    <span class="tjtb-searchIcon" aria-hidden="true">
                        <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6.58727 11.8586C9.55061 11.8586 11.9529 9.45637 11.9529 6.49304C11.9529 3.5297 9.55061 1.12744 6.58727 1.12744C3.62394 1.12744 1.22168 3.5297 1.22168 6.49304C1.22168 9.45637 3.62394 11.8586 6.58727 11.8586Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M10.2991 10.3933L14.7783 14.8725" stroke="currentColor"></path></svg>
                    </span>
                    <input
                        type="search"
                        class="tjtb-searchInput"
                        aria-label=move || t.t("toolbar.search", &[])
                        placeholder=move || t.t("toolbar.searchPlaceholder", &[])
                        prop:value=search_query
                        on:input=move |event| {
                            use wasm_bindgen::JsCast;
                            if let Some(input) = event
                                .target()
                                .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
                            {
                                on_search_query_change.run(input.value());
                            }
                        }
                    />
                </div>
            </div>
        </div>
    }
}
