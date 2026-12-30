//! Unit tests of the Discover port: Git source syntax, presentation helpers,
//! copy resolution, and the controller's paging/source-edit state machine
//! against an in-memory Remote facade.

use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    collections::BTreeMap,
    future::poll_fn,
    rc::Rc,
    sync::Arc,
    task::{Poll, Wake, Waker},
    time::Duration,
};

use super::{
    git_source::{
        git_market_index_source, is_git_market_index_source_address, parse_git_market_index_source,
    },
    locales,
    model::{
        LocalizedText, MarketCompatibility, MarketDeclaration, MarketIndexMetadata,
        MarketIndexSummary, MarketInstallTarget, MarketInstallation, MarketInstallationStatus,
        MarketListingEntry, MarketListingVersion, MarketQuery, MarketSearchResult, MarketSort,
        MarketSource, MarketVersion, PluginDetail, RemoteFailure, SortDirection,
    },
    presentation::{
        DiscoverQuery, SourceFact, declared_query, index_label, index_menu_items, initial_query,
        prerelease, presented_version, source_facts, unfiltered, update_target, with_text,
    },
    store::{
        DetailRequest, DiscoverController, DiscoverStatus, ListingFailure, ListingStatus,
        NpmFileSource, PluginMarketRemote, RegistryProbe, RetryFeedback, SourceFailure, detail_key,
    },
};

#[test]
fn skeleton_pulse_eases_each_segment_and_holds_the_final_opacity() {
    use super::view::skeleton_opacity;

    assert_eq!(skeleton_opacity(0.0), 1.0);
    assert!(skeleton_opacity(0.1) > 0.9);
    assert_eq!(skeleton_opacity(0.4), 0.6);
    assert!(skeleton_opacity(0.5) < 0.7);
    assert_eq!(skeleton_opacity(0.8), 1.0);
    assert_eq!(skeleton_opacity(0.9), 1.0);
    assert_eq!(skeleton_opacity(1.0), 1.0);
}

// ---------------------------------------------------------------------------
// Git source syntax (oracle: plugin-market-index/tests/source.spec.ts).
// ---------------------------------------------------------------------------

#[test]
fn identifies_git_repository_addresses() {
    let cases: &[(&str, bool)] = &[
        (
            "https://raw.githubusercontent.com/team/plugins/main/index.json",
            false,
        ),
        ("https://cdn.example/plugins.json", false),
        ("https://github.com/team/plugins.json", true),
        ("https://git.example/team/plugins.git", true),
        ("ssh://git@git.example:2222/team/plugins.git", true),
        ("git@github.com:team/plugins.git", true),
        ("git+https://git.example/team/plugins", true),
        ("https://git.example/team/plugins", false),
        (
            "https://github.com/team/plugins/blob/main/index.json",
            false,
        ),
        ("file:///tmp/index.json", false),
        ("not an address", false),
    ];
    for (address, git) in cases {
        assert_eq!(
            is_git_market_index_source_address(address),
            *git,
            "{address}"
        );
    }
}

#[test]
fn canonicalizes_git_source_options() {
    let source = git_market_index_source(
        "git@github.com:team/plugins",
        Some("market/index.json"),
        Some("release/stable"),
    )
    .expect("valid source");
    let parsed = parse_git_market_index_source(&source).expect("parses");
    assert_eq!(
        parsed.url,
        "git+ssh://git@github.com/team/plugins.git?path=market%2Findex.json&ref=release%2Fstable"
    );
    assert_eq!(parsed.repository, "ssh://git@github.com/team/plugins.git");
    assert_eq!(parsed.path, "market/index.json");
    assert_eq!(parsed.git_ref.as_deref(), Some("release/stable"));

    assert_eq!(
        git_market_index_source("https://github.com/team/plugins/", Some("index.json"), None)
            .expect("valid"),
        "git+https://github.com/team/plugins.git"
    );
    let unicode_ref = git_market_index_source(
        "https://github.com/team/plugins",
        None,
        Some("发布@staging"),
    )
    .expect("valid");
    assert_eq!(
        parse_git_market_index_source(&unicode_ref)
            .expect("parses")
            .git_ref
            .as_deref(),
        Some("发布@staging")
    );
    let sha = "A".repeat(40);
    let sha_source = git_market_index_source("https://github.com/team/plugins", None, Some(&sha))
        .expect("valid");
    assert_eq!(
        parse_git_market_index_source(&sha_source)
            .expect("parses")
            .git_ref
            .as_deref(),
        Some("a".repeat(40).as_str())
    );
}

