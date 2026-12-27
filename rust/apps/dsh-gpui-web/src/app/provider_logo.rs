//! Provider marks for the model picker.
//!
//! Provider ids are chosen by the user, so a provider is matched by words in
//! its id or name. [`logo`] returns the served asset path of its mark, and
//! [`mark`] draws it, or a lettered tile for a provider without one.

use dsh_ui_prelude::ActiveTheme;
use gpui::{AnyElement, App, FontWeight, IntoElement, ParentElement, Styled, div, px, svg};

/// Words that name a provider, checked in order, and the mark each one gets.
/// Longer or more specific words come before words they contain.
const MARKS: &[(&[&str], &str)] = &[
    (&["deepseek"], "deepseek"),
    (&["openrouter"], "openrouter"),
    (&["opencode"], "opencode"),
    (&["commandcode", "command-code", "command code", "cmdcode"], "commandcode"),
    (&["claude"], "claude"),
    (&["anthropic"], "anthropic"),
    (&["azure"], "azure"),
    (&["github", "copilot"], "githubcopilot"),
    (&["openai", "chatgpt", "codex", "gpt"], "openai"),
    (&["vertex"], "vertexai"),
    (&["gemini"], "gemini"),
    (&["google"], "google"),
    (&["gmi-cloud", "gmicloud", "gmi cloud"], "gmicloud"),
    (&["bedrock", "amazon", "aws"], "bedrock"),
    (&["x.ai", "xai", "grok"], "xai"),
    (&["groq"], "groq"),
    (&["mistral"], "mistral"),
    (&["moonshot"], "moonshot"),
    (&["kimi"], "kimi"),
    (&["minimax"], "minimax"),
    (&["qwen", "dashscope", "bailian"], "qwen"),
    (&["alibaba"], "alibaba"),
    (&["zhipu", "bigmodel", "z.ai", "zai", "glm"], "zhipu"),
    (&["xiaomi", "mimo"], "xiaomimimo"),
    (&["huggingface", "hugging face"], "huggingface"),
    (&["cloudflare"], "cloudflare"),
    (&["cerebras"], "cerebras"),
    (&["fireworks"], "fireworks"),
    (&["together"], "together"),
    (&["deepinfra"], "deepinfra"),
    (&["sambanova"], "sambanova"),
    (&["novita"], "novita"),
    (&["nvidia"], "nvidia"),
    (&["baseten"], "baseten"),
    (&["vercel"], "vercel"),
    (&["cohere"], "cohere"),
    (&["perplexity"], "perplexity"),
    (&["ollama"], "ollama"),
    (&["lmstudio", "lm studio", "lm-studio"], "lmstudio"),
    (&["siliconflow", "siliconcloud"], "siliconcloud"),
    (&["volcengine", "doubao", "volces"], "volcengine"),
    (&["stepfun"], "stepfun"),
    (&["meta", "llama"], "meta"),
];

/// Marks whose owner has not allowed them yet. Their files are not part of DSH,
/// so these providers show a letter. Once Anthropic allows them in writing, its
/// own files go into `PROVIDER_LOGOS` and the names out of this list.
const NOT_ALLOWED_YET: &[&str] = &["claude", "anthropic"];

/// The served path of the mark for a provider, from words in its id or name.
pub(super) fn logo(id: &str, name: &str) -> Option<&'static str> {
    let id = id.to_lowercase();
    let name = name.to_lowercase();
    let (_, mark) = MARKS.iter().find(|(words, _)| {
        words
            .iter()
            .any(|word| id.contains(word) || name.contains(word))
    })?;
    (!NOT_ALLOWED_YET.contains(mark)).then(|| asset(mark))
}

fn asset(mark: &str) -> &'static str {
    // `PROVIDER_LOGOS` bundles every allowed mark in `MARKS` under this path.
    match dsh_ui_prelude::assets::PROVIDER_LOGOS
        .iter()
        .find(|(path, _)| path.strip_prefix("providers/").and_then(|p| p.strip_suffix(".svg")) == Some(mark))
    {
        Some((path, _)) => path,
        None => "",
    }
}

/// The provider's mark at `size` pixels in `color`; a provider without a
/// bundled mark gets a tile with the first letter of its name.
pub(super) fn mark(id: &str, name: &str, size: f32, color: gpui::Hsla, cx: &App) -> AnyElement {
    match logo(id, name).filter(|path| !path.is_empty()) {
        Some(path) => svg()
            .path(path)
            .flex_none()
            .size(px(size))
            .text_color(color)
            .into_any_element(),
        None => {
            let p = cx.theme().palette;
            let letter = name
                .chars()
                .chain(id.chars())
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            div()
                .flex_none()
                .size(px(size))
                .rounded(px((size / 4.0).round()))
                .bg(p.alias_interactive_bg_hover)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px((size * 0.62).round()))
                .line_height(px(size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(letter)
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_get_their_mark_from_words_in_their_id_or_name() {
        assert_eq!(logo("deepseek-account", "DeepSeek"), Some("providers/deepseek.svg"));
        assert_eq!(logo("openrouter", "OpenRouter"), Some("providers/openrouter.svg"));
        assert_eq!(logo("custom", "Azure OpenAI"), Some("providers/azure.svg"));
        assert_eq!(logo("google-vertex", "Vertex"), Some("providers/vertexai.svg"));
        assert_eq!(logo("cmdcode", "Command Code"), Some("providers/commandcode.svg"));
        assert_eq!(logo("gmi-cloud", "GMI Cloud"), Some("providers/gmicloud.svg"));
        assert_eq!(logo("gmicloud", "gmi cloud"), Some("providers/gmicloud.svg"));
        assert_eq!(logo("my-box", "Home server"), None);
    }

    #[test]
    fn a_mark_that_is_not_allowed_yet_is_neither_shown_nor_bundled() {
        assert_eq!(logo("anthropic", "Anthropic"), None);
        assert_eq!(logo("claude-code", "Claude Agent"), None);
        assert_eq!(logo("my-claude-proxy", "Proxy"), None);
        for mark in NOT_ALLOWED_YET {
            assert!(asset(mark).is_empty(), "{mark} is bundled");
        }
    }

    #[test]
    fn every_allowed_mark_is_bundled() {
        for (_, mark) in MARKS.iter().filter(|(_, mark)| !NOT_ALLOWED_YET.contains(mark)) {
            assert!(!asset(mark).is_empty(), "{mark} is not bundled");
        }
    }
}
