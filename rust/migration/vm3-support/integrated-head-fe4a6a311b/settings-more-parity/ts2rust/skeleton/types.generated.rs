// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-settings-general/src/client/SettingsRoot.tsx
pub type PanelProps = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-settings-general/src/client/GeneralSection.tsx
pub type GeneralSectionComponentProps = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-settings-general/src/client/DeveloperToolsRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeveloperToolsRowInjected {
    pub hooks: serde_json::Value,
}

// omitted interface member MethodSignature setEnabled


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-settings-general/src/client/DesktopChannelRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DesktopChannelRowInjected {
    pub hooks: serde_json::Value,
}

// omitted interface member MethodSignature select


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-settings-general/src/client/DesktopChannelRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DesktopChannelToastInjected {
    pub hooks: serde_json::Value,
}

// omitted interface member MethodSignature dismiss
// omitted interface member MethodSignature openConfiguration


// source: /Users/devin/repos/deepseek-harness/packages/client/locale/src/client/LanguageRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LanguageRowInjected {
    #[serde(rename = "setLocale")]
    pub set_locale: serde_json::Value,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/locale/src/client/LanguageRow.tsx
pub type LanguageRowComponentProps = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/client/AppearanceRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AppearanceRowInjected {
    #[serde(rename = "setTheme")]
    pub set_theme: serde_json::Value,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/client/AppearanceRow.tsx
pub type AppearanceRowComponentProps = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/client/FontSettingsGroup.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FontSettingsInjected {
    #[serde(rename = "setFontFamily")]
    pub set_font_family: serde_json::Value,
    #[serde(rename = "setFontSize")]
    pub set_font_size: serde_json::Value,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-theme/src/client/FontSettingsGroup.tsx
pub type FontSettingsGroupProps = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-sidebar/src/client/SidebarRoot.tsx
pub type PanelRowProps = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-sidebar/src/client/SidebarRoot.tsx
pub type PanelMoreMenuProps = serde_json::Value;


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum EntryRegion {
    #[serde(rename = "sidebar")]
    Sidebar,
    #[serde(rename = "conversation")]
    Conversation,
    #[serde(rename = "rightbar")]
    Rightbar,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EntryMenuInjected {
    pub region: EntryRegion,
    pub hooks: serde_json::Value,
    #[serde(rename = "browsePlugins")]
    pub browse_plugins: serde_json::Value,
    #[serde(rename = "createPlugin")]
    pub create_plugin: serde_json::Value,
}


// source: /Users/devin/repos/deepseek-harness/packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx
pub type EntryMenuContentProps = serde_json::Value;