#[test]
fn rejects_unsupported_git_index_addresses() {
    let cases = [
        "git+http://git.example/team/plugins",
        "git+https://user:token@git.example/team/plugins",
        "git+ssh://git:token@git.example/team/plugins",
        "git+https://github.com/team/plugins/blob/main/index.json",
        "git+https://git.example/team/plugins?token=secret",
        "git+https://git.example/team/plugins?path=..%2Findex.json",
        "git+https://git.example/team/plugins?ref=main%3Arefs%2Fheads%2Fother",
        "git+https://git.example/team/plugins?ref=main&ref=other",
        "git+https://git.example/team/plugins?ref=-main",
        "git+https://git.example/",
    ];
    for address in cases {
        assert!(parse_git_market_index_source(address).is_err(), "{address}");
    }
}

// ---------------------------------------------------------------------------
// Copy resolution.
// ---------------------------------------------------------------------------

#[test]
fn interpolates_copy() {
    assert_eq!(
        locales::message(
            "en",
            "installVersionTitle",
            &[("name", "Alpha"), ("version", "1.0.0")]
        ),
        "Install Alpha 1.0.0"
    );
    assert_eq!(locales::message("zh", "install", &[]), "安装");
    // Locale tags resolve by primary subtag.
    assert_eq!(locales::message("zh-CN", "install", &[]), "安装");
    // Unknown keys render as the key.
    assert_eq!(locales::message("en", "notAKey", &[]), "notAKey");
    // Missing values leave the hole.
    assert_eq!(
        locales::message("en", "installTitle", &[]),
        "Install {name}"
    );
}

// ---------------------------------------------------------------------------
// Presentation helpers.
// ---------------------------------------------------------------------------

fn localized(text: &str) -> LocalizedText {
    LocalizedText::Plain(text.to_owned())
}

fn version(version: &str, update: bool, compatible: bool) -> MarketListingVersion {
    MarketListingVersion {
        version: MarketVersion {
            version: version.to_owned(),
            publish_timestamp: 1_700_000_000,
            source: MarketSource::Npm { registry: None },
            engines: Default::default(),
        },
        install: MarketInstallTarget {
            spec: format!("plugin@{version}"),
            registry: None,
        },
        compatibility: if compatible {
            MarketCompatibility::compatible()
        } else {
            MarketCompatibility::incompatible("1.0.0", BTreeMap::new(), false)
        },
        update,
    }
}

fn entry(
    name: &str,
    versions: Vec<MarketListingVersion>,
    default: Option<&str>,
) -> MarketListingEntry {
    MarketListingEntry {
        name: name.to_owned(),
        title: None,
        description: None,
        icon: None,
        author: None,
        homepage: None,
        repository: None,
        metadata: Default::default(),
        versions,
        default_version: default.map(str::to_owned),
        installation: MarketInstallation {
            status: MarketInstallationStatus::NotInstalled,
            installed_version: None,
        },
    }
}

#[test]
fn with_text_flips_index_and_relevance_order() {
    let query = initial_query();
    let typed = with_text(&query, "abc");
    assert_eq!(typed.sort, MarketSort::Relevance);
    let blanked = with_text(&typed, "");
    assert_eq!(blanked.sort, MarketSort::Index);
    // An order chosen while text is present stays.
    let typed = with_text(&query, "abc");
    let chosen = DiscoverQuery {
        sort: MarketSort::Published {
            direction: SortDirection::Desc,
        },
        ..typed
    };
    let still = with_text(&chosen, "");
    assert_eq!(
        still.sort,
        MarketSort::Published {
            direction: SortDirection::Desc
        }
    );
}

#[test]
fn declared_query_drops_undeclared_ids() {
    let metadata = MarketIndexMetadata {
        categories: BTreeMap::from([(
            "cats".to_owned(),
            MarketDeclaration {
                title: localized("Cats"),
            },
        )]),
        labels: BTreeMap::from([(
            "x".to_owned(),
            MarketDeclaration {
                title: localized("X"),
            },
        )]),
        sort_keys: BTreeMap::new(),
    };
    let query = DiscoverQuery {
        text: String::new(),
        category: Some("cats".to_owned()),
        labels: vec!["x".to_owned()],
        sort: MarketSort::Index,
    };
    assert!(
        declared_query(&query, &metadata).is_none(),
        "unchanged query returns None"
    );
    let stale = DiscoverQuery {
        category: Some("dogs".to_owned()),
        labels: vec!["x".to_owned(), "y".to_owned()],
        ..query.clone()
    };
    let reduced = declared_query(&stale, &metadata).expect("reduced");
    assert_eq!(reduced.category, None);
    assert_eq!(reduced.labels, vec!["x".to_owned()]);
}

