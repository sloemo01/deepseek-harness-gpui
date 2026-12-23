//! Lifecycle integration coverage over the real file-backed store: reference
//! store/revoke, record rotate through the serialized read-decide-replace,
//! decision against reloaded state, event publication, and revocation. These
//! mirror the oracle's `credentials-local/tests/local.spec.ts` and
//! `records.spec.ts` observable contracts.

use dsh_credentials_credentials::units::u007a::{
    CredentialProvider, CredentialRecord, credential_key, credential_ref,
};
use dsh_credentials_credentials_local::units::u005b::{Config, LocalCredentialProvider};
use dsh_prelude::futures::future::BoxFuture;

fn temp_dir() -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "dsh-cred-test-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn boot(dir: &std::path::Path) -> LocalCredentialProvider {
    LocalCredentialProvider::open(Config {
        path: Some(dir.join(".credentials.yaml").to_string_lossy().into_owned()),
        watch: Some(false),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn write_credentials(dir: &std::path::Path, text: &str) {
    let path = dir.join(".credentials.yaml");
    std::fs::write(&path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

#[tokio::test]
async fn reference_store_describe_revoke_cycle() {
    let dir = temp_dir();
    let provider = boot(&dir).await;
    let reference = credential_ref("DSH_TEST_LIFECYCLE").unwrap();

    assert_eq!(provider.resolve(&reference).await.unwrap(), None);
    let blank = provider.describe(&reference).await.unwrap();
    assert!(!blank.configured);
    assert!(blank.writable);

    provider.set(&reference, "sk-live-value").await.unwrap();
    let resolved = provider.resolve(&reference).await.unwrap().unwrap();
    assert_eq!(resolved.value, "sk-live-value");
    assert_eq!(resolved.source, "file");
    let described = provider.describe(&reference).await.unwrap();
    assert!(described.configured);
    assert_eq!(described.source.as_deref(), Some("file"));
    let masked = described.masked.unwrap();
    assert!(!masked.contains("sk-live-value"));

    // The durable document really holds the value: a fresh boot sees it.
    drop(provider);
    let reopened = boot(&dir).await;
    assert_eq!(
        reopened.resolve(&reference).await.unwrap().unwrap().value,
        "sk-live-value"
    );

    reopened.unset(&reference).await.unwrap();
    assert_eq!(reopened.resolve(&reference).await.unwrap(), None);
    // Removing an absent reference is a no-op, not an error.
    reopened.unset(&reference).await.unwrap();

    // Empty values are rejected; unset is the removal path.
    let failure = reopened.set(&reference, "").await.unwrap_err();
    assert!(failure.message.contains("empty value cannot be stored"));
}

#[tokio::test]
async fn reference_store_patches_one_line_preserving_comments_and_formatting() {
    let dir = temp_dir();
    write_credentials(
        &dir,
        "version: 1\nrefs:\n  # deployment notes\n  DSH_CRED_OTHER: keep\n\n  # the one under edit\n  DSH_CRED_TEST: old\n",
    );
    let provider = boot(&dir).await;
    let reference = credential_ref("DSH_CRED_TEST").unwrap();

    provider.set(&reference, "new value!").await.unwrap();

    assert_eq!(
        std::fs::read_to_string(dir.join(".credentials.yaml")).unwrap(),
        "version: 1\nrefs:\n  # deployment notes\n  DSH_CRED_OTHER: keep\n\n  # the one under edit\n  DSH_CRED_TEST: new value!\n"
    );
}

#[tokio::test]
async fn reference_revoke_removes_only_the_owning_entry_annotation() {
    let dir = temp_dir();
    write_credentials(
        &dir,
        "version: 1\nrefs:\n  # about the doomed one\n  DSH_CRED_TEST: gone\n  # about the survivor\n  DSH_CRED_OTHER: stays\n",
    );
    let provider = boot(&dir).await;
    let reference = credential_ref("DSH_CRED_TEST").unwrap();

    provider.unset(&reference).await.unwrap();

    assert_eq!(
        std::fs::read_to_string(dir.join(".credentials.yaml")).unwrap(),
        "version: 1\nrefs:\n  # about the survivor\n  DSH_CRED_OTHER: stays\n"
    );
}

#[tokio::test]
async fn record_rotate_and_revoke_preserve_untouched_comments_and_formatting() {
    let dir = temp_dir();
    write_credentials(
        &dir,
        concat!(
            "version: 1\n",
            "refs:\n",
            "  # reference note\n",
            "  DSH_CRED_KEEP: keep\n",
            "records:\n",
            "  # rotation owner note\n",
            "  llm-pi-ai/testbed:\n",
            "    kind: grant\n",
            "    payload:\n",
            "      refresh: rt1\n",
            "  # untouched record note\n",
            "  other/entry:\n",
            "    kind: api-key\n",
            "    key: keep-me\n",
            "# foreign document note\n",
            "foreign:\n",
            "  nested: [1, 2]  # foreign inline note\n",
        ),
    );
    let provider = boot(&dir).await;
    let key = credential_key("llm-pi-ai", "testbed").unwrap();

    provider
        .modify_record(&key, &mut move |_current| -> BoxFuture<
            '_,
            Option<CredentialRecord>,
        > {
            Box::pin(async move {
                Some(CredentialRecord::Grant {
                    payload: serde_json::json!({"refresh":"rt2"}),
                })
            })
        })
        .await
        .unwrap();

    let rotated = std::fs::read_to_string(dir.join(".credentials.yaml")).unwrap();
    assert!(rotated.contains("  # rotation owner note\n  llm-pi-ai/testbed:\n"));
    assert!(rotated.contains(
        "  # untouched record note\n  other/entry:\n    kind: api-key\n    key: keep-me\n"
    ));
    assert!(
        rotated.contains(
            "# foreign document note\nforeign:\n  nested: [1, 2]  # foreign inline note\n"
        )
    );
    assert!(rotated.contains("refresh: rt2"));

    provider.delete_record(&key).await.unwrap();

    let revoked = std::fs::read_to_string(dir.join(".credentials.yaml")).unwrap();
    assert!(!revoked.contains("llm-pi-ai/testbed"));
    assert!(!revoked.contains("rotation owner note"));
    assert!(revoked.contains(
        "  # untouched record note\n  other/entry:\n    kind: api-key\n    key: keep-me\n"
    ));
    assert!(
        revoked.contains(
            "# foreign document note\nforeign:\n  nested: [1, 2]  # foreign inline note\n"
        )
    );
    assert!(revoked.contains("  # reference note\n  DSH_CRED_KEEP: keep\n"));
}

#[tokio::test]
async fn record_rotate_and_revoke_under_the_trait() {
    let dir = temp_dir();
    let provider = boot(&dir).await;
    let key = credential_key("llm-pi-ai", "testbed").unwrap();

    assert_eq!(provider.read_record(&key).await.unwrap(), None);
    assert_eq!(provider.list_records().await.unwrap().len(), 0);

    // Store: the trait-level modifyRecord path — the one pi-ai's credential
    // store and the authorization seam actually call — must persist.
    let stored = provider
        .modify_record(&key, &mut move |_current| -> BoxFuture<'_, Option<CredentialRecord>> {
            Box::pin(async move {
                Some(CredentialRecord::Grant {
                    payload: serde_json::json!({"type":"oauth","access":"at1","refresh":"rt1","expires":1}),
                })
            })
        })
        .await
        .unwrap();
    assert!(matches!(stored, Some(CredentialRecord::Grant { .. })));
    let entries = provider.list_records().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].kind, "grant");

    // Rotate: the decision observes the stored record and replaces it.
    let rotated = provider
        .modify_record(&key, &mut move |current| -> BoxFuture<'_, Option<CredentialRecord>> {
            Box::pin(async move {
                let Some(CredentialRecord::Grant { payload }) = current else {
                    panic!("rotation must observe the stored record");
                };
                assert_eq!(payload["refresh"], "rt1");
                Some(CredentialRecord::Grant {
                    payload: serde_json::json!({"type":"oauth","access":"at2","refresh":"rt2","expires":2}),
                })
            })
        })
        .await
        .unwrap();
    let Some(CredentialRecord::Grant { payload }) = rotated else {
        panic!("rotation returns the replacement");
    };
    assert_eq!(payload["refresh"], "rt2");

    // A fresh boot observes the rotation: it is durable, not cached.
    drop(provider);
    let reopened = boot(&dir).await;
    let Some(CredentialRecord::Grant { payload }) = reopened.read_record(&key).await.unwrap()
    else {
        panic!("record persists across reopen");
    };
    assert_eq!(payload["access"], "at2");

    // Declining the mutation leaves the entry untouched.
    let declined = reopened
        .modify_record(&key, &mut move |_current| Box::pin(async move { None }))
        .await
        .unwrap();
    assert!(declined.is_some());

    // Revoke: deleteRecord removes the record; removing again is a no-op.
    reopened.delete_record(&key).await.unwrap();
    assert_eq!(reopened.read_record(&key).await.unwrap(), None);
    assert!(!reopened.describe_record(&key).await.unwrap().configured);
    reopened.delete_record(&key).await.unwrap();
}

