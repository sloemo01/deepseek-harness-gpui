//! Embedded asset source: icon artwork (with theme replacements), brand mark, brand fonts.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::JoinHandle;

use gpui::{App, AssetSource, Result, SharedString};

use dsh_client_ui_core::theme::assets;

use crate::icons::{
    FISH_LOGO_ASSET, FISH_LOGO_SVG, ICON_ARTWORK, IconWeight, artwork, icon_asset_path,
};

/// Montserrat faces from `ui-theme/src/styles/brand-font.css` (300/400/500).
pub const BRAND_FONTS: &[(&str, &[u8])] = &[
    (
        assets::BRAND_FONT_MONTSERRAT_LIGHT,
        include_bytes!("../assets/fonts/montserrat-light.woff2"),
    ),
    (
        assets::BRAND_FONT_MONTSERRAT_REGULAR,
        include_bytes!("../assets/fonts/montserrat-regular.woff2"),
    ),
    (
        assets::BRAND_FONT_MONTSERRAT_MEDIUM,
        include_bytes!("../assets/fonts/montserrat-medium.woff2"),
    ),
];

/// Single-colour provider marks from `@lobehub/icons-static-svg` 1.107.0 (MIT),
/// served at `providers/<name>.svg` and drawn as masks in the text colour.
pub const PROVIDER_LOGOS: &[(&str, &[u8])] = &[
    ("providers/alibaba.svg", include_bytes!("../assets/providers/alibaba.svg")),
    ("providers/anthropic.svg", include_bytes!("../assets/providers/anthropic.svg")),
    ("providers/aws.svg", include_bytes!("../assets/providers/aws.svg")),
    ("providers/azure.svg", include_bytes!("../assets/providers/azure.svg")),
    ("providers/baseten.svg", include_bytes!("../assets/providers/baseten.svg")),
    ("providers/bedrock.svg", include_bytes!("../assets/providers/bedrock.svg")),
    ("providers/cerebras.svg", include_bytes!("../assets/providers/cerebras.svg")),
    ("providers/chatglm.svg", include_bytes!("../assets/providers/chatglm.svg")),
    ("providers/claude.svg", include_bytes!("../assets/providers/claude.svg")),
    ("providers/cloudflare.svg", include_bytes!("../assets/providers/cloudflare.svg")),
    ("providers/cohere.svg", include_bytes!("../assets/providers/cohere.svg")),
    ("providers/commandcode.svg", include_bytes!("../assets/providers/commandcode.svg")),
    ("providers/deepinfra.svg", include_bytes!("../assets/providers/deepinfra.svg")),
    ("providers/deepseek.svg", include_bytes!("../assets/providers/deepseek.svg")),
    ("providers/fireworks.svg", include_bytes!("../assets/providers/fireworks.svg")),
    ("providers/gemini.svg", include_bytes!("../assets/providers/gemini.svg")),
    ("providers/githubcopilot.svg", include_bytes!("../assets/providers/githubcopilot.svg")),
    ("providers/gmicloud.svg", include_bytes!("../assets/providers/gmicloud.svg")),
    ("providers/google.svg", include_bytes!("../assets/providers/google.svg")),
    ("providers/grok.svg", include_bytes!("../assets/providers/grok.svg")),
    ("providers/groq.svg", include_bytes!("../assets/providers/groq.svg")),
    ("providers/huggingface.svg", include_bytes!("../assets/providers/huggingface.svg")),
    ("providers/kimi.svg", include_bytes!("../assets/providers/kimi.svg")),
    ("providers/lmstudio.svg", include_bytes!("../assets/providers/lmstudio.svg")),
    ("providers/meta.svg", include_bytes!("../assets/providers/meta.svg")),
    ("providers/minimax.svg", include_bytes!("../assets/providers/minimax.svg")),
    ("providers/mistral.svg", include_bytes!("../assets/providers/mistral.svg")),
    ("providers/moonshot.svg", include_bytes!("../assets/providers/moonshot.svg")),
    ("providers/novita.svg", include_bytes!("../assets/providers/novita.svg")),
    ("providers/nvidia.svg", include_bytes!("../assets/providers/nvidia.svg")),
    ("providers/ollama.svg", include_bytes!("../assets/providers/ollama.svg")),
    ("providers/openai.svg", include_bytes!("../assets/providers/openai.svg")),
    ("providers/opencode.svg", include_bytes!("../assets/providers/opencode.svg")),
    ("providers/openrouter.svg", include_bytes!("../assets/providers/openrouter.svg")),
    ("providers/perplexity.svg", include_bytes!("../assets/providers/perplexity.svg")),
    ("providers/qwen.svg", include_bytes!("../assets/providers/qwen.svg")),
    ("providers/sambanova.svg", include_bytes!("../assets/providers/sambanova.svg")),
    ("providers/siliconcloud.svg", include_bytes!("../assets/providers/siliconcloud.svg")),
    ("providers/stepfun.svg", include_bytes!("../assets/providers/stepfun.svg")),
    ("providers/together.svg", include_bytes!("../assets/providers/together.svg")),
    ("providers/vercel.svg", include_bytes!("../assets/providers/vercel.svg")),
    ("providers/vertexai.svg", include_bytes!("../assets/providers/vertexai.svg")),
    ("providers/volcengine.svg", include_bytes!("../assets/providers/volcengine.svg")),
    ("providers/xai.svg", include_bytes!("../assets/providers/xai.svg")),
    ("providers/xiaomimimo.svg", include_bytes!("../assets/providers/xiaomimimo.svg")),
    ("providers/zai.svg", include_bytes!("../assets/providers/zai.svg")),
    ("providers/zhipu.svg", include_bytes!("../assets/providers/zhipu.svg")),
];