#[test]
fn presented_version_prefers_the_default() {
    let presented = entry(
        "plugin",
        vec![version("2.0.0", false, true), version("1.0.0", false, true)],
        Some("1.0.0"),
    );
    assert_eq!(presented_version(&presented).version.version, "1.0.0");
    let no_default = entry("plugin", vec![version("2.0.0", false, true)], None);
    assert_eq!(presented_version(&no_default).version.version, "2.0.0");
}

#[test]
fn source_facts_describe_npm_and_git() {
    let npm = version("1.0.0", false, true);
    let facts = source_facts("plugin", &npm);
    assert_eq!(facts, vec![SourceFact::Package("plugin@1.0.0".to_owned())]);
    let mut git = version("1.0.0", false, true);
    git.version.source = MarketSource::Git {
        url: "https://git.example/repo".to_owned(),
        commit: "a".repeat(40),
        path: Some("pkg".to_owned()),
    };
    let facts = source_facts("plugin", &git);
    assert_eq!(facts.len(), 3);
    assert_eq!(facts[0].key(), "factRepository");
    assert_eq!(facts[2], SourceFact::Directory("pkg".to_owned()));
}

#[test]
fn prerelease_detection_matches_semver_shape() {
    assert!(prerelease("1.0.0-alpha.1"));
    assert!(!prerelease("1.0.0"));
    assert!(!prerelease("1.0.0+build-1"));
}

#[test]
fn update_target_prefers_presented_then_stable() {
    let mut target_entry = entry(
        "plugin",
        vec![
            version("3.0.0-rc.1", true, true),
            version("2.0.0", true, true),
            version("1.0.0", false, true),
        ],
        Some("1.0.0"),
    );
    target_entry.installation.installed_version = Some("1.0.0".to_owned());
    // The presented 1.0.0 is not an update; the newest stable update is 2.0.0.
    assert_eq!(
        update_target(&target_entry).map(|v| v.version.version.as_str()),
        Some("2.0.0")
    );
    // When the presented version updates, it wins.
    let mut target_entry = entry(
        "plugin",
        vec![version("2.0.0", true, true), version("1.0.0", false, true)],
        Some("2.0.0"),
    );
    target_entry.installation.installed_version = Some("1.0.0".to_owned());
    assert_eq!(
        update_target(&target_entry).map(|v| v.version.version.as_str()),
        Some("2.0.0")
    );
}

#[test]
fn unfiltered_means_blank_text_and_no_filters() {
    assert!(unfiltered(&initial_query()));
    let typed = with_text(&initial_query(), "x");
    assert!(!unfiltered(&typed));
}

#[test]
fn index_label_prefers_title_then_host() {
    let titled = MarketIndexSummary {
        url: "https://example.com/index.json".to_owned(),
        title: Some(localized("Market")),
        description: None,
        error: None,
    };
    assert_eq!(index_label(&titled, |text| text.resolve("en")), "Market");
    let bare = MarketIndexSummary {
        url: "https://example.com/index.json".to_owned(),
        title: None,
        description: None,
        error: None,
    };
    assert_eq!(index_label(&bare, |text| text.resolve("en")), "example.com");
    let broken = MarketIndexSummary {
        url: "not a url".to_owned(),
        title: None,
        description: None,
        error: None,
    };
    assert_eq!(index_label(&broken, |text| text.resolve("en")), "not a url");
}

#[test]
fn index_menu_items_disambiguate_github_duplicates() {
    let indexes = vec![
        MarketIndexSummary {
            url: "git+https://github.com/team/plugins.git?path=a%2Findex.json".to_owned(),
            title: None,
            description: None,
            error: None,
        },
        MarketIndexSummary {
            url: "git+https://github.com/team/plugins.git?path=b%2Findex.json".to_owned(),
            title: None,
            description: None,
            error: None,
        },
    ];
    let items = index_menu_items(&indexes, |text| text.resolve("en"));
    assert_eq!(items.len(), 2);
    assert!(
        items[0].label.starts_with("github:team/plugins · "),
        "{}",
        items[0].label
    );
    assert!(
        items[0].label.ends_with("HEAD:a/index.json"),
        "{}",
        items[0].label
    );
    assert!(
        items[1].label.ends_with("HEAD:b/index.json"),
        "{}",
        items[1].label
    );
}

