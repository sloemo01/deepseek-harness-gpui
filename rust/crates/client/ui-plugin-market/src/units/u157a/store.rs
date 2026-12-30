//! Discover state: configured index sources, the selected index's query and
//! loaded results, and source editing (`market-store.ts`).
//!
//! The oracle reads the Host through the `pluginMarket` and
//! `pluginRegistryProbe` Remote namespaces and publishes through snapshot
//! stores. Both are cross-lane seams here: the controller is generic over the
//! narrow [`PluginMarketRemote`] and [`RegistryProbe`] facades, and publication
//! is a plain `notify` callback the GPUI integration wires to its entity.
//! Detached reads run through the injected `spawn` executor seat — in GPUI
//! this is the foreground executor; tests drive a `LocalPool`.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    future::Future,
    pin::Pin,
    rc::Rc,
    time::Duration,
};

use dsh_prelude::{
    async_trait,
    futures::{
        FutureExt,
        future::{LocalBoxFuture, Shared},
    },
    serde_json,
};
use dsh_ui_prelude::gpui::http_client::Url;

use super::{
    git_source::{git_market_index_source, is_git_market_index_source_address},
    model::{MarketIndexSummary, MarketQuery, MarketSearchResult, PluginDetail, RemoteFailure},
    presentation::{DiscoverQuery, declared_query, initial_query},
};

/// The npmmirror registry URL (`dsh-plugin-manager/registry`).
pub const NPMMIRROR_REGISTRY: &str = "https://registry.npmmirror.com/";

/// Plugins loaded before "Show more", and loaded again by each press.
pub const PAGE_SIZE: u64 = 50;

/// Largest page the Host returns, the `limit` bound of `pluginMarket.search`.
const MAX_PAGE: u64 = 100;

const MINIMUM_RETRY_BUSY: Duration = Duration::from_millis(400);

/// The Host route of images beside detail documents, relative to the
/// application base.
const DETAIL_FILE_ROUTE: &str = "api/plugin-market/detail-file";

/// Why the last listing read failed: the index could not be fetched, is not a
/// valid index, or changed while its pages loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListingFailure {
    /// The index could not be fetched.
    Fetch,
    /// The index is not valid format-1 JSON.
    Invalid,
    /// The document changed while its pages loaded.
    Changed,
}

impl ListingFailure {
    /// The locale key of the failure's copy.
    pub fn key(self) -> &'static str {
        match self {
            Self::Fetch => "readFailed",
            Self::Invalid => "readInvalid",
            Self::Changed => "readChanged",
        }
    }
}

/// Why the last source change was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceFailure {
    /// The address is not a valid http(s) index URL.
    Invalid,
    /// The address or its options are not valid for a Git index.
    InvalidGit,
    /// The source is already configured.
    Duplicate,
    /// This environment cannot save index sources.
    Unavailable,
    /// Any other refusal, with the Host's message.
    Other(String),
}

impl SourceFailure {
    /// The locale key of the failure's copy.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Invalid => "sourceInvalid",
            Self::InvalidGit => "sourceInvalidGit",
            Self::Duplicate => "sourceDuplicate",
            Self::Unavailable => "sourceUnavailable",
            Self::Other(_) => "sourceFailed",
        }
    }
}

/// The kind of source being added when a save runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceKind {
    Http,
    Git,
}

/// The optional location of an index in Git.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceOptions {
    pub path: String,
    pub git_ref: String,
}

/// Load state of the selected index's query and results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListingStatus {
    /// The first pages of a query or a reload are running.
    Loading,
    /// The next page is running.
    More,
    /// The results answer the current query.
    Ready,
    /// The last read failed.
    Error,
}

/// The selected index's query and results.
#[derive(Clone, Debug, PartialEq)]
pub struct ListingState {
    pub url: String,
    pub query: DiscoverQuery,
    pub status: ListingStatus,
    /// Results of this URL: the last page's index facts with the entries of
    /// every loaded page. The previous results are kept while a new query,
    /// reload, or refresh runs or fails.
    pub value: Option<MarketSearchResult>,
    /// The query `value` answers; it differs from `query` while a new query
    /// runs or after it failed.
    pub answered: Option<DiscoverQuery>,
    /// The last failure remains visible while a manual retry runs.
    pub failure: Option<ListingFailure>,
}

impl ListingState {
    /// A listing read is busy and still showing the failure it retries.
    pub fn retrying(&self) -> bool {
        self.failure.is_some() && matches!(self.status, ListingStatus::Loading | ListingStatus::More)
    }
}

