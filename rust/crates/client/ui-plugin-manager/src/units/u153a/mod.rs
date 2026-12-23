//! Plugins panel composition, detail reads, header layout, and Host registry probing.

pub mod config_ledger;
pub mod detail;
pub mod header;
pub mod integration;
pub mod locale;
#[cfg(not(target_arch = "wasm32"))]
pub mod registry;
/// The browser client reads the Host probe over RPC; only the registry
/// constants the page shares are compiled there.
#[cfg(target_arch = "wasm32")]
pub mod registry {
    pub const REGISTRY_SERVICE: &str = "pluginRegistryProbe";
    pub const REGISTRY_METHOD: &str = "fastest";
    pub const OFFICIAL_REGISTRY: &str = "https://registry.npmjs.org/";
    pub const NPMMIRROR_REGISTRY: &str = "https://registry.npmmirror.com/";
}
pub mod view;