#[test]
fn detail_key_is_the_oracle_json_shape() {
    let request = DetailRequest {
        url: "https://example.com/index.json".to_owned(),
        name: "plugin".to_owned(),
        version: "1.0.0".to_owned(),
        npm: true,
    };
    assert_eq!(
        detail_key(&request, "en"),
        r#"["en",{"url":"https://example.com/index.json","name":"plugin","version":"1.0.0","npm":true}]"#
    );
}

// ---------------------------------------------------------------------------
// Controller, driven by an in-memory Remote.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct FakeRemote {
    indexes: Rc<RefCell<Vec<MarketIndexSummary>>>,
    index_reads: Rc<Cell<usize>>,
    list_failure: Rc<Cell<bool>>,
    set_indexes_answers: Rc<RefCell<Vec<Result<(), RemoteFailure>>>>,
    search_handler:
        Rc<RefCell<Box<dyn Fn(&MarketQuery) -> Result<MarketSearchResult, RemoteFailure>>>>,
    searches: Rc<RefCell<Vec<MarketQuery>>>,
    search_waiting: Rc<Cell<bool>>,
}

impl FakeRemote {
    fn new(indexes: Vec<MarketIndexSummary>) -> Self {
        Self {
            indexes: Rc::new(RefCell::new(indexes)),
            index_reads: Rc::default(),
            list_failure: Rc::default(),
            set_indexes_answers: Rc::new(RefCell::new(Vec::new())),
            search_handler: Rc::new(RefCell::new(Box::new(|_| {
                Err(RemoteFailure::new("test/unused", "unused"))
            }))),
            searches: Rc::new(RefCell::new(Vec::new())),
            search_waiting: Rc::default(),
        }
    }
}

#[dsh_prelude::async_trait(?Send)]
impl PluginMarketRemote for FakeRemote {
    async fn list_indexes(&self) -> Result<Vec<MarketIndexSummary>, RemoteFailure> {
        self.index_reads.set(self.index_reads.get() + 1);
        if self.list_failure.get() {
            Err(RemoteFailure::new("test/indexes", "could not list sources"))
        } else {
            Ok(self.indexes.borrow().clone())
        }
    }

    async fn search(
        &self,
        _url: &str,
        query: MarketQuery,
    ) -> Result<MarketSearchResult, RemoteFailure> {
        self.searches.borrow_mut().push(query.clone());
        poll_fn(|_| match self.search_waiting.get() {
            true => Poll::Pending,
            false => Poll::Ready(()),
        })
        .await;
        (self.search_handler.borrow())(&query)
    }

    async fn set_indexes(&self, urls: Vec<String>) -> Result<(), RemoteFailure> {
        if let Some(answer) = self.set_indexes_answers.borrow_mut().pop() {
            return answer;
        }
        self.indexes.replace(
            urls.into_iter()
                .map(|url| MarketIndexSummary {
                    url,
                    title: None,
                    description: None,
                    error: None,
                })
                .collect(),
        );
        Ok(())
    }

    async fn read_entry_detail(
        &self,
        _url: &str,
        _name: &str,
        _version: &str,
        _language: &str,
        _refresh: bool,
        _npm_file_sources: &[NpmFileSource],
    ) -> Result<PluginDetail, RemoteFailure> {
        Ok(PluginDetail::None)
    }
}

struct FakeProbe;

#[dsh_prelude::async_trait(?Send)]
impl RegistryProbe for FakeProbe {
    async fn fastest(&self) -> Result<String, RemoteFailure> {
        Ok("https://registry.npmjs.org/".to_owned())
    }
}

/// A minimal single-threaded executor: queued tasks run to completion in
/// spawn order inside `run`, re-polling until every task finishes.
struct TestSpawn {
    queue: RefCell<Vec<std::pin::Pin<Box<dyn Future<Output = ()>>>>>,
}