/// Overall state of the tab's source list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiscoverStatus {
    /// The tab has not rendered yet.
    #[default]
    Idle,
    /// The source list is being read.
    Loading,
    /// The source list is current.
    Ready,
    /// Reading the source list failed.
    Error,
    /// A manual retry is pending; keep showing the source-list failure.
    Retrying,
}

/// Shared Discover state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscoverState {
    pub status: DiscoverStatus,
    pub indexes: Vec<MarketIndexSummary>,
    pub selected: Option<String>,
    pub listing: Option<ListingState>,
    /// Whether the source editor is open; it is always shown when no source
    /// exists.
    pub editing: bool,
    pub draft: String,
    pub source_options: SourceOptions,
    pub saving: bool,
    pub source_failure: Option<SourceFailure>,
}

/// The market entry version a detail read is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailRequest {
    pub url: String,
    pub name: String,
    pub version: String,
    /// Whether the version is an npm package; the Host reads those of the
    /// public registries from the npm file CDNs.
    pub npm: bool,
}

/// Why a detail read failed: the Host's `plugin-market/detail-unavailable`
/// reason, or `other` for any other failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailFailureKind {
    /// The document or its repository exceeds a size limit.
    TooLarge,
    /// The source cannot be reached.
    Network,
    /// Git refuses the repository with the user's credentials.
    Denied,
    /// The repository must be cloned and Git cannot run.
    GitUnavailable,
    /// A malformed locale file or `meta.detail`.
    Invalid,
    /// Any other failure.
    Other,
}

impl DetailFailureKind {
    /// The locale key of the failure's copy.
    pub fn key(self) -> &'static str {
        match self {
            Self::TooLarge => "detailTooLarge",
            Self::Network => "detailNetwork",
            Self::Denied => "detailDenied",
            Self::GitUnavailable => "detailGitUnavailable",
            Self::Invalid => "detailInvalid",
            Self::Other => "detailFailed",
        }
    }
}

/// One detail read.
#[derive(Clone, Debug, PartialEq)]
pub enum DetailState {
    /// The read is running.
    Loading,
    /// The document, or `none` when no source provides one.
    Ready(PluginDetail),
    /// The read failed.
    Error(DetailFailureKind),
}

/// Detail reads by [`detail_key`].
pub type DetailsState = BTreeMap<String, DetailState>;

fn json_string(text: &str) -> String {
    serde_json::to_string(text).expect("string serialization is infallible")
}

/**
 * The identity of a detail read: the oracle's `JSON.stringify([language,
 * request])` with the request keys in declaration order.
 */
pub fn detail_key(request: &DetailRequest, language: &str) -> String {
    format!(
        "[{},{{\"url\":{},\"name\":{},\"version\":{},\"npm\":{}}}]",
        json_string(language),
        json_string(&request.url),
        json_string(&request.name),
        json_string(&request.version),
        request.npm,
    )
}

/// npm file CDNs a detail read can name; the Host reads the ones it names
/// first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NpmFileSource {
    /// The npmmirror CDN.
    NpmMirror,
}

impl NpmFileSource {
    /// The wire name of the CDN.
    pub fn wire(self) -> &'static str {
        match self {
            Self::NpmMirror => "npmmirror",
        }
    }
}

/// The `pluginMarket` Remote namespace, narrowed to what Discover reads.
///
/// Cross-lane facade: the integration implements this over the real Remote
/// transport; unit tests implement it in memory. Replies preserve the
/// oracle's transport/operation failure distinction through [`RemoteFailure`].
#[async_trait(?Send)]
pub trait PluginMarketRemote {
    /// The configured index sources.
    async fn list_indexes(&self) -> Result<Vec<MarketIndexSummary>, RemoteFailure>;
    /// One page of matching plugins.
    async fn search(
        &self,
        url: &str,
        query: MarketQuery,
    ) -> Result<MarketSearchResult, RemoteFailure>;
    /// Replace the configured index sources.
    async fn set_indexes(&self, urls: Vec<String>) -> Result<(), RemoteFailure>;
    /// Read one version's detail document.
    async fn read_entry_detail(
        &self,
        url: &str,
        name: &str,
        version: &str,
        language: &str,
        refresh: bool,
        npm_file_sources: &[NpmFileSource],
    ) -> Result<PluginDetail, RemoteFailure>;
}

/// The `pluginRegistryProbe` Remote namespace, narrowed to the fastest
/// registry comparison.
#[async_trait(?Send)]
pub trait RegistryProbe {
    /// The fastest registry of the comparison.
    async fn fastest(&self) -> Result<String, RemoteFailure>;
}

/// The executor seat: detach a read on the owning UI executor.
pub type Spawn = Rc<dyn Fn(Pin<Box<dyn Future<Output = ()>>>)>;

