//! Token sheet composition: the layered `--dsw-*` cascade of
//! `design-platform.css` (plus the feature sheets) as data, mirroring how
//! `body` / `body[data-ds-dark-theme]` / `html[data-platform='darwin']`
//! override one another.
//!
//! Resolution substitutes `var(--token)` references through the composed
//! layer (with the reference's fallback applied when the referent is
//! missing). `color-mix()`, `calc()` and other functions stay in their
//! authored form — consumers needing channel values use the fully resolved
//! palette in `dsh-ui-prelude`.

use std::collections::BTreeMap;

use super::design_platform::{
    ALIAS_DARK, ALIAS_LIGHT, DARWIN_DARK, DARWIN_LIGHT, STATIC_TOKENS, STATIC_TOKENS_DARK,
};
use super::gradient_shadow::{GRADIENT_SHADOW_DARK, GRADIENT_SHADOW_LIGHT};
use super::onboarding::{ONBOARDING_DARK, ONBOARDING_LIGHT};
use super::shiki::{SHIKI_DARK, SHIKI_LIGHT};

/// Color-scheme selector, mirroring `body` vs `body[data-ds-dark-theme]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scheme {
    #[default]
    Light,
    Dark,
}

impl Scheme {
    pub fn is_dark(self) -> bool {
        self == Self::Dark
    }
}

/// Compose the full token sheet for one scheme. `darwin` applies the macOS
/// vibrancy overrides (`html[data-platform='darwin']`). Base layers in sheet
/// order: static palette, design-platform aliases, gradient/shadow,
/// onboarding, shiki; then the scheme overrides; then the darwin layer.
pub fn compose_sheet(scheme: Scheme, darwin: bool) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut layer = |table: &[(&str, &str)]| {
        for (name, value) in table {
            map.insert((*name).to_owned(), (*value).to_owned());
        }
    };
    layer(STATIC_TOKENS);
    layer(ALIAS_LIGHT);
    layer(GRADIENT_SHADOW_LIGHT);
    layer(ONBOARDING_LIGHT);
    layer(SHIKI_LIGHT);
    if scheme.is_dark() {
        layer(STATIC_TOKENS_DARK);
        layer(ALIAS_DARK);
        layer(GRADIENT_SHADOW_DARK);
        layer(ONBOARDING_DARK);
        layer(SHIKI_DARK);
    }
    if darwin {
        layer(DARWIN_LIGHT);
        if scheme.is_dark() {
            layer(DARWIN_DARK);
        }
    }
    map
}

/// Substitute `var(--name)` and `var(--name, fallback)` references in one
/// authored value through the composed sheet. Unknown references fall back
/// or pass through verbatim; a reference cycle stops at the authored text.
pub fn resolve_vars(value: &str, sheet: &BTreeMap<String, String>) -> String {
    resolve_vars_depth(value, sheet, 0)
}