impl TestSpawn {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            queue: RefCell::new(Vec::new()),
        })
    }

    fn spawn_slot(self: &Rc<Self>) -> super::store::Spawn {
        let this = Rc::clone(self);
        Rc::new(move |future| this.queue.borrow_mut().push(future))
    }

    fn run(&self) {
        struct Noop;
        impl Wake for Noop {
            fn wake(self: Arc<Self>) {}
        }
        let waker = Waker::from(Arc::new(Noop));
        let mut context = std::task::Context::from_waker(&waker);
        // In-memory answers never pend; a bounded drain covers re-spawns.
        for _ in 0..1024 {
            let task = self.queue.borrow_mut().pop();
            let Some(mut task) = task else { return };
            if task.as_mut().poll(&mut context).is_pending() {
                panic!("test read pended without settling");
            }
        }
        panic!("test reads did not settle within the poll bound");
    }

    fn tick(&self) {
        struct Noop;
        impl Wake for Noop {
            fn wake(self: Arc<Self>) {}
        }
        let waker = Waker::from(Arc::new(Noop));
        let mut context = std::task::Context::from_waker(&waker);
        let queued = self.queue.take();
        for mut task in queued {
            if task.as_mut().poll(&mut context).is_pending() {
                self.queue.borrow_mut().push(task);
            }
        }
    }
}

fn result(
    url: &str,
    fetched_at: u64,
    entries: usize,
    total: u64,
    next_offset: Option<u64>,
) -> MarketSearchResult {
    MarketSearchResult {
        url: url.to_owned(),
        title: localized("Market"),
        description: None,
        metadata: MarketIndexMetadata {
            categories: BTreeMap::from([(
                "cats".to_owned(),
                MarketDeclaration {
                    title: localized("Cats"),
                },
            )]),
            labels: BTreeMap::from([(
                "x".to_owned(),
                MarketDeclaration {
                    title: localized("X"),
                },
            )]),
            sort_keys: BTreeMap::new(),
        },
        fetched_at,
        entries: (0..entries)
            .map(|i| {
                entry(
                    &format!("plugin-{i}"),
                    vec![version("1.0.0", false, true)],
                    Some("1.0.0"),
                )
            })
            .collect(),
        total,
        next_offset,
    }
}

fn controller_with(
    remote: FakeRemote,
) -> (
    Rc<DiscoverController<FakeRemote, FakeProbe>>,
    Rc<TestSpawn>,
    FakeRemote,
) {
    let spawn = TestSpawn::new();
    let handle = remote.clone();
    let controller = DiscoverController::new(
        remote,
        FakeProbe,
        || "https://app.example/".to_owned(),
        spawn.spawn_slot(),
        RetryFeedback {
            wait: Rc::new(|_| Box::pin(std::future::ready(()))),
            failed: Rc::new(|_| {}),
        },
        || {},
    );
    (controller, spawn, handle)
}

const RETRY_URL: &str = "https://example.com/retry.json";

#[derive(Default)]
struct RetryHarness {
    delays: RefCell<Vec<(Duration, Rc<Cell<bool>>)>>,
    notices: RefCell<Vec<&'static str>>,
}

impl RetryHarness {
    fn release_delay(&self) {
        let delays = self.delays.borrow();
        let (duration, elapsed) = delays.last().expect("retry scheduled a delay");
        assert_eq!(*duration, Duration::from_millis(400));
        elapsed.set(true);
    }
}

fn retry_harness() -> (
    Rc<DiscoverController<FakeRemote, FakeProbe>>,
    Rc<TestSpawn>,
    FakeRemote,
    Rc<RetryHarness>,
) {
    let fake = FakeRemote::new(vec![MarketIndexSummary {
        url: RETRY_URL.into(),
        title: None,
        description: None,
        error: None,
    }]);
    let spawn = TestSpawn::new();
    let retry = Rc::new(RetryHarness::default());
    let delays = retry.clone();
    let notices = retry.clone();
    let controller = DiscoverController::new(
        fake.clone(),
        FakeProbe,
        || "https://app.example/".to_owned(),
        spawn.spawn_slot(),
        RetryFeedback {
            wait: Rc::new(move |duration| {
                let elapsed = Rc::new(Cell::new(false));
                delays.delays.borrow_mut().push((duration, elapsed.clone()));
                Box::pin(poll_fn(move |_| match elapsed.get() {
                    true => Poll::Ready(()),
                    false => Poll::Pending,
                }))
            }),
            failed: Rc::new(move |key| notices.notices.borrow_mut().push(key)),
        },
        || {},
    );
    (controller, spawn, fake, retry)
}