type RetryDelay = Shared<LocalBoxFuture<'static, ()>>;

/// Discover's manual retry timer and transient failure report.
#[derive(Clone)]
pub struct RetryFeedback {
    /// Start a timer now and return a future that completes when it elapses.
    pub wait: Rc<dyn Fn(Duration) -> LocalBoxFuture<'static, ()>>,
    /// Report the locale key once when a manual retry fails again.
    pub failed: Rc<dyn Fn(&'static str)>,
}

/// The read `retry` runs again.
#[derive(Clone, Debug)]
enum FailedRead {
    Load {
        url: String,
        query: DiscoverQuery,
        count: u64,
        refresh: bool,
    },
    LoadMore,
}

fn listing_failure(failure: &RemoteFailure) -> ListingFailure {
    if failure.code == "plugin-market/invalid-index" {
        ListingFailure::Invalid
    } else {
        ListingFailure::Fetch
    }
}

fn detail_failure(failure: &RemoteFailure) -> DetailFailureKind {
    if failure.code == "plugin-market/detail-unavailable" {
        match failure.detail_str("reason") {
            Some("too-large") => DetailFailureKind::TooLarge,
            Some("network") => DetailFailureKind::Network,
            Some("denied") => DetailFailureKind::Denied,
            Some("git-unavailable") => DetailFailureKind::GitUnavailable,
            Some("invalid") => DetailFailureKind::Invalid,
            _ => DetailFailureKind::Other,
        }
    } else {
        DetailFailureKind::Other
    }
}

fn source_failure(failure: &RemoteFailure, kind: Option<SourceKind>) -> SourceFailure {
    if failure.code == "plugin-market/invalid-index-url" {
        if failure.detail_str("reason") == Some("duplicate") {
            return SourceFailure::Duplicate;
        }
        return if kind == Some(SourceKind::Git) {
            SourceFailure::InvalidGit
        } else {
            SourceFailure::Invalid
        };
    }
    if failure.code == "plugin-market/settings-unavailable" {
        return SourceFailure::Unavailable;
    }
    SourceFailure::Other(failure.message.clone())
}

/// Owns Discover reads and source edits for one Client.
pub struct DiscoverController<R, P> {
    remote: R,
    probe: P,
    base: Rc<dyn Fn() -> String>,
    spawn: Spawn,
    retry_feedback: RetryFeedback,
    notify: Rc<dyn Fn()>,
    state: RefCell<DiscoverState>,
    details: RefCell<DetailsState>,
    disposed: Cell<bool>,
    /// The latest detail read of each key; an older read's answer is dropped.
    detail_reads: RefCell<HashMap<String, u64>>,
    /// Numbers detail reads across the controller's lifetime, so a read
    /// started before a reset never matches one after it.
    detail_sequence: Cell<u64>,
    index_read: Cell<u64>,
    source_retry: RefCell<Option<RetryDelay>>,
    listing_read: Cell<u64>,
    /// Select the last source once the list it was added to arrives.
    select_added: Cell<bool>,
    /// The listing read that failed last.
    failed: RefCell<Option<FailedRead>>,
}

impl<R: PluginMarketRemote + 'static, P: RegistryProbe + 'static> DiscoverController<R, P> {
    /**
     * @param remote - the `pluginMarket` Remote namespace.
     * @param probe - the `pluginRegistryProbe` Remote namespace.
     * @param base - the application base URL that Host routes resolve against.
     * @param spawn - the UI executor's detach seat.
     * @param retry_feedback - the manual retry timer and one-shot failure report.
     * @param notify - publication of state and detail changes to observers.
     */
    pub fn new(
        remote: R,
        probe: P,
        base: impl Fn() -> String + 'static,
        spawn: Spawn,
        retry_feedback: RetryFeedback,
        notify: impl Fn() + 'static,
    ) -> Rc<Self> {
        Rc::new(Self {
            remote,
            probe,
            base: Rc::new(base),
            spawn,
            retry_feedback,
            notify: Rc::new(notify),
            state: RefCell::new(DiscoverState::default()),
            details: RefCell::new(DetailsState::new()),
            disposed: Cell::new(false),
            detail_reads: RefCell::new(HashMap::new()),
            detail_sequence: Cell::new(0),
            index_read: Cell::new(0),
            source_retry: RefCell::new(None),
            listing_read: Cell::new(0),
            select_added: Cell::new(false),
            failed: RefCell::new(None),
        })
    }

    /// Stop publishing late settlements.
    pub fn dispose(&self) {
        self.disposed.set(true);
    }

    /// Shared Discover state published to the tab.
    pub fn state(&self) -> DiscoverState {
        self.state.borrow().clone()
    }

