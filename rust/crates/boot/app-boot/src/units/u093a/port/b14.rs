//! Native factories for CUA, SenseVoice and chat import (`port-b14`).
//!
//! Each row's behaviour lives in its owning crate; this module owns only the
//! composition glue the legacy module used to perform: parse the row's config,
//! hand it to the crate's Cordis plugin, and bind it as a default factory so an
//! embedding launcher can still install a narrower test double first.
//!
//! `@deepseek-ai/dsh-cua-macos` additionally needs the host's `computerUse` and
//! `systemPrompt` registrations, so it is bound through
//! [`register_cua_macos`] once that wiring exists; the default [`register`]
//! leaves it on the legacy path rather than mounting a provider that cannot
//! claim its slot.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_experimental_cua::plugin::CuaPlugin;
use dsh_experimental_cua_macos::plugin::{CuaMacosPlugin, MacCuaConfig};
/// The desktop Host adapts this same importer to its durable Session store.
pub use dsh_experimental_deepseek_chat_import::units::u071b as chat_import;
use dsh_experimental_deepseek_chat_import::plugin::{
    DeepseekChatImportPlugin, config_from_value as chat_import_config_from_value,
};
use dsh_experimental_speech_to_text_sensevoice::plugin::{
    SenseVoicePlugin, SenseVoicePluginConfig,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

/// The rows this module binds, in composition order.
pub const ROWS: [&str; 4] = [
    "@deepseek-ai/dsh-cua",
    "@deepseek-ai/dsh-cua-macos",
    "@deepseek-ai/dsh-experimental-speech-to-text-sensevoice",
    "@deepseek-ai/dsh-deepseek-chat-import",
];

/// `@deepseek-ai/dsh-cua`: the shared runtime marker, which registers nothing.
struct CuaFactory;

impl NativeFactory for CuaFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row's `apply()` is empty; evaluating `!!js` would only pay bridge and
        // worker startup cost for a discarded value.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(CuaPlugin))
    }
}

/// `@deepseek-ai/dsh-cua-macos`: the macOS provider of the shared CUA runtime.
struct CuaMacosFactory {
    /// Services the shared executor and the native launcher require.
    required: Vec<String>,
    /// Host registration seam; supplied by the composition root.
    host: Arc<dyn dsh_experimental_cua::plugin::CuaHost>,
}

impl NativeFactory for CuaMacosFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = MacCuaConfig::from_value(&config)?;
        Ok(Arc::new(CuaMacosPlugin::new(
            config,
            Arc::clone(&self.host),
        )))
    }
}

/// `@deepseek-ai/dsh-experimental-speech-to-text-sensevoice`: the local recognizer.
struct SenseVoiceFactory(Vec<String>);

impl NativeFactory for SenseVoiceFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SenseVoicePlugin::new(
            SenseVoicePluginConfig::from_value(&config)?,
        )))
    }
}

/// `@deepseek-ai/dsh-deepseek-chat-import`: the owner-only export importer.
struct ChatImportFactory(Vec<String>);

impl NativeFactory for ChatImportFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(DeepseekChatImportPlugin::new(
            chat_import_config_from_value(&config)?,
        )))
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// The rows bound without host wiring.
pub const BOUND_ROWS: [&str; 3] = [
    "@deepseek-ai/dsh-cua",
    "@deepseek-ai/dsh-experimental-speech-to-text-sensevoice",
    "@deepseek-ai/dsh-deepseek-chat-import",
];

/// Bind every row this batch can mount without host wiring. Returns the number
/// of rows bound; `@deepseek-ai/dsh-cua-macos` stays unregistered until a
/// `CuaHost` exists.
pub fn register(registry: &mut Registry) -> usize {
    registry.register_default(
        "@deepseek-ai/dsh-cua",
        Arc::new(CuaFactory) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-experimental-speech-to-text-sensevoice",
        Arc::new(SenseVoiceFactory(names(&["speechToText", "subprocess"])))
            as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-deepseek-chat-import",
        Arc::new(ChatImportFactory(names(&[
            "sessionPersistence",
            "workspaceRegistry",
        ]))) as Arc<dyn NativeFactory>,
    );
    BOUND_ROWS.len()
}

/// Bind `@deepseek-ai/dsh-cua-macos` with the host's registration seam.
pub fn register_cua_macos(
    registry: &mut Registry,
    host: Arc<dyn dsh_experimental_cua::plugin::CuaHost>,
) {
    registry.register_default(
        "@deepseek-ai/dsh-cua-macos",
        Arc::new(CuaMacosFactory {
            host,
            required: names(&[
                "computerUse",
                "tools",
                "systemPrompt",
                "subprocess",
                "agents",
            ]),
        }) as Arc<dyn NativeFactory>,
    );
}

/// Fail loudly when a row this batch claims is not actually bound.
pub fn assert_registered(registry: &Registry) -> Result<()> {
    for row in ROWS
        .iter()
        .filter(|row| **row != "@deepseek-ai/dsh-cua-macos")
    {
        if !registry.has_native(row) {
            return Err(anyhow!("port-b14 row {row} has no native factory"));
        }
    }
    Ok(())
}

/// The app-boot path dependencies this module requires. `port-b18` owns
/// `crates/boot/app-boot/Cargo.toml` and must add every entry.
pub const APP_BOOT_PATH_DEPS: [&str; 4] = [
    "dsh-experimental-cua",
    "dsh-experimental-cua-macos",
    "dsh-experimental-speech-to-text-sensevoice",
    "dsh-experimental-deepseek-chat-import",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_wired_row_is_bound_exactly_once() {
        let mut registry = Registry::default();
        register(&mut registry);
        assert_registered(&registry).expect("all three host-independent rows are bound");
        assert_eq!(registry.native_factory_count(), 3);
    }

    #[test]
    fn the_marker_row_defers_interpolation() {
        assert!(CuaFactory.defers_config_interpolation());
        assert!(!SenseVoiceFactory(Vec::new()).defers_config_interpolation());
        assert!(!ChatImportFactory(Vec::new()).defers_config_interpolation());
    }
}
