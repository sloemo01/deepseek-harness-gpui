use std::rc::Rc;

use async_trait::async_trait;
use dsh_client_ui_plugin_market::units::u157a::{
    locales,
    model::{MarketIndexSummary, MarketQuery, MarketSearchResult, PluginDetail, RemoteFailure},
    store::{NpmFileSource, PluginMarketRemote, RegistryProbe, RetryFeedback},
    view::{DateStyle, DiscoverView, LocaleSeams},
};
use dsh_ui_prelude::Locale;
use gpui::{App, Window};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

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
        .map_err(|error| {
            log::warn!("{method} failed: {error:?}");
            error
        })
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

pub(super) fn retry_feedback(locale: Locale, window: &Window, cx: &App) -> RetryFeedback {
    let clock = cx.background_executor().clone();
    let window = window.to_async(cx);
    RetryFeedback {
        wait: Rc::new(move |duration| Box::pin(clock.timer(duration))),
        failed: Rc::new(move |key| {
            let mut window = window.clone();
            let _ = window.update(|window, cx| {
                if let Some(hero) = window.root::<super::Hero>().flatten() {
                    let text = locales::message(locale.code(), key, &[]).into();
                    hero.update(cx, |hero, cx| hero.show_warning_toast(text, window, cx));
                }
            });
        }),
    }
}

pub(super) fn locale_seams(locale: Locale) -> LocaleSeams {
    let language = locale.code();
    LocaleSeams {
        language: Rc::new(move || language.to_owned()),
        resolve_text: Rc::new(move |text| text.resolve(language)),
        format_date: Rc::new(move |seconds, style| {
            let style = match style {
                DateStyle::Medium => "medium",
                DateStyle::Long => "long",
            };
            crate::platform::format_date(seconds, style, language)
        }),
        compare: Rc::new(move |a, b| crate::platform::compare_strings(a, b, language)),
        reduced_motion: Rc::new(super::motion::reduced),
    }
}