    /// Detail reads published to detail sections.
    pub fn details(&self) -> DetailsState {
        self.details.borrow().clone()
    }

    fn patch(&self, next: impl FnOnce(&mut DiscoverState)) {
        {
            let mut state = self.state.borrow_mut();
            next(&mut state);
        }
        (self.notify)();
    }

    fn publish_detail(&self, key: &str, detail: DetailState) {
        self.details.borrow_mut().insert(key.to_owned(), detail);
        (self.notify)();
    }

    fn detach(self: &Rc<Self>, future: impl Future<Output = ()> + 'static) {
        (self.spawn)(Box::pin(future));
    }

    /// Read the sources once the tab first renders.
    pub fn ensure(self: &Rc<Self>) {
        if self.state.borrow().status == DiscoverStatus::Idle {
            let this = Rc::clone(self);
            self.detach(async move { this.load_indexes().await });
        }
    }

    /// Read the source list again after it failed.
    pub fn reload(self: &Rc<Self>) {
        if self.disposed.get() || self.state.borrow().status != DiscoverStatus::Error {
            return;
        }
        self.source_retry.replace(Some(self.retry_delay()));
        self.patch(|state| state.status = DiscoverStatus::Retrying);
        let this = Rc::clone(self);
        self.detach(async move { this.load_indexes().await });
    }

    /// Select an index and load its first page.
    pub fn select(self: &Rc<Self>, url: &str) {
        {
            let state = self.state.borrow();
            if state.selected.as_deref() == Some(url)
                || !state.indexes.iter().any(|index| index.url == url)
            {
                return;
            }
        }
        self.invalidate_listing();
        self.patch(|state| {
            state.selected = Some(url.to_owned());
            state.listing = None;
        });
        let this = Rc::clone(self);
        let url = url.to_owned();
        self.detach(async move { this.load(url, initial_query(), PAGE_SIZE, false, None).await });
    }

    /// Replace the selected index's query and load its first page.
    pub fn search(self: &Rc<Self>, query: DiscoverQuery) {
        let url = self
            .state
            .borrow()
            .listing
            .as_ref()
            .map(|listing| listing.url.clone());
        if let Some(url) = url {
            let this = Rc::clone(self);
            self.detach(async move { this.load(url, query, PAGE_SIZE, false, None).await });
        }
    }

    /// Load the next page of the current results.
    pub fn more(self: &Rc<Self>) {
        let this = Rc::clone(self);
        self.detach(async move { this.load_more(None).await });
    }

    /// Fetch the selected index again.
    pub fn refresh(self: &Rc<Self>) {
        let listing = self.state.borrow().listing.clone();
        if let Some(listing) = listing
            && !listing.retrying()
        {
            let this = Rc::clone(self);
            self.detach(async move {
                this.load(listing.url, listing.query, PAGE_SIZE, true, None).await;
            });
        }
    }

    /// Retry the visible failure, reserving it before the read is scheduled.
    pub fn retry(self: &Rc<Self>, url: &str) {
        {
            let state = self.state.borrow();
            if self.disposed.get()
                || state.selected.as_deref() != Some(url)
                || !state.listing.as_ref().is_some_and(|listing| {
                    listing.url == url && listing.status == ListingStatus::Error
                })
            {
                return;
            }
        }
        let Some(failed) = self.failed.borrow().clone() else {
            return;
        };
        let read = self.listing_read.get();
        let delay = Some(self.retry_delay());
        self.patch(|state| {
            if let Some(listing) = &mut state.listing {
                listing.status = match &failed {
                    FailedRead::Load { .. } => ListingStatus::Loading,
                    FailedRead::LoadMore => ListingStatus::More,
                };
            }
        });
        let this = Rc::clone(self);
        self.detach(async move {
            if !this.listing_current(read) {
                return;
            }
            match failed {
                FailedRead::Load {
                    url,
                    query,
                    count,
                    refresh,
                } => {
                    this.load(url, query, count, refresh, delay).await;
                }
                FailedRead::LoadMore => this.load_more(delay).await,
            }
        });
    }

    /// Open or close the source editor, clearing its failure.
    pub fn toggle_sources(&self) {
        let editing = self.state.borrow().editing;
        self.patch(|state| {
            state.editing = !editing;
            state.source_failure = None;
        });
    }

    /// Edit the source address draft, clearing the refusal.
    pub fn edit_draft(&self, text: &str) {
        self.patch(|state| {
            state.draft = text.to_owned();
            state.source_failure = None;
        });
    }