#[test]
fn retry_keeps_the_listing_failure_until_the_read_and_minimum_delay_end() {
    let (controller, spawn, remote, retry) = retry_harness();
    controller.ensure();
    spawn.run();
    let snapshot = || controller.state().listing.unwrap();
    assert_eq!(snapshot().failure, Some(ListingFailure::Fetch));
    assert!(retry.notices.borrow().is_empty());

    remote.search_waiting.set(true);
    controller.retry(RETRY_URL);
    controller.retry(RETRY_URL);
    assert_eq!(snapshot().status, ListingStatus::Loading);
    assert_eq!(snapshot().failure, Some(ListingFailure::Fetch));
    spawn.tick();
    assert_eq!(remote.searches.borrow().len(), 2);
    controller.retry(RETRY_URL);
    controller.refresh();
    retry.release_delay();
    spawn.tick();
    assert_eq!(remote.searches.borrow().len(), 2);
    assert_eq!(snapshot().status, ListingStatus::Loading, "the slow read is still pending");
    assert!(retry.notices.borrow().is_empty());

    remote.search_waiting.set(false);
    drop(remote.search_handler.replace(Box::new(|_| {
        Err(RemoteFailure::new("plugin-market/invalid-index", "bad fixture"))
    })));
    spawn.run();
    assert_eq!(snapshot().status, ListingStatus::Error);
    assert_eq!(snapshot().failure, Some(ListingFailure::Invalid));
    assert_eq!(&*retry.notices.borrow(), &["readInvalid"]);

    drop(remote.search_handler.replace(Box::new(|_| Ok(result(RETRY_URL, 1, 1, 1, None)))));
    controller.retry(RETRY_URL);
    spawn.tick();
    assert_eq!(snapshot().failure, Some(ListingFailure::Invalid), "hold even a fast success");
    assert_eq!(snapshot().status, ListingStatus::Loading);
    retry.release_delay();
    spawn.run();
    assert_eq!(snapshot().status, ListingStatus::Ready);
    assert_eq!(snapshot().failure, None);
    assert_eq!(snapshot().value.unwrap().total, 1);
    assert_eq!(&*retry.notices.borrow(), &["readInvalid"]);
}

#[test]
fn retry_keeps_the_sources_notice_and_only_manual_failure_reports_feedback() {
    let (controller, spawn, remote, retry) = retry_harness();
    remote.list_failure.set(true);
    controller.ensure();
    spawn.run();
    assert_eq!(controller.state().status, DiscoverStatus::Error);
    assert!(retry.notices.borrow().is_empty());

    controller.reload();
    controller.reload();
    spawn.tick();
    assert_eq!(controller.state().status, DiscoverStatus::Retrying);
    assert_eq!(remote.index_reads.get(), 2);
    assert!(retry.notices.borrow().is_empty());
    controller.sources_changed();
    spawn.tick();
    assert_eq!(controller.state().status, DiscoverStatus::Retrying);
    assert_eq!(remote.index_reads.get(), 3, "the current read follows the Host change");
    retry.release_delay();
    spawn.run();
    assert_eq!(controller.state().status, DiscoverStatus::Error);
    assert_eq!(&*retry.notices.borrow(), &["sourcesFailed"]);

    remote.list_failure.set(false);
    controller.reload();
    spawn.tick();
    assert_eq!(controller.state().status, DiscoverStatus::Retrying);
    retry.release_delay();
    spawn.run();
    assert_eq!(controller.state().status, DiscoverStatus::Ready);
    assert_eq!(controller.state().selected.as_deref(), Some(RETRY_URL));
    assert_eq!(&*retry.notices.borrow(), &["sourcesFailed"]);
}

#[test]
fn retrying_the_next_page_keeps_results_when_the_document_is_replaced() {
    let (controller, spawn, remote, retry) = retry_harness();
    const FIRST_PAGE: u64 = super::store::PAGE_SIZE;
    const TOTAL: u64 = FIRST_PAGE + 1;
    drop(remote.search_handler.replace(Box::new(|query| {
        if query.offset == 0 {
            Ok(result(RETRY_URL, 1, FIRST_PAGE as usize, TOTAL, Some(FIRST_PAGE)))
        } else {
            Err(RemoteFailure::new("test/page", "next page failed"))
        }
    })));
    controller.ensure();
    spawn.run();
    controller.more();
    spawn.run();
    let listing = controller.state().listing.unwrap();
    assert_eq!(listing.failure, Some(ListingFailure::Fetch));
    assert_eq!(listing.value.unwrap().entries.len(), FIRST_PAGE as usize);

    drop(remote.search_handler.replace(Box::new(|query| {
        Ok(result(RETRY_URL, 2, if query.offset == 0 { TOTAL as usize } else { 1 }, TOTAL, None))
    })));
    controller.retry(RETRY_URL);
    assert_eq!(controller.state().listing.unwrap().status, ListingStatus::More);
    spawn.tick();
    let listing = controller.state().listing.unwrap();
    assert_eq!(listing.status, ListingStatus::Loading);
    assert_eq!(listing.failure, Some(ListingFailure::Fetch));
    assert_eq!(listing.value.unwrap().entries.len(), FIRST_PAGE as usize);
    retry.release_delay();
    spawn.run();
    let listing = controller.state().listing.unwrap();
    assert_eq!(listing.status, ListingStatus::Ready);
    assert_eq!(listing.failure, None);
    assert_eq!(listing.value.unwrap().entries.len(), TOTAL as usize);
    let offsets: Vec<_> = remote.searches.borrow().iter().map(|query| query.offset).collect();
    assert_eq!(offsets, [0, FIRST_PAGE, FIRST_PAGE, 0]);
    assert!(retry.notices.borrow().is_empty());
}

