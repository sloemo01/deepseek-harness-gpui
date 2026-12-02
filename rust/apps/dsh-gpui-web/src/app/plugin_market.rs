use std::rc::Rc;

use async_trait::async_trait;
use dsh_client_ui_plugin_market::units::u157a::{
    model::{MarketIndexSummary, MarketQuery, MarketSearchResult, PluginDetail, RemoteFailure},
    store::{NpmFileSource, PluginMarketRemote, RegistryProbe},
    view::{DateStyle, DiscoverView, LocaleSeams},
};
use dsh_ui_prelude::Locale;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;

use crate::transport::{self, UnaryFailure};

pub(super) struct MarketRemote;
pub(super) struct MarketProbe;
pub(super) type MarketView = DiscoverView<MarketRemote, MarketProbe>;

async fn call<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
) -> Result<Option<T>, RemoteFailure> {
    transport::unary_result(method, args)
        .await
        .map_err(|error| match error {
            UnaryFailure::Transport(message) => RemoteFailure::new("connection/transport", message),
            UnaryFailure::Remote(error) => RemoteFailure {
                code: error["code"]
                    .as_str()
                    .unwrap_or("connection/malformed")
                    .into(),
                message: error["message"].as_str().unwrap_or("request failed").into(),
                details: error["details"].clone(),
            },
        })
}

async fn read<T: DeserializeOwned>(method: &'static str, args: Value) -> Result<T, RemoteFailure> {
    call(method, args).await?.ok_or_else(|| {
        RemoteFailure::new(
            "connection/malformed",
            format!("{method} returned no value"),
        )
    })
}

#[async_trait(?Send)]
impl PluginMarketRemote for MarketRemote {
    async fn list_indexes(&self) -> Result<Vec<MarketIndexSummary>, RemoteFailure> {
        read("pluginMarket/listIndexes", json!({})).await
    }

    async fn search(
        &self,
        url: &str,
        query: MarketQuery,
    ) -> Result<MarketSearchResult, RemoteFailure> {
        read("pluginMarket/search", json!({ "url": url, "query": query })).await
    }

    async fn set_indexes(&self, urls: Vec<String>) -> Result<(), RemoteFailure> {
        call::<Value>("pluginMarket/setIndexes", json!({ "urls": urls }))
            .await
            .map(|_| ())
    }

    async fn read_entry_detail(
        &self,
        url: &str,
        name: &str,
        version: &str,
        language: &str,
        refresh: bool,
        npm_file_sources: &[NpmFileSource],
    ) -> Result<PluginDetail, RemoteFailure> {
        let sources: Vec<_> = npm_file_sources
            .iter()
            .map(|source| source.wire())
            .collect();
        read(
            "pluginMarket/readEntryDetail",
            json!({
                "url": url, "name": name, "version": version, "language": language,
                "options": { "refresh": refresh, "npmFileSources": sources },
            }),
        )
        .await
    }
}

#[async_trait(?Send)]
impl RegistryProbe for MarketProbe {
    async fn fastest(&self) -> Result<String, RemoteFailure> {
        Ok(call("pluginRegistryProbe/fastest", json!({}))
            .await?
            .unwrap_or_default())
    }
}

pub(super) fn locale_seams(locale: Locale) -> LocaleSeams {
    let language = locale.code();
    let locales = js_sys::Array::of1(&language.into());
    let formatter = |style| {
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &"dateStyle".into(), &JsValue::from_str(style));
        js_sys::Intl::DateTimeFormat::new(&locales, &options).format()
    };
    let medium = formatter("medium");
    let long = formatter("long");
    let compare = js_sys::Intl::Collator::new(&locales, &js_sys::Object::new()).compare();
    LocaleSeams {
        language: Rc::new(move || language.to_owned()),
        resolve_text: Rc::new(move |text| text.resolve(language)),
        format_date: Rc::new(move |seconds, style| {
            let format = match style {
                DateStyle::Medium => &medium,
                DateStyle::Long => &long,
            };
            format
                .call1(
                    &JsValue::UNDEFINED,
                    &JsValue::from_f64(seconds as f64 * 1000.0),
                )
                .ok()
                .and_then(|value| value.as_string())
                .unwrap_or_default()
        }),
        compare: Rc::new(move |a, b| {
            compare
                .call2(&JsValue::UNDEFINED, &a.into(), &b.into())
                .ok()
                .and_then(|value| value.as_f64())
                .unwrap_or_default()
                .partial_cmp(&0.0)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        reduced_motion: Rc::new(super::motion::reduced),
    }
}