    /// Edit the Git location options, clearing the refusal.
    pub fn edit_source_options(&self, path: Option<&str>, git_ref: Option<&str>) {
        self.patch(|state| {
            if let Some(path) = path {
                state.source_options.path = path.to_owned();
            }
            if let Some(git_ref) = git_ref {
                state.source_options.git_ref = git_ref.to_owned();
            }
            state.source_failure = None;
        });
    }

    /// Add the drafted source, then select it once the list arrives.
    pub fn add_source(self: &Rc<Self>) {
        let (draft, source_options, indexes, saving) = {
            let state = self.state.borrow();
            (
                state.draft.clone(),
                state.source_options.clone(),
                state.indexes.clone(),
                state.saving,
            )
        };
        let address = draft.trim();
        if saving || address.is_empty() {
            return;
        }
        let kind = if is_git_market_index_source_address(address) {
            SourceKind::Git
        } else {
            SourceKind::Http
        };
        let mut url = address.to_owned();
        if kind == SourceKind::Git {
            let path = source_options.path.trim();
            let git_ref = source_options.git_ref.trim();
            match git_market_index_source(
                address,
                if path.is_empty() { None } else { Some(path) },
                if git_ref.is_empty() {
                    None
                } else {
                    Some(git_ref)
                },
            ) {
                Ok(canonical) => url = canonical,
                Err(_) => {
                    self.patch(|state| state.source_failure = Some(SourceFailure::InvalidGit));
                    return;
                }
            }
        }
        self.select_added.set(true);
        let urls: Vec<String> = indexes
            .iter()
            .map(|index| index.url.clone())
            .chain([url])
            .collect();
        let this = Rc::clone(self);
        self.detach(async move { this.save_sources(urls, Some(kind), None).await });
    }

    /// Remove a configured source.
    pub fn remove_source(self: &Rc<Self>, url: &str) {
        let urls: Vec<String> = self
            .state
            .borrow()
            .indexes
            .iter()
            .map(|index| index.url.clone())
            .filter(|item| item != url)
            .collect();
        let this = Rc::clone(self);
        let removed = url.to_owned();
        self.detach(async move { this.save_sources(urls, None, Some(removed)).await });
    }

    /// Read a plugin's detail document unless the read already ran or runs.
    pub fn load_detail(self: &Rc<Self>, request: DetailRequest, language: &str) {
        let missing = !self
            .details
            .borrow()
            .contains_key(&detail_key(&request, language));
        if missing {
            let this = Rc::clone(self);
            let language = language.to_owned();
            self.detach(async move { this.read_detail(request, language, false).await });
        }
    }

    /// Read a failed detail document again, bypassing the Host's cached
    /// result.
    pub fn retry_detail(self: &Rc<Self>, request: DetailRequest, language: &str) {
        let this = Rc::clone(self);
        let language = language.to_owned();
        self.detach(async move { this.read_detail(request, language, true).await });
    }

    /**
     * The URL of an image beside a detail document.
     *
     * @returns the authenticated Host URL, or `None` for an absolute,
     * protocol-relative, or fragment destination.
     */
    pub fn detail_image(&self, document: &str, destination: &str) -> Option<String> {
        // `^(?:[a-z][a-z\d+.-]*:|\/\/|#)` case-insensitive.
        let lower = destination.to_ascii_lowercase();
        let scheme_like = lower.find(':').is_some_and(|colon| {
            let (scheme, _) = lower.split_at(colon);
            let mut chars = scheme.chars();
            chars
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic())
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        });
        if scheme_like || destination.starts_with("//") || destination.starts_with('#') {
            return None;
        }
        let route = format!(
            "{DETAIL_FILE_ROUTE}?document={}&path={}",
            urlencoding_encode(document),
            urlencoding_encode(destination),
        );
        Url::parse(&(self.base)())
            .and_then(|base| base.join(&route))
            .ok()
            .map(|url| url.as_str().to_owned())
    }

    /**
     * Forget every detail read after the connection reset: a restarted Host no
     * longer knows the document ids that address their images, and each shown
     * section reads its document again.
     */
    pub fn details_reset(&self) {
        self.detail_reads.borrow_mut().clear();
        self.details.borrow_mut().clear();
        (self.notify)();
    }

    /// Re-read the sources after the Host announced a change or the
    /// connection reset; an unrendered tab stays idle.
    pub fn sources_changed(self: &Rc<Self>) {
        if self.state.borrow().status != DiscoverStatus::Idle {
            let this = Rc::clone(self);
            self.detach(async move { this.load_indexes().await });
        }
    }