#[test]
fn removing_a_source_drops_its_retry_notice_and_late_result() {
    let (controller, spawn, remote, retry) = retry_harness();
    controller.ensure();
    spawn.run();
    controller.retry(RETRY_URL);
    // The error reply arrives, but is held for the rest of the busy interval.
    spawn.tick();
    assert!(controller.state().listing.unwrap().failure.is_some());

    controller.remove_source(RETRY_URL);
    spawn.tick();
    assert!(controller.state().listing.is_none());
    assert!(controller.state().indexes.is_empty());
    controller.retry(RETRY_URL);
    retry.release_delay();
    spawn.run();
    assert!(controller.state().listing.is_none());
    assert!(retry.notices.borrow().is_empty());
    assert_eq!(remote.searches.borrow().len(), 2);
}

#[test]
fn ensure_loads_indexes_and_selects_the_first() {
    let remote = FakeRemote::new(vec![MarketIndexSummary {
        url: "https://example.com/index.json".to_owned(),
        title: None,
        description: None,
        error: None,
    }]);
    drop(remote.search_handler.replace(Box::new(|query| {
        Ok(result(
            "https://example.com/index.json",
            1,
            (query.limit).min(3) as usize,
            3,
            None,
        ))
    })));
    let (controller, spawn, _remote) = controller_with(remote);
    assert_eq!(controller.state().status, DiscoverStatus::Idle);
    controller.ensure();
    spawn.run();
    let state = controller.state();
    assert_eq!(state.status, DiscoverStatus::Ready);
    assert_eq!(
        state.selected.as_deref(),
        Some("https://example.com/index.json")
    );
    let listing = state.listing.expect("listing");
    assert_eq!(listing.status, ListingStatus::Ready);
    assert_eq!(listing.value.as_ref().map(|v| v.entries.len()), Some(3));
}

#[test]
fn load_pages_until_count_and_pins_the_document() {
    let remote = FakeRemote::new(vec![MarketIndexSummary {
        url: "https://example.com/index.json".to_owned(),
        title: None,
        description: None,
        error: None,
    }]);
    // 120 total; PAGE_SIZE is 50, and pages pin fetchedAt.
    drop(remote.search_handler.replace(Box::new(|query| {
        let entries = (query.limit).min(120 - query.offset) as usize;
        let next = if query.offset + query.limit < 120 {
            Some(query.offset + query.limit)
        } else {
            None
        };
        Ok(result(
            "https://example.com/index.json",
            7,
            entries,
            120,
            next,
        ))
    })));
    let (controller, spawn, _remote) = controller_with(remote);
    controller.ensure();
    spawn.run();
    let state = controller.state();
    let listing = state.listing.expect("listing");
    assert_eq!(listing.status, ListingStatus::Ready);
    // The first read asks for PAGE_SIZE entries in pages of at most 100.
    assert_eq!(listing.value.as_ref().map(|v| v.entries.len()), Some(50));
}