fn resolve_vars_depth(value: &str, sheet: &BTreeMap<String, String>, depth: usize) -> String {
    if depth >= 16 {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find("var(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        let mut depth = 1usize;
        let mut end = None;
        for (index, ch) in after.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            // Unbalanced: pass the remainder through verbatim.
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &after[..end];
        let (name, fallback) = match inner.split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
            None => (inner.trim(), None),
        };
        let resolved = sheet
            .get(name)
            .map(|raw| resolve_vars_depth(raw, sheet, depth + 1));
        match (resolved, fallback) {
            (Some(value), _) => out.push_str(&value),
            (None, Some(fallback)) => {
                out.push_str(&resolve_vars_depth(fallback, sheet, depth + 1));
            }
            (None, None) => {
                out.push_str("var(");
                out.push_str(inner);
                out.push(')');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Compose the presented sheet for one immutable runtime snapshot. The base
/// cascade follows `active.colorScheme` (never the theme id), then the
/// snapshot's composed active tokens are layered last because the oracle
/// presenter writes them as inline custom properties on `body`; inline custom
/// properties outrank every stylesheet layer, including the darwin overrides.
pub fn compose_snapshot_sheet(
    snapshot: &crate::units::u138a::ThemeSnapshot,
    darwin: bool,
) -> BTreeMap<String, String> {
    let scheme = match snapshot.active.color_scheme {
        crate::units::u138a::ColorScheme::Light => Scheme::Light,
        crate::units::u138a::ColorScheme::Dark => Scheme::Dark,
    };
    let mut sheet = compose_sheet(scheme, darwin);
    for (name, value) in &snapshot.active.tokens {
        sheet.insert(name.clone(), value.clone());
    }
    sheet
}

/// Resolve one token to its final authored form for a scheme, following
/// `var()` chains. Returns `None` for unknown tokens.
pub fn resolve_token(name: &str, scheme: Scheme, darwin: bool) -> Option<String> {
    let sheet = compose_sheet(scheme, darwin);
    sheet.get(name).map(|raw| resolve_vars(raw, &sheet))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_token_tables_have_the_exact_scheme_structure() {
        use super::super::design_platform::{
            ALIAS_DARK, ALIAS_LIGHT, DARWIN_DARK, DARWIN_LIGHT, STATIC_TOKENS, STATIC_TOKENS_DARK,
        };
        use super::super::gradient_shadow::{GRADIENT_SHADOW_DARK, GRADIENT_SHADOW_LIGHT};
        use super::super::onboarding::{ONBOARDING_DARK, ONBOARDING_LIGHT};
        use super::super::shiki::{SHIKI_DARK, SHIKI_LIGHT};
        use std::collections::BTreeSet;

        fn keys(table: &[(&str, &str)]) -> BTreeSet<String> {
            table.iter().map(|(name, _)| (*name).to_owned()).collect()
        }

        assert_eq!(STATIC_TOKENS.len(), 82);
        assert_eq!(STATIC_TOKENS_DARK.len(), 82);
        assert_eq!(keys(STATIC_TOKENS), keys(STATIC_TOKENS_DARK));
        assert_eq!(ALIAS_LIGHT.len(), 146);
        assert_eq!(ALIAS_DARK.len(), 146);
        assert_eq!(keys(ALIAS_LIGHT), keys(ALIAS_DARK));
        assert_eq!(DARWIN_LIGHT.len(), 10);
        assert_eq!(DARWIN_DARK.len(), 8);
        assert_eq!(GRADIENT_SHADOW_LIGHT.len(), 9);
        assert_eq!(GRADIENT_SHADOW_DARK.len(), 2);
        assert_eq!(ONBOARDING_LIGHT.len(), 7);
        assert_eq!(ONBOARDING_DARK.len(), 3);
        assert_eq!(SHIKI_LIGHT.len(), 11);
        assert_eq!(SHIKI_DARK.len(), 9);
        for table in [
            STATIC_TOKENS,
            STATIC_TOKENS_DARK,
            ALIAS_LIGHT,
            ALIAS_DARK,
            DARWIN_LIGHT,
            DARWIN_DARK,
        ] {
            assert_eq!(keys(table).len(), table.len(), "duplicate token in table");
        }
    }

    #[test]
    fn light_scheme_resolves_alias_chains_to_rgb() {
        let value = resolve_token("--dsw-alias-bg-base", Scheme::Light, false).unwrap();
        assert_eq!(value, "rgb(255, 255, 255)");
    }

    #[test]
    fn dark_scheme_applies_dark_overrides() {
        let value = resolve_token("--dsw-alias-bg-base", Scheme::Dark, false).unwrap();
        assert_eq!(value, "rgb(21, 21, 23)");
    }

    #[test]
    fn dark_scheme_applies_the_dark_static_palette_redeclaration() {
        let value = resolve_token("--dsw-static-neutral-bluish-60", Scheme::Dark, false).unwrap();
        assert_eq!(value, "rgb(249, 250, 251)");
        let light = resolve_token("--dsw-static-neutral-bluish-60", Scheme::Light, false).unwrap();
        assert_eq!(light, "rgb(245, 246, 247)");
    }

    #[test]
    fn chained_aliases_resolve_through_multiple_hops() {
        // brand-primary → static-neutral-bluish-1000 → rgb(15, 17, 21)
        let value = resolve_token("--dsw-alias-button-primary-fill", Scheme::Light, false).unwrap();
        assert_eq!(value, "rgb(15, 17, 21)");
    }

    #[test]
    fn darwin_menu_token_overrides_only_on_darwin() {
        let plain = resolve_token("--dsw-specific-menu", Scheme::Light, false).unwrap();
        assert_eq!(plain, "rgba(252, 253, 254, 0.7)");
        let darwin = resolve_token("--dsw-specific-menu", Scheme::Light, true).unwrap();
        assert_eq!(darwin, "rgba(248, 249, 250, 0.94)");
    }

    #[test]
    fn color_mix_passes_through_with_vars_substituted() {
        let value =
            resolve_token("--dsw-alias-bg-document-selection", Scheme::Light, false).unwrap();
        assert_eq!(
            value,
            "color-mix(in srgb, rgb(59, 130, 246) 40%, transparent)"
        );
    }

    #[test]
    fn shiki_tokens_layer_into_the_sheet() {
        let value = resolve_token("--shiki-token-constant", Scheme::Dark, false).unwrap();
        assert_eq!(value, "#4dabf7");
    }

    #[test]
    fn active_snapshot_tokens_overlay_every_stylesheet_layer() {
        use crate::units::u138a::{
            ColorScheme, FontFamilies, FontSizes, ThemeDefinition, ThemePreference, ThemeSnapshot,
        };

        let active = ThemeDefinition {
            id: "contract-dark".to_owned(),
            color_scheme: ColorScheme::Dark,
            tokens: BTreeMap::from([
                ("--dsw-alias-bg-base".to_owned(), "rgb(1, 2, 3)".to_owned()),
                (
                    "--dsw-specific-menu".to_owned(),
                    "rgba(4, 5, 6, 0.7)".to_owned(),
                ),
            ]),
            icons: BTreeMap::new(),
        };
        let snapshot = ThemeSnapshot {
            preference: ThemePreference::Dark,
            font_sizes: FontSizes::default(),
            font_families: FontFamilies::default(),
            active: active.clone(),
            themes: vec![active],
            revision: 0,
        };
        let sheet = compose_snapshot_sheet(&snapshot, true);
        assert_eq!(
            sheet["--dsw-alias-bg-base"], "rgb(1, 2, 3)",
            "active tokens are inline body variables and beat the dark base"
        );
        assert_eq!(
            sheet["--dsw-specific-menu"], "rgba(4, 5, 6, 0.7)",
            "active tokens also beat the macOS vibrancy override"
        );
        assert_eq!(
            resolve_vars("var(--dsw-static-neutral-bluish-60)", &sheet),
            "rgb(249, 250, 251)",
            "the base scheme still comes from active.colorScheme"
        );
    }

    #[test]
    fn fallback_applies_for_unknown_references() {
        let sheet = BTreeMap::new();
        assert_eq!(resolve_vars("var(--missing, 14px)", &sheet), "14px");
        assert_eq!(resolve_vars("var(--missing)", &sheet), "var(--missing)");
    }

    #[test]
    fn nested_fallbacks_resolve_like_css_custom_properties() {
        let sheet = BTreeMap::from([("--present".to_owned(), "13px".to_owned())]);
        assert_eq!(
            resolve_vars(
                "var(--missing, var(--also-missing, var(--present, 14px)))",
                &sheet
            ),
            "13px"
        );
    }
}