    /// Recompute installation status of every loaded plugin after the
    /// profile's bundles changed; the Host reuses its cached document.
    pub fn bundles_changed(self: &Rc<Self>) {
        let listing = self.state.borrow().listing.clone();
        // A ready listing holds the results it settled with.
        if let Some(listing) = listing
            && listing.status == ListingStatus::Ready
        {
            let count = listing
                .value
                .as_ref()
                .map(|value| (value.entries.len() as u64).max(PAGE_SIZE))
                .unwrap_or(PAGE_SIZE);
            let this = Rc::clone(self);
            self.detach(async move { this.load(listing.url, listing.query, count, false, None).await });
        }
    }

    async fn read_detail(self: &Rc<Self>, request: DetailRequest, language: String, refresh: bool) {
        let key = detail_key(&request, &language);
        let read = self.detail_sequence.get() + 1;
        self.detail_sequence.set(read);
        self.detail_reads.borrow_mut().insert(key.clone(), read);
        self.publish_detail(&key, DetailState::Loading);
        let current = || -> bool {
            !self.disposed.get() && self.detail_reads.borrow().get(&key).copied() == Some(read)
        };
        // Only an npm version waits for the registry comparison; a Git
        // version is read at once. npmmirror is asked first where its registry
        // answered the Host's comparison fastest.
        let mut npm_file_sources: Vec<NpmFileSource> = Vec::new();
        if request.npm {
            let fastest = self.probe.fastest().await;
            // A retry or reset started while the comparison ran settles the
            // key instead.
            if !current() {
                return;
            }
            if let Ok(registry) = fastest
                && registry == NPMMIRROR_REGISTRY
            {
                npm_file_sources.push(NpmFileSource::NpmMirror);
            }
        }
        let answer = self
            .remote
            .read_entry_detail(
                &request.url,
                &request.name,
                &request.version,
                &language,
                refresh,
                &npm_file_sources,
            )
            .await;
        if current() {
            let state = match answer {
                Ok(detail) => DetailState::Ready(detail),
                Err(failure) => DetailState::Error(detail_failure(&failure)),
            };
            self.publish_detail(&key, state);
        }
    }

    fn retry_delay(&self) -> RetryDelay {
        (self.retry_feedback.wait)(MINIMUM_RETRY_BUSY).shared()
    }

    fn invalidate_listing(&self) -> u64 {
        let read = self.listing_read.get() + 1;
        self.listing_read.set(read);
        self.failed.replace(None);
        read
    }

    fn listing_current(&self, read: u64) -> bool {
        !self.disposed.get() && read == self.listing_read.get()
    }

    async fn hold_listing_retry(&self, read: u64, retry: &Option<RetryDelay>) -> bool {
        if let Some(delay) = retry.clone() {
            delay.await;
        }
        self.listing_current(read)
    }

    async fn load_indexes(self: &Rc<Self>) {
        let read = self.index_read.get() + 1;
        self.index_read.set(read);
        if self.state.borrow().status == DiscoverStatus::Idle {
            self.patch(|state| state.status = DiscoverStatus::Loading);
        }
        let answer = self.remote.list_indexes().await;
        if self.disposed.get() || read != self.index_read.get() {
            return;
        }
        // Changes can start a newer source read during Retry; only the current
        // read settles the notice and it honors the same minimum time.
        let retry = self.source_retry.borrow().clone();
        let retried = retry.is_some();
        if let Some(delay) = retry {
            delay.await;
            if self.disposed.get() || read != self.index_read.get() {
                return;
            }
            self.source_retry.replace(None);
        }
        let indexes = match answer {
            Ok(indexes) => indexes,
            Err(_) => {
                self.patch(|state| state.status = DiscoverStatus::Error);
                if retried {
                    (self.retry_feedback.failed)("sourcesFailed");
                }
                return;
            }
        };
        let previous = self.state.borrow().selected.clone();
        let select_added = self.select_added.get();
        let selected = if select_added && !indexes.is_empty() {
            indexes.last().map(|index| index.url.clone())
        } else if previous.is_some()
            && indexes
                .iter()
                .any(|index| Some(&index.url) == previous.as_ref())
        {
            previous.clone()
        } else {
            indexes.first().map(|index| index.url.clone())
        };
        self.select_added.set(false);
        let empty = indexes.is_empty();
        let selection_changed = selected != previous;
        if selection_changed {
            self.invalidate_listing();
        }
        self.patch(|state| {
            state.status = DiscoverStatus::Ready;
            state.indexes = indexes;
            state.selected = selected.clone();
            if selection_changed {
                state.listing = None;
            }
            if empty {
                state.editing = false;
            }
        });
        let needs_listing = self.state.borrow().listing.is_none();
        if let Some(url) = selected.filter(|_| needs_listing) {
            let this = Rc::clone(self);
            // Run after the patches settle; the read is independent work.
            self.detach(async move { this.load(url, initial_query(), PAGE_SIZE, false, None).await });
        }
    }