#[test]
fn search_drops_empty_text_and_forwards_filters() {
    let remote = FakeRemote::new(vec![MarketIndexSummary {
        url: "https://example.com/index.json".to_owned(),
        title: None,
        description: None,
        error: None,
    }]);
    drop(remote.search_handler.replace(Box::new(|query| {
        Ok(result("https://example.com/index.json", 1, 1, 1, None)).map(|mut page| {
            let _ = &query;
            page.next_offset = None;
            page
        })
    })));
    let (controller, spawn, remote) = controller_with(remote);
    controller.ensure();
    spawn.run();
    controller.search(DiscoverQuery {
        text: "  ".to_owned(),
        category: Some("cats".to_owned()),
        labels: vec!["x".to_owned()],
        sort: MarketSort::Index,
    });
    spawn.run();
    let searches = remote.searches.borrow();
    let last = searches.last().expect("a search ran");
    assert_eq!(last.text, None, "whitespace-only text is dropped");
    assert_eq!(last.category.as_deref(), Some("cats"));
    assert_eq!(last.labels, vec!["x".to_owned()]);
}

#[test]
fn add_source_validates_git_and_selects_the_addition() {
    let remote = FakeRemote::new(vec![MarketIndexSummary {
        url: "https://example.com/index.json".to_owned(),
        title: None,
        description: None,
        error: None,
    }]);
    drop(remote.search_handler.replace(Box::new(|_| {
        Ok(result("https://example.com/index.json", 1, 0, 0, None))
    })));
    let (controller, spawn, _remote) = controller_with(remote);
    controller.ensure();
    spawn.run();
    controller.edit_draft("https://github.com/team/plugins");
    controller.add_source();
    spawn.run();
    let state = controller.state();
    assert!(state.source_failure.is_none(), "{:?}", state.source_failure);
    assert_eq!(state.draft, "", "a successful add clears the draft");
    assert_eq!(
        state.selected.as_deref(),
        Some("git+https://github.com/team/plugins.git"),
        "the addition is selected once its list arrives"
    );
}

#[test]
fn add_source_reports_duplicates() {
    let remote = FakeRemote::new(vec![]);
    drop(remote.search_handler.replace(Box::new(|_| {
        Ok(result("https://example.com/index.json", 1, 0, 0, None))
    })));
    remote
        .set_indexes_answers
        .borrow_mut()
        .push(Err(RemoteFailure {
            code: "plugin-market/invalid-index-url".to_owned(),
            message: "duplicate".to_owned(),
            details: dsh_prelude::serde_json::json!({"url": "x", "reason": "duplicate"}),
        }));
    let (controller, spawn, _remote) = controller_with(remote);
    controller.edit_draft("https://example.com/index.json");
    controller.add_source();
    spawn.run();
    let state = controller.state();
    assert_eq!(state.source_failure, Some(SourceFailure::Duplicate));
    assert!(!state.saving);
}

#[test]
fn detail_read_settles_ready_and_key_includes_language() {
    let remote = FakeRemote::new(vec![]);
    let (controller, spawn, _remote) = controller_with(remote);
    let request = DetailRequest {
        url: "https://example.com/index.json".to_owned(),
        name: "plugin".to_owned(),
        version: "1.0.0".to_owned(),
        npm: false,
    };
    controller.load_detail(request.clone(), "en");
    spawn.run();
    let details = controller.details();
    let key = detail_key(&request, "en");
    assert!(matches!(
        details.get(&key),
        Some(super::store::DetailState::Ready(PluginDetail::None))
    ));
}

#[test]
fn detail_image_only_addresses_relative_destinations() {
    let remote = FakeRemote::new(vec![]);
    let (controller, _spawn, _remote) = controller_with(remote);
    let base = |destination: &str| controller.detail_image("doc-id", destination);
    assert_eq!(base("https://cdn.example/x.png"), None);
    assert_eq!(base("//cdn.example/x.png"), None);
    assert_eq!(base("#anchor"), None);
    assert_eq!(base("data:image/png;base64,x"), None);
    let relative = base("images/x.png").expect("relative resolves");
    assert!(
        relative
            .starts_with("https://app.example/api/plugin-market/detail-file?document=doc-id&path="),
        "{relative}"
    );
    assert!(relative.contains("images%2Fx.png"), "{relative}");
}

#[test]
fn collation_orders_display_declarations_by_title_then_id() {
    let declarations = BTreeMap::from([
        (
            "b".to_owned(),
            MarketDeclaration {
                title: localized("Beta"),
            },
        ),
        (
            "a".to_owned(),
            MarketDeclaration {
                title: localized("Beta"),
            },
        ),
        (
            "c".to_owned(),
            MarketDeclaration {
                title: localized("Alpha"),
            },
        ),
    ]);
    let items = super::presentation::display_declarations(
        &declarations,
        |text| text.resolve("en"),
        |a, b| a.cmp(b).then(Ordering::Equal),
    );
    let ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, vec!["c", "a", "b"]);
}
