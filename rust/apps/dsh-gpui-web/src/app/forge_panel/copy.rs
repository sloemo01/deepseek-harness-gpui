//! Copy of the change request views in the languages the native client ships,
//! from the dictionaries of `dsh-experimental-client-ui-forge`.

use dsh_experimental_client_ui_forge::units::u048a::locales;
use dsh_ui_prelude::{Locale, gpui::SharedString};

/// Fill the `{name}` holes of a template; an unknown name stays literal.
fn interpolate(template: &str, params: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        if len > 0 && after[len..].starts_with('}') {
            let name = &after[..len];
            match params.iter().find(|(param, _)| *param == name) {
                Some((_, value)) => out.push_str(value),
                None => {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            }
            rest = &after[len + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The panel's copy in one language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ForgeCopy {
    pub(crate) locale: Locale,
}

impl ForgeCopy {
    pub(crate) const fn new(locale: Locale) -> Self {
        Self { locale }
    }

    /// One string of the panel, or its key while the dictionary lacks it.
    pub(crate) fn t(self, key: &str) -> SharedString {
        locales::copy(self.locale.code(), key).unwrap_or(key).to_owned().into()
    }

    /// One string with its `{name}` holes filled.
    pub(crate) fn t_with(self, key: &str, params: &[(&str, &str)]) -> SharedString {
        interpolate(locales::copy(self.locale.code(), key).unwrap_or(key), params).into()
    }

    /// Whether the dictionary carries `key`.
    #[cfg(test)]
    pub(crate) fn has(self, key: &str) -> bool {
        locales::copy(self.locale.code(), key).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_the_panel_names_has_text() {
        let sources = [
            include_str!("view.rs"),
            include_str!("model.rs"),
            include_str!("mod.rs"),
            include_str!("../worktree.rs"),
        ];
        for source in sources {
            for call in ["copy.t(\"", "copy.t_with(\"", "copy(cx).t(\""] {
                for (at, _) in source.match_indices(call) {
                    let key = source[at + call.len()..].split('"').next().unwrap_or_default();
                    assert!(ForgeCopy::new(Locale::En).has(key), "no text for {key}");
                }
            }
        }
    }

    #[test]
    fn every_key_the_review_page_names_has_text() {
        let sources = [
            include_str!("../review_page/mod.rs"),
            include_str!("../review_page/model.rs"),
            include_str!("../review_page/list.rs"),
            include_str!("../review_page/detail.rs"),
            include_str!("../review_page/status.rs"),
            include_str!("../review_page/activity.rs"),
            include_str!("../review_page/chat.rs"),
            include_str!("../changes_view/mod.rs"),
            include_str!("../changes_view/model.rs"),
            include_str!("../changes_view/rows.rs"),
            include_str!("../changes_view/toolbar.rs"),
            include_str!("../changes_view/files.rs"),
            include_str!("../changes_view/viewed.rs"),
            include_str!("../changes_view/threads.rs"),
            include_str!("../changes_view/thread_list.rs"),
        ];
        let groups = [
            "reviewPage.", "change.", "changes.", "checks.", "reviewers.", "branch.", "toast.", "signin.",
            "thread.", "fold.", "issues.", "review.", "diff.", "lens.", "tests.", "commits.",
            "viewed.", "noun.",
        ];
        let mut found = 0;
        for text in sources.iter().flat_map(|source| source.split('"').skip(1).step_by(2)) {
            let key = !text.contains(|c: char| !c.is_ascii_alphanumeric() && c != '.');
            if key && groups.iter().any(|group| text.starts_with(group)) {
                found += 1;
                assert!(ForgeCopy::new(Locale::En).has(text), "no text for {text}");
            }
        }
        assert!(found > 100, "the scan found only {found} keys");
    }

    #[test]
    fn dictionary_copy_is_the_oracle_copy() {
        assert_eq!(ForgeCopy::new(Locale::En).t("tab.title"), "Change requests");
        assert_eq!(ForgeCopy::new(Locale::Zh).t("tab.title"), "变更请求");
        assert_eq!(
            ForgeCopy::new(Locale::Zh).t_with("checkout.worktreeFrom", &[("base", "main")]),
            "工作树 · 基于 main"
        );
        assert_eq!(
            ForgeCopy::new(Locale::De).t("checkout.worktreeFrom"),
            "Arbeitsbaum · aus {base}"
        );
        assert_eq!(ForgeCopy::new(Locale::En).t("retry"), "Retry");
        assert_eq!(ForgeCopy::new(Locale::En).t("stream.failed"), "The change request panel could not load");
        assert_eq!(ForgeCopy::new(Locale::Ja).t("tab.title"), "変更リクエスト");
    }

    #[test]
    fn interpolation_keeps_unknown_holes_literal() {
        assert_eq!(
            interpolate("{count} files of {base}", &[("count", "3")]),
            "3 files of {base}"
        );
        assert_eq!(interpolate("no holes", &[]), "no holes");
        assert_eq!(interpolate("{", &[]), "{");
    }
}