    /**
     * Load the first `count` results of a query in pages the Host accepts,
     * replacing the shown results at once. Later pages pin the first page's
     * document; when the Host answers from a replaced document the read
     * restarts once, and fails if the document is replaced again. The index's
     * undeclared ids leave the query.
     */
    async fn load(
        self: &Rc<Self>,
        url: String,
        query: DiscoverQuery,
        count: u64,
        refresh: bool,
        retry: Option<RetryDelay>,
    ) {
        if self.disposed.get() || self.state.borrow().selected.as_deref() != Some(url.as_str()) {
            return;
        }
        let read = self.invalidate_listing();
        let current_listing = self.state.borrow().listing.clone();
        let (kept, answered, previous_failure) = match current_listing {
            Some(listing) if listing.url == url => (listing.value, listing.answered, listing.failure),
            _ => (None, None, None),
        };
        self.patch(|state| {
            state.listing = Some(ListingState {
                url: url.clone(),
                query: query.clone(),
                status: ListingStatus::Loading,
                value: kept.clone(),
                answered: answered.clone(),
                failure: previous_failure.filter(|_| retry.is_some()),
            });
        });
        let fail = |controller: &Rc<Self>, failure: ListingFailure| -> ListingState {
            controller.failed.replace(Some(FailedRead::Load {
                url: url.clone(),
                query: query.clone(),
                count,
                refresh,
            }));
            ListingState {
                url: url.clone(),
                query: query.clone(),
                status: ListingStatus::Error,
                value: kept.clone(),
                answered: answered.clone(),
                failure: Some(failure),
            }
        };
        let mut value: Option<MarketSearchResult> = None;
        let mut restarted = false;
        while value
            .as_ref()
            .is_none_or(|v| (v.entries.len() as u64) < count && v.next_offset.is_some())
        {
            let offset = value.as_ref().map_or(0, |v| v.entries.len() as u64);
            let limit = (count - offset).min(MAX_PAGE);
            let fetched_at = value.as_ref().map(|v| v.fetched_at);
            let answer = self
                .page(
                    &url,
                    &query,
                    offset,
                    limit,
                    fetched_at,
                    refresh && value.is_none() && !restarted,
                )
                .await;
            if !self.listing_current(read) {
                return;
            }
            let page = match answer {
                Ok(page) => page,
                Err(failure) => {
                    if self.hold_listing_retry(read, &retry).await {
                        let listing = fail(self, listing_failure(&failure));
                        self.settle(&url, listing, Some(Err(&failure)), retry.is_some());
                    }
                    return;
                }
            };
            if value.is_none() || Some(page.fetched_at) == value.as_ref().map(|v| v.fetched_at) {
                value = Some(match value {
                    None => page,
                    Some(previous) => MarketSearchResult {
                        entries: previous.entries.into_iter().chain(page.entries).collect(),
                        ..page
                    },
                });
            } else if restarted {
                if self.hold_listing_retry(read, &retry).await {
                    let listing = fail(self, ListingFailure::Changed);
                    self.settle(&url, listing, None, retry.is_some());
                }
                return;
            } else {
                restarted = true;
                value = None;
            }
        }
        let value = value.expect("the loop settles at least one page");
        if let Some(declared) = declared_query(&query, &value.metadata) {
            Box::pin(self.load(url, declared, count, false, retry)).await;
            return;
        }
        if !self.hold_listing_retry(read, &retry).await {
            return;
        }
        self.settle(
            &url,
            ListingState {
                url: url.clone(),
                query: query.clone(),
                status: ListingStatus::Ready,
                value: Some(value.clone()),
                answered: Some(query),
                failure: None,
            },
            Some(Ok(&value)),
            false,
        );
    }

