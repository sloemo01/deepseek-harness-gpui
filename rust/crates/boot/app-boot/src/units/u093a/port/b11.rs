//! Native factories for the voice, speech, and terminal tools (`port-b11`).
//!
//! Each row's behaviour lives in its owning crate; this module owns only the
//! composition glue: parse the row's config, hand it to the crate's Cordis
//! plugin, and bind it as a default factory so an embedding launcher can still
//! install a narrower test double first.
//!
//! Every row here is optional-bundle only, so none may appear in
//! `DESKTOP_NATIVE_SERVED_ROWS`: a real factory must bind by package name or the
//! no-op stub would win the first-registration race and discard the port.

use std::sync::Arc;

use dsh_computer_use_computer_use::plugin::ComputerUsePlugin;
use dsh_cordis::Plugin;
use dsh_experimental_api_speech_to_text::plugin::SpeechControllerPlugin;
use dsh_experimental_skill_badge::plugin::SkillBadgePlugin;
use dsh_experimental_speech_to_text::plugin::SpeechToTextPlugin;
use dsh_experimental_tool_terminal::plugin::ToolTerminalPlugin;
use dsh_experimental_tool_worktree::plugin::ToolWorktreePlugin;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};
use dsh_terminal_terminal::plugin::TerminalPlugin;
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

/// The rows this module binds, in composition order.
pub const ROWS: [&str; 7] = [
    "@deepseek-ai/dsh-computer-use",
    "@deepseek-ai/dsh-terminal",
    "@deepseek-ai/dsh-experimental-speech-to-text",
    "@deepseek-ai/dsh-experimental-api-speech-to-text",
    "@deepseek-ai/dsh-skill-badge",
    "@deepseek-ai/dsh-tool-terminal",
    "@deepseek-ai/dsh-experimental-tool-worktree",
];

/// `@deepseek-ai/dsh-computer-use`: the exclusive provider slot.
struct ComputerUseFactory;

impl NativeFactory for ComputerUseFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row is a bare Service with no config schema.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ComputerUsePlugin))
    }
}

/// `@deepseek-ai/dsh-terminal`: the owner-scoped PTY registry.
struct TerminalFactory;

impl NativeFactory for TerminalFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // `TerminalSessionService` declares no Config.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(TerminalPlugin))
    }
}

/// `@deepseek-ai/dsh-experimental-speech-to-text`: the recognizer registry.
struct SpeechToTextFactory(Vec<String>);

impl NativeFactory for SpeechToTextFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SpeechToTextPlugin::parse(config)?))
    }
}

/// `@deepseek-ai/dsh-experimental-api-speech-to-text`: the speech controller.
struct SpeechControllerFactory(Vec<String>);

impl NativeFactory for SpeechControllerFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SpeechControllerPlugin::parse(config)?))
    }
}

/// `@deepseek-ai/dsh-skill-badge`: the bundled `dsh-badge` provider.
struct SkillBadgeFactory(Vec<String>);

impl NativeFactory for SkillBadgeFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row exports no Config; a settings object is rejected at mount.
        true
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        dsh_experimental_skill_badge::plugin::validate_config(&config)?;
        Ok(Arc::new(SkillBadgePlugin))
    }
}

/// `@deepseek-ai/dsh-experimental-tool-terminal`: the six PTY tools.
struct ToolTerminalFactory(Vec<String>);

impl NativeFactory for ToolTerminalFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ToolTerminalPlugin::parse(config)?))
    }
}

/// `@deepseek-ai/dsh-experimental-tool-worktree`: the two worktree tools.
struct ToolWorktreeFactory(Vec<String>);