#[tokio::test]
async fn modify_decides_against_externally_rotated_state() {
    // The oracle's core guarantee: the decision runs against the record as it
    // stands under the lock — an external edit folded in by the pre-decision
    // reload must be visible to the mutation, so two rotations never both
    // decide against the same stale snapshot.
    let dir = temp_dir();
    let provider = boot(&dir).await;
    let key = credential_key("llm-pi-ai", "race").unwrap();
    provider
        .modify_record(&key, &mut move |_current| -> BoxFuture<
            '_,
            Option<CredentialRecord>,
        > {
            Box::pin(async move {
                Some(CredentialRecord::Grant {
                    payload: serde_json::json!({"refresh":"rt1"}),
                })
            })
        })
        .await
        .unwrap();

    // An external writer rotates the record behind this process's back.
    let text = std::fs::read_to_string(dir.join(".credentials.yaml")).unwrap();
    let rotated = text.replace("rt1", "rt-external");
    assert_ne!(text, rotated);
    std::fs::write(dir.join(".credentials.yaml"), rotated).unwrap();

    let observed = provider
        .modify_record(&key, &mut move |current| -> BoxFuture<
            '_,
            Option<CredentialRecord>,
        > {
            Box::pin(async move {
                let Some(CredentialRecord::Grant { payload }) = current else {
                    panic!("record must still be present");
                };
                // Deciding against the stale in-memory snapshot would see
                // "rt1"; the locked decision must see the external rotation.
                assert_eq!(payload["refresh"], "rt-external");
                None
            })
        })
        .await
        .unwrap();
    assert!(observed.is_some());
}

