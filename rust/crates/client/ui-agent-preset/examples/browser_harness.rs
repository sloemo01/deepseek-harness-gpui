#[cfg(target_arch = "wasm32")]
use dsh_client_ui_agent_preset::browser::{
    AgentPresetBrowserStyles, AgentPresetMenuItems, AgentPresetSeatButton, AgentPresetSettingsCards,
};
#[cfg(target_arch = "wasm32")]
use dsh_client_ui_agent_preset::browser_model::BrowserAgentPresetRow;
#[cfg(target_arch = "wasm32")]
use leptos::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

#[cfg(target_arch = "wasm32")]
fn fixture_rows() -> Vec<BrowserAgentPresetRow> {
    ["standard", "ptc", "minimal", "cordis"]
        .into_iter()
        .map(|id| BrowserAgentPresetRow {
            id: id.into(),
            is_default: id == "standard",
            ..BrowserAgentPresetRow::default()
        })
        .collect()
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    let rows = RwSignal::new(fixture_rows());
    let current = RwSignal::new("standard".to_owned());
    let menu_open = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let locale = RwSignal::new("en".to_owned());
    let document = RwSignal::new(None);
    let root = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("root"))
        .expect("missing #root");
    leptos::mount::mount_to(root.unchecked_into(), move || {
        view! {
            <AgentPresetBrowserStyles/>
            <div class="harness-top">
                <AgentPresetSeatButton rows=rows.into() current=current.into() developer_tools=RwSignal::new(true).into() locale=locale.into() busy=RwSignal::new(false).into() expanded=menu_open.into() on_toggle=Callback::new(move |_| menu_open.update(|open| *open = !*open))/>
                <Show when=move || menu_open.get()>
                    <div class="harness-menu" role="menu">
                        <AgentPresetMenuItems rows=rows.into() current=current.into() developer_tools=RwSignal::new(true).into() locale=locale.into() on_select=Callback::new(move |id| { current.set(id); menu_open.set(false); })/>
                    </div>
                </Show>
            </div>
            <main class="harness-settings">
                <AgentPresetSettingsCards
                    rows=rows.into()
                    developer_tools=RwSignal::new(true).into()
                    saving=saving.into()
                    error=error.into()
                    locale=locale.into()
                    viewed_document=document.into()
                    on_load=Callback::new(|_| {})
                    on_make_default=Callback::new(|_| {})
                    on_view=Callback::new(|_| {})
                    on_close_view=Callback::new(|_| {})
                    on_start_creator=Callback::new(|_| {})
                    on_close_settings=Callback::new(|_| {})
                />
            </main>
        }
    }).forget();
}

fn main() {}