impl NativeFactory for ToolWorktreeFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row reads no config.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ToolWorktreePlugin))
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// Bind every row of this batch; each registration keeps a launcher-installed
/// factory. Returns the number of rows bound.
///
/// A row whose host port is missing (`worktrees`, `terminalJobs`, the pty owner
/// lifecycle) declares it through `required_services`, so the loader holds the
/// row inactive instead of mounting a half-configured plugin.
pub fn register(registry: &mut Registry) -> usize {
    registry.register_default(
        "@deepseek-ai/dsh-computer-use",
        Arc::new(ComputerUseFactory) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-terminal",
        Arc::new(TerminalFactory) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-experimental-speech-to-text",
        Arc::new(SpeechToTextFactory(names(&[]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-experimental-api-speech-to-text",
        Arc::new(SpeechControllerFactory(names(&["speechToText", "typert"])))
            as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-skill-badge",
        Arc::new(SkillBadgeFactory(names(&["skills"]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-tool-terminal",
        Arc::new(ToolTerminalFactory(names(&[
            "terminals",
            "tools",
            "systemPrompt",
            "workingDirectory",
        ]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-experimental-tool-worktree",
        Arc::new(ToolWorktreeFactory(names(&["tools", "worktrees"]))) as Arc<dyn NativeFactory>,
    );
    ROWS.len()
}

/// Fail loudly when a row this batch claims is not actually bound.
pub fn assert_registered(registry: &Registry) -> Result<()> {
    for row in ROWS {
        if !registry.has_native(row) {
            return Err(anyhow!("port-b11 row {row} has no native factory"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_prelude::serde_json::json;

    #[test]
    fn every_batch_row_is_bound_exactly_once() {
        let mut registry = Registry::default();
        register(&mut registry);
        assert_registered(&registry).expect("all seven rows are bound");
        assert_eq!(registry.native_factory_count(), ROWS.len());
    }

    #[test]
    fn factories_that_read_no_config_defer_interpolation() {
        assert!(ComputerUseFactory.defers_config_interpolation());
        assert!(TerminalFactory.defers_config_interpolation());
        assert!(SkillBadgeFactory(Vec::new()).defers_config_interpolation());
        assert!(ToolWorktreeFactory(Vec::new()).defers_config_interpolation());
        assert!(!SpeechToTextFactory(Vec::new()).defers_config_interpolation());
        assert!(!SpeechControllerFactory(Vec::new()).defers_config_interpolation());
        assert!(!ToolTerminalFactory(Vec::new()).defers_config_interpolation());
    }

    #[test]
    fn required_services_mirror_the_source_inject_lists() {
        assert_eq!(
            SpeechControllerFactory(names(&["speechToText", "typert"])).required_services(),
            ["speechToText".to_owned(), "typert".to_owned()]
        );
        assert_eq!(
            ToolWorktreeFactory(names(&["tools", "worktrees"])).required_services(),
            ["tools".to_owned(), "worktrees".to_owned()]
        );
        assert_eq!(
            ToolTerminalFactory(names(&[
                "terminals",
                "tools",
                "systemPrompt",
                "workingDirectory"
            ]))
            .required_services(),
            [
                "terminals".to_owned(),
                "tools".to_owned(),
                "systemPrompt".to_owned(),
                "workingDirectory".to_owned()
            ]
        );
        assert!(ComputerUseFactory.required_services().is_empty());
        assert!(TerminalFactory.required_services().is_empty());
    }

    #[test]
    fn config_is_parsed_by_the_owning_crate() {
        // Defaults succeed for the two speech rows and the terminal tool.
        assert!(
            SpeechToTextFactory(Vec::new())
                .create(json!({"defaultProvider": "sensevoice"}))
                .is_ok()
        );
        assert!(
            SpeechControllerFactory(Vec::new())
                .create(json!({}))
                .is_ok()
        );
        assert!(ToolTerminalFactory(Vec::new()).create(json!({})).is_ok());
        // A row without a schema rejects settings instead of dropping them.
        assert!(
            SkillBadgeFactory(Vec::new())
                .create(json!({"rank": 1}))
                .is_err()
        );
        // A missing required speech provider is a config failure, not a default.
        assert!(
            SpeechToTextFactory(Vec::new())
                .create(json!({}))
                .is_err()
        );
    }
}
