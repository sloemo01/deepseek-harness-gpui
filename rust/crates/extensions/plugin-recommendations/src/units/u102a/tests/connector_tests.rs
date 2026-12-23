use super::*;

const NAME: &str = "@deepseek-ai/dsh-linear";
#[derive(Default)]
struct Profile {
    installs: Mutex<Vec<InstallRequest>>,
    enables: Mutex<Vec<String>>,
    installed: Mutex<bool>,
}

#[async_trait]
impl Catalog for Profile {
    async fn list_bundles(&self) -> Result<Vec<Bundle>> {
        let mut bundles = vec![Bundle {
            name: connectors::TAB.into(),
            title: None,
            description: None,
            fallback_description: None,
            official: true,
            optional: true,
            missing: false,
            read_only: false,
            error: false,
            enabled: false,
            installed: true,
        }];
        if *self.installed.lock().unwrap() {
            let mut connector = bundles[0].clone();
            connector.name = NAME.into();
            connector.optional = false;
            bundles.push(connector);
        }
        Ok(bundles)
    }
}
impl PluginManager for Profile {
    fn installer(&self) -> Option<&dyn ConnectorInstaller> {
        Some(self)
    }
    fn enable(&self, name: &str) -> Result<BoxFuture<'static, Result<ChangeResult>>> {
        self.enables.lock().unwrap().push(name.into());
        Ok(Box::pin(async {
            Ok(ChangeResult {
                application: Application::Applied,
                error_code: None,
            })
        }))
    }
}
impl ConnectorInstaller for Profile {
    fn runtime_version(&self) -> &str {
        "1.2.3-fixture"
    }
    fn install(
        &self,
        request: InstallRequest,
    ) -> Result<BoxFuture<'static, Result<InstallResult>>> {
        let approved = request.options.get("approvedBuilds").is_some();
        self.installs.lock().unwrap().push(request);
        Ok(Box::pin(async move {
            Ok(InstallResult {
                change: ChangeResult {
                    application: Application::Failed,
                    error_code: approved.then(|| "already-installed".into()),
                },
                package_result_kind: Some("build-blocked".into()),
                pending_builds: vec!["fixture-a".into(), "fixture-b".into()],
            })
        }))
    }
}
fn setup() -> (CardsInMemory, CardId, Arc<Profile>, Recommendations) {
    let profile = Arc::new(Profile::default());
    let cards = CardsInMemory {
        name: NAME.into(),
        root: LiveRoot {
            session_id: "session".into(),
            generation: 1,
        },
        decision: Mutex::new(None),
    };
    (
        cards,
        CardId("card".into()),
        profile.clone(),
        Recommendations::new(profile),
    )
}

#[tokio::test]
async fn only_logged_builds_can_be_approved_and_an_install_race_enables() {
    let (cards, id, profile, service) = setup();
    let root = &cards.root;
    assert!(
        service
            .skill_description()
            .await
            .unwrap()
            .contains("or Linear")
    );
    let skill = service.load_skill().await.unwrap();
    let catalog: Value =
        serde_json::from_str(skill.rsplit_once("## Official plugins\n\n").unwrap().1).unwrap();
    assert_eq!(catalog.as_array().unwrap().len(), 8);
    assert_eq!(catalog[7]["installed"], false);
    assert!(matches!(
        service.describe(&cards, root, &id).await.unwrap(),
        Description::Installable { .. }
    ));
    assert!(matches!(
        service.act(&cards, root, &id, true).await.unwrap(),
        ActionResult::Refused { .. }
    ));
    assert!(profile.enables.lock().unwrap().is_empty());
    service.enable(&cards, root, &id).await.unwrap();
    let failed = cards.decision(root, &id).unwrap();
    assert_eq!(failed.phase, "failed");
    assert_eq!(
        failed.data.unwrap()["pendingBuilds"],
        json!(["fixture-a", "fixture-b"])
    );
    service.act(&cards, root, &id, true).await.unwrap();
    assert_eq!(cards.decision(root, &id).unwrap().phase, "enabled");
    let requests = profile.installs.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].spec, format!("{NAME}@1.2.3-fixture"));
    assert_eq!(
        requests[0].options,
        json!({"saveExact":true,"expected":{"name":NAME,"version":"1.2.3-fixture"}})
    );
    assert_eq!(
        requests[1].options["approvedBuilds"],
        json!(["fixture-a", "fixture-b"])
    );
    assert_eq!(
        *profile.enables.lock().unwrap(),
        [connectors::TAB, connectors::TAB, NAME]
    );
}

#[tokio::test]
async fn installed_since_failure_enables_without_approving() {
    let (cards, id, profile, service) = setup();
    service.enable(&cards, &cards.root, &id).await.unwrap();
    *profile.installed.lock().unwrap() = true;
    assert!(matches!(
        service.describe(&cards, &cards.root, &id).await.unwrap(),
        Description::Available {
            connector: Some(true),
            ..
        }
    ));
    service.act(&cards, &cards.root, &id, true).await.unwrap();
    assert_eq!(profile.installs.lock().unwrap().len(), 1);
    assert_eq!(profile.enables.lock().unwrap().last().unwrap(), NAME);
}

#[test]
fn unrelated_package_failures_and_malformed_decisions_never_grant_approval() {
    let receipt = InstallResult {
        change: ChangeResult {
            application: Application::Cancelled,
            error_code: None,
        },
        package_result_kind: Some("other".into()),
        pending_builds: vec!["unrelated".into()],
    };
    assert!(receipt.blocked().is_none());
    let id = CardId("card".into());
    for builds in [json!(null), json!([]), json!(["a", false])] {
        let decision = Decision {
            card_id: id.clone(),
            action: ACTION.into(),
            phase: "failed".into(),
            data: Some(json!({"pendingBuilds":builds})),
        };
        assert!(connectors::recorded_builds(Some(&decision), &id).is_none());
    }
    assert!(target(&[], "@deepseek-ai/dsh-linear@latest").is_none());
    assert_eq!(connectors::catalog().len(), 7);
}