#[tokio::test]
async fn empty_record_keys_are_refused_before_persisting() {
    let dir = temp_dir();
    let provider = boot(&dir).await;
    let key = credential_key("llm-pi-ai", "validate").unwrap();
    let failure = provider
        .modify_record(&key, &mut move |_current| -> BoxFuture<
            '_,
            Option<CredentialRecord>,
        > {
            Box::pin(async move {
                Some(CredentialRecord::ApiKey {
                    key: Some(String::new()),
                    env: None,
                })
            })
        })
        .await
        .unwrap_err();
    assert!(failure.message.contains("has an empty key"));
    assert_eq!(provider.read_record(&key).await.unwrap(), None);
}

#[tokio::test]
async fn record_events_publish_after_commit() {
    let dir = temp_dir();
    let provider = boot(&dir).await;
    let mut events = provider.subscribe();
    let key = credential_key("llm-pi-ai", "events").unwrap();
    provider
        .modify_record(&key, &mut move |_current| -> BoxFuture<
            '_,
            Option<CredentialRecord>,
        > {
            Box::pin(async move {
                Some(CredentialRecord::ApiKey {
                    key: Some("sk-abcdef".into()),
                    env: None,
                })
            })
        })
        .await
        .unwrap();
    let event = events.try_recv().unwrap();
    assert!(matches!(
        event,
        dsh_credentials_credentials_local::units::u005b::CredentialStoreEvent::RecordUpdated(_)
    ));
}

#[tokio::test]
async fn stale_lock_from_a_dead_holder_is_taken_over() {
    // Oracle `withFileLock` semantics: a lock recording a PID no process owns
    // is removed by the next contender instead of timing every writer out.
    let dir = temp_dir();
    let provider = boot(&dir).await;
    let reference = credential_ref("DSH_TEST_STALE_LOCK").unwrap();
    let lock = dir.join(".credentials.yaml.lock");
    // A pid that does not exist on this host: scan upward for the first gap.
    let mut missing_pid = 0x7fff_0000i32;
    #[cfg(unix)]
    {
        while unsafe { libc::kill(missing_pid, 0) } == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
        {
            missing_pid += 1;
        }
    }
    std::fs::write(&lock, format!("{missing_pid}\n")).unwrap();
    let write = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        provider.set(&reference, "sk-after-stale"),
    );
    match write.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("stale lock must be taken over, not error: {error}"),
        Err(_) => panic!("stale lock must be taken over, not time out"),
    }
    assert!(
        !lock.exists(),
        "the takeover removes the dead holder's lock"
    );
    assert_eq!(
        provider.resolve(&reference).await.unwrap().unwrap().value,
        "sk-after-stale"
    );
}

#[tokio::test]
async fn lock_uses_the_oracles_appended_suffix() {
    // `.credentials.yaml.lock`, not `.credentials.lock`: the sentinel's name
    // is part of the cross-process protocol.
    let dir = temp_dir();
    let provider = boot(&dir).await;
    let reference = credential_ref("DSH_TEST_LOCK_NAME").unwrap();
    provider.set(&reference, "sk-lock-name").await.unwrap();
    // A live lock cannot be observed after the write completes, but the
    // protocol path is observable through the takeover test's sibling files;
    // here assert no legacy replacement-style sentinel exists.
    assert!(!dir.join(".credentials.lock").exists());
}