    /// Load the page after the shown results; a replaced document reloads
    /// them from the first page.
    async fn load_more(self: &Rc<Self>, retry: Option<RetryDelay>) {
        let listing = self.state.borrow().listing.clone();
        let Some(listing) = listing else { return };
        let expected = if retry.is_some() {
            ListingStatus::More
        } else {
            ListingStatus::Ready
        };
        if self.disposed.get() || listing.status != expected {
            return;
        }
        if listing.answered.as_ref() != Some(&listing.query) {
            return;
        }
        let Some(value) = listing.value.clone() else {
            return;
        };
        if value.next_offset.is_none() {
            return;
        }
        let url = listing.url.clone();
        let query = listing.query.clone();
        let read = self.invalidate_listing();
        self.patch(|state| {
            state.listing = Some(ListingState {
                status: ListingStatus::More,
                failure: listing.failure.filter(|_| retry.is_some()),
                ..listing.clone()
            });
        });
        let answer = self
            .page(
                &url,
                &query,
                value.entries.len() as u64,
                PAGE_SIZE,
                Some(value.fetched_at),
                false,
            )
            .await;
        if !self.listing_current(read) {
            return;
        }
        let page = match answer {
            Ok(page) => page,
            Err(failure) => {
                if self.hold_listing_retry(read, &retry).await {
                    self.failed.replace(Some(FailedRead::LoadMore));
                    let next = ListingState {
                        status: ListingStatus::Error,
                        failure: Some(listing_failure(&failure)),
                        ..listing
                    };
                    self.settle(&url, next, Some(Err(&failure)), retry.is_some());
                }
                return;
            }
        };
        if page.fetched_at != value.fetched_at {
            let count = value.entries.len() as u64 + PAGE_SIZE;
            self.load(url, query, count, false, retry).await;
            return;
        }
        if !self.hold_listing_retry(read, &retry).await {
            return;
        }
        let next_value = MarketSearchResult {
            entries: value.entries.into_iter().chain(page.entries).collect(),
            ..page
        };
        self.settle(
            &url,
            ListingState {
                status: ListingStatus::Ready,
                value: Some(next_value.clone()),
                failure: None,
                ..listing
            },
            Some(Ok(&next_value)),
            false,
        );
    }

    async fn page(
        &self,
        url: &str,
        query: &DiscoverQuery,
        offset: u64,
        limit: u64,
        fetched_at: Option<u64>,
        refresh: bool,
    ) -> Result<MarketSearchResult, RemoteFailure> {
        self.remote
            .search(
                url,
                MarketQuery {
                    text: if query.text.trim().is_empty() {
                        None
                    } else {
                        Some(query.text.clone())
                    },
                    category: query.category.clone(),
                    labels: query.labels.clone(),
                    sort: query.sort.clone(),
                    offset,
                    limit,
                    refresh: if refresh { Some(true) } else { None },
                    fetched_at,
                },
            )
            .await
    }

    /// Publish a settled read and the index title or error it taught about
    /// its source.
    fn settle(
        &self,
        url: &str,
        listing: ListingState,
        answer: Option<Result<&MarketSearchResult, &RemoteFailure>>,
        retried: bool,
    ) {
        let failure = listing.failure;
        self.patch(|state| {
            state.indexes = state
                .indexes
                .iter()
                .map(|index| {
                    if index.url != url {
                        return index.clone();
                    }
                    match answer {
                        Some(Err(failure)) => MarketIndexSummary {
                            error: Some(failure.message.clone()),
                            ..index.clone()
                        },
                        Some(Ok(value)) => MarketIndexSummary {
                            url: index.url.clone(),
                            title: Some(value.title.clone()),
                            description: value.description.clone(),
                            error: None,
                        },
                        None => index.clone(),
                    }
                })
                .collect();
            state.listing = Some(listing);
        });
        if retried && let Some(failure) = failure {
            (self.retry_feedback.failed)(failure.key());
        }
    }

    async fn save_sources(
        self: &Rc<Self>,
        urls: Vec<String>,
        adding: Option<SourceKind>,
        removed: Option<String>,
    ) {
        if self.state.borrow().saving {
            return;
        }
        self.patch(|state| {
            state.saving = true;
            state.source_failure = None;
        });
        let answer = self.remote.set_indexes(urls).await;
        if self.disposed.get() {
            return;
        }
        if let Err(failure) = answer {
            self.select_added.set(false);
            let failure = source_failure(&failure, adding);
            self.patch(|state| {
                state.saving = false;
                state.source_failure = Some(failure);
            });
            return;
        }
        if let Some(url) = removed {
            let selected = self.state.borrow().selected.as_deref() == Some(url.as_str());
            if selected {
                self.invalidate_listing();
            }
            self.patch(|state| {
                state.indexes.retain(|index| index.url != url);
                if selected {
                    state.selected = None;
                    state.listing = None;
                }
            });
        }
        self.load_indexes().await;
        if self.disposed.get() {
            return;
        }
        self.patch(|state| {
            state.saving = false;
            if adding.is_some() {
                state.draft = String::new();
                state.source_options = SourceOptions::default();
            }
        });
    }
}

/// WHATWG percent-encoding of one query value, as `encodeURIComponent` writes
/// it.
fn urlencoding_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Resolve market text in the current language with the manifest fallback.
pub fn resolve_text(text: &super::model::LocalizedText, language: &str) -> String {
    text.resolve(language)
}