/// Model picker glyphs from the picker design: the teamwork mark and the
/// favourite star, drawn as masks in the text colour.
pub const PICKER_ICONS: &[(&str, &[u8])] = &[
    ("picker/teamwork.svg", include_bytes!("../assets/picker/teamwork.svg")),
    ("picker/bolt.svg", include_bytes!("../assets/picker/bolt.svg")),
    ("picker/bolt-filled.svg", include_bytes!("../assets/picker/bolt-filled.svg")),
    ("picker/star.svg", include_bytes!("../assets/picker/star.svg")),
    ("picker/star-filled.svg", include_bytes!("../assets/picker/star-filled.svg")),
];

/// Raster/vector product artwork whose bytes must survive the Rust rewrite exactly.
/// Paths are stable native asset keys; values are the oracle files from the
/// TypeScript client packages.
pub const STATIC_ASSETS: &[(&str, &[u8])] = &[
    (
        assets::STATIC_ASSET_BREACH_ATLAS,
        include_bytes!("../assets/ui-brand-official/breach-atlas.webp"),
    ),
    (
        assets::STATIC_ASSET_RUNNING_WHALE_2X,
        include_bytes!("../assets/ui-chat/running-whale@2x.png"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_BACK,
        include_bytes!("../assets/ui-settings-account/onboarding-back.svg"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_CODE,
        include_bytes!("../assets/ui-settings-account/onboarding-code.svg"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_COMPACT,
        include_bytes!("../assets/ui-settings-account/onboarding-compact.svg"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_DETAILED,
        include_bytes!("../assets/ui-settings-account/onboarding-detailed.svg"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_OFFICE,
        include_bytes!("../assets/ui-settings-account/onboarding-office.svg"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_RECHARGE,
        include_bytes!("../assets/ui-settings-account/onboarding-recharge.webp"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_RECHARGE_DARK,
        include_bytes!("../assets/ui-settings-account/onboarding-recharge-dark.webp"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_RECHARGE_ZH,
        include_bytes!("../assets/ui-settings-account/onboarding-recharge-zh.webp"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_RECHARGE_ZH_DARK,
        include_bytes!("../assets/ui-settings-account/onboarding-recharge-zh-dark.webp"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_STANDARD,
        include_bytes!("../assets/ui-settings-account/onboarding-standard.svg"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_WELCOME,
        include_bytes!("../assets/ui-settings-account/onboarding-welcome.webp"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_WELCOME_DARK,
        include_bytes!("../assets/ui-settings-account/onboarding-welcome-dark.webp"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_WELCOME_ZH,
        include_bytes!("../assets/ui-settings-account/onboarding-welcome-zh.webp"),
    ),
    (
        assets::STATIC_ASSET_ONBOARDING_WELCOME_ZH_DARK,
        include_bytes!("../assets/ui-settings-account/onboarding-welcome-zh-dark.webp"),
    ),
];

/// Theme-plugin icon overrides keyed by symbol id (`IconReplacements`).
pub type IconReplacements = HashMap<String, String>;

/// The application's [`AssetSource`]. Clones share one replacement table, so a
/// theme can swap artwork after the app started (the `theme/change` path of `installIconSprite`).
#[derive(Clone, Default)]
pub struct DshAssets {
    replacements: Arc<RwLock<IconReplacements>>,
}

impl DshAssets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the whole override table; unknown symbol ids are rejected.
    pub fn set_icon_replacements(&self, replacements: IconReplacements) -> Result<()> {
        for id in replacements.keys() {
            let known = ICON_ARTWORK.iter().any(|a| {
                [IconWeight::Regular, IconWeight::Medium]
                    .iter()
                    .any(|w| crate::icons::icon_symbol_id(a.glyph, *w) == *id)
            });
            if !known {
                return Err(anyhow::anyhow!("unknown icon symbol id {id}"));
            }
        }
        *self
            .replacements
            .write()
            .map_err(|_| anyhow::anyhow!("icon replacements poisoned"))? = replacements;
        Ok(())
    }

    fn icon(&self, rest: &str) -> Option<Cow<'static, [u8]>> {
        let (glyph, weight) = rest.rsplit_once('-')?;
        let weight = IconWeight::parse(weight)?;
        let art = artwork(glyph)?;
        let id = crate::icons::icon_symbol_id(glyph, weight);
        if let Some(svg) = self.replacements.read().ok()?.get(&id) {
            return Some(Cow::Owned(svg.clone().into_bytes()));
        }
        Some(Cow::Borrowed(art.svg(weight).as_bytes()))
    }
}

impl AssetSource for DshAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(rest) = path
            .strip_prefix("icons/")
            .and_then(|p| p.strip_suffix(".svg"))
        {
            return Ok(self.icon(rest));
        }
        if path == FISH_LOGO_ASSET {
            return Ok(Some(Cow::Borrowed(FISH_LOGO_SVG.as_bytes())));
        }
        Ok(BRAND_FONTS
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes))
            .or_else(|| {
                STATIC_ASSETS
                    .iter()
                    .chain(PROVIDER_LOGOS)
                    .chain(PICKER_ICONS)
                    .find(|(p, _)| *p == path)
                    .map(|(_, bytes)| Cow::Borrowed(*bytes))
            }))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all: Vec<SharedString> = ICON_ARTWORK
            .iter()
            .flat_map(|a| {
                [
                    icon_asset_path(a.glyph, IconWeight::Regular),
                    icon_asset_path(a.glyph, IconWeight::Medium),
                ]
            })
            .collect();
        all.push(FISH_LOGO_ASSET.into());
        all.extend(BRAND_FONTS.iter().map(|(p, _)| SharedString::from(*p)));
        all.extend(STATIC_ASSETS.iter().map(|(p, _)| SharedString::from(*p)));
        all.extend(PROVIDER_LOGOS.iter().chain(PICKER_ICONS).map(|(p, _)| SharedString::from(*p)));
        Ok(all.into_iter().filter(|p| p.starts_with(path)).collect())
    }
}

/// Decode one embedded font into the sfnt bytes native text systems accept.
///
/// The oracle ships Montserrat as compressed WOFF2 for browser delivery. Keep
/// those compressed bytes in the binary for package size, but expand them once
/// at startup because CoreText, DirectWrite, and fontdb consume TTF/OTF fonts.
fn font_for_text_system(path: &str, bytes: &'static [u8]) -> Result<Cow<'static, [u8]>> {
    if !woff2_patched::decode::is_woff2(bytes) {
        return Ok(Cow::Borrowed(bytes));
    }
    woff2_patched::convert_woff2_to_ttf(&mut &bytes[..])
        .map(Cow::Owned)
        .map_err(|error| anyhow::anyhow!("embedded brand font {path} is invalid: {error}"))
}

type BrandFaces = Result<Vec<Cow<'static, [u8]>>>;
#[cfg(not(target_arch = "wasm32"))]
static BRAND_CONVERSION: Mutex<Option<JoinHandle<BrandFaces>>> = Mutex::new(None);

#[cfg(target_arch = "wasm32")]
fn convert_brand_fonts() -> BrandFaces {
    BRAND_FONTS
        .iter()
        .map(|(path, bytes)| font_for_text_system(path, bytes))
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn convert_brand_fonts() -> BrandFaces {
    std::thread::scope(|scope| {
        BRAND_FONTS
            .iter()
            .map(|(path, bytes)| scope.spawn(move || font_for_text_system(path, bytes)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|task| {
                task.join()
                    .map_err(|_| anyhow::anyhow!("embedded brand font conversion panicked"))?
            })
            .collect()
    })
}

#[cfg(target_arch = "wasm32")]
fn brand_fonts_for_text_system() -> Result<Vec<Cow<'static, [u8]>>> {
    convert_brand_fonts()
}

#[cfg(not(target_arch = "wasm32"))]
fn brand_fonts_for_text_system() -> Result<Vec<Cow<'static, [u8]>>> {
    let pending = BRAND_CONVERSION
        .lock()
        .map_err(|_| anyhow::anyhow!("brand font conversion lock poisoned"))?
        .take();
    pending.map_or_else(convert_brand_fonts, |task| {
        task.join()
            .map_err(|_| anyhow::anyhow!("embedded brand font conversion panicked"))?
    })
}

/// Convert Montserrat while platform application startup is occupied elsewhere.
#[cfg(not(target_arch = "wasm32"))]
pub fn prewarm_brand_fonts() {
    let mut conversion = BRAND_CONVERSION
        .lock()
        .expect("brand font conversion lock poisoned");
    if conversion.is_none() {
        *conversion = Some(std::thread::spawn(convert_brand_fonts));
    }
}

/// Brand font conversion runs synchronously during registration on wasm.
#[cfg(target_arch = "wasm32")]
pub fn prewarm_brand_fonts() {}

/// Register Montserrat with the GPUI text system.
pub fn register_brand_fonts(cx: &mut App) -> Result<()> {
    cx.text_system().add_fonts(brand_fonts_for_text_system()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_fonts_decode_to_sfnt_before_registration() {
        let fonts = brand_fonts_for_text_system().unwrap();
        assert_eq!(fonts.len(), 3);
        for font in fonts {
            let bytes = font.as_ref();
            assert!(!bytes.starts_with(b"wOF2"));
            assert!(
                bytes.starts_with(&[0, 1, 0, 0])
                    || bytes.starts_with(b"OTTO")
                    || bytes.starts_with(b"ttcf"),
                "unexpected font magic: {:02x?}",
                &bytes[..4]
            );
            assert!(ttf_parser::Face::parse(bytes, 0).is_ok());
        }
        assert!(font_for_text_system("bad", b"wOF2not-a-font").is_err());
    }

    #[test]
    fn drag_dots_are_listed_served_and_replaceable_per_weight() {
        let assets = DshAssets::new();
        let listed = assets.list("icons/drag-dots-fill-").unwrap();
        assert_eq!(listed.len(), 2);
        for (weight, source) in [
            (IconWeight::Regular, include_str!("../assets/icons/drag-dots-fill-regular.svg")),
            (IconWeight::Medium, include_str!("../assets/icons/drag-dots-fill-medium.svg")),
        ] {
            let path = icon_asset_path("drag-dots-fill", weight);
            assert!(listed.contains(&path));
            assert_eq!(&*assets.load(&path).unwrap().unwrap(), source.trim_end().as_bytes());
            let symbol = crate::icons::icon_symbol_id("drag-dots-fill", weight);
            assets.set_icon_replacements(HashMap::from([(symbol, "<svg/>".into())])).unwrap();
            assert_eq!(&*assets.load(&path).unwrap().unwrap(), b"<svg/>");
        }
    }

    #[test]
    fn serves_icons_and_replacements() {
        let assets = DshAssets::new();
        let regular = assets
            .load("icons/plus-outline-regular.svg")
            .unwrap()
            .unwrap();
        assert!(regular.starts_with(b"<svg"));
        assert!(assets.load("icons/nope-regular.svg").unwrap().is_none());
        assets
            .set_icon_replacements(HashMap::from([(
                "dsw-icon-plus-outline-regular".into(),
                "<svg/>".into(),
            )]))
            .unwrap();
        assert_eq!(
            &*assets
                .load("icons/plus-outline-regular.svg")
                .unwrap()
                .unwrap(),
            b"<svg/>"
        );
        assert!(
            assets
                .set_icon_replacements(HashMap::from([("bogus".into(), String::new())]))
                .is_err()
        );
        assert!(assets.load(FISH_LOGO_ASSET).unwrap().is_some());
        assert_eq!(assets.list("fonts/").unwrap().len(), 3);
        assert_eq!(
            assets.list("assets/ui-settings-account/").unwrap().len(),
            14
        );
        assert!(
            assets
                .load("assets/ui-brand-official/breach-atlas.webp")
                .unwrap()
                .is_some()
        );
    }
}
