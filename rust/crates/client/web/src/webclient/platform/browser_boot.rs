//! Browser boot-data reader owned by the web platform.

use super::BrowserApp;
use crate::webclient::boot::{BOOT_CONFIG_ELEMENT_ID, BootConfig, BootConfigError};

fn js_error(operation: &str, error: wasm_bindgen::JsValue) -> BootConfigError {
    BootConfigError(format!("web boot: {operation} failed: {error:?}")).into()
}

/// Read the served document's boot data and construct the application routing
/// state consumed by the WASM composition host. An absent data element selects
/// the document-relative defaults; a present malformed element fails loudly.
pub fn read_browser_app() -> Result<BrowserApp, BootConfigError> {
    let window = web_sys::window()
        .ok_or_else(|| BootConfigError("web boot: browser window is unavailable".into()))?;
    let document = window
        .document()
        .ok_or_else(|| BootConfigError("web boot: browser document is unavailable".into()))?;
    let config = match document.get_element_by_id(BOOT_CONFIG_ELEMENT_ID) {
        Some(element) => {
            let node: &web_sys::Node = element.as_ref();
            crate::webclient::boot::parse_boot_config_text(
                &node.text_content().unwrap_or_default(),
            )?
        }
        None => BootConfig::default(),
    };
    let location = window
        .location()
        .href()
        .map_err(|error| js_error("location.href", error))?;
    let document_node: &web_sys::Node = document.as_ref();
    let document_base = document_node
        .base_uri()
        .map_err(|error| js_error("document.baseURI", error))?
        .unwrap_or_else(|| location.clone());
    BrowserApp::with_location(&document_base, &location, &config)
}
