//! Cordis face of `@deepseek-ai/dsh-storage`.
//!
//! The oracle plugin is a service class published as `storage`; it performs no
//! IO itself. Backends register into its named registry and data-form owners
//! mount their facility on it. The hub reads no configuration.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{anyhow::Result, async_trait};

use crate::units::u034c::Storage;

/// Cordis service key published by the oracle service class.
pub const STORAGE_SERVICE_KEY: &str = "storage";

/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "storage";

/// Publishes a fresh [`Storage`] hub as the `storage` service. Teardown drops
/// the hub; backend plugins own closing their own media.
#[derive(Debug, Default, Clone, Copy)]
pub struct StoragePlugin;

#[async_trait]
impl Plugin for StoragePlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(STORAGE_SERVICE_KEY, Arc::new(Storage::default()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u034c::{
        StorageBackend, StorageError, StorageErrorCode, storage_backend_service_key,
    };
    use dsh_cordis::Runtime;

    struct NoopBackend;

    #[async_trait]
    impl StorageBackend for NoopBackend {
        async fn close(&self) -> Result<(), StorageError> {
            Ok(())
        }
    }

    struct Facility(u32);

    /// Run one test body on a current-thread runtime without naming `tokio` as
    /// a direct dependency of this crate.
    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    #[test]
    fn publishes_an_empty_backend_table() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&StoragePlugin).await.unwrap();
            let storage = runtime
                .get::<Storage>(STORAGE_SERVICE_KEY)
                .expect("storage service is published");
            assert!(storage.backend.names().is_empty());
            let error = storage.backend.get("json").err().expect("missing backend fails loud");
            assert_eq!(error.code, StorageErrorCode::BackendNotFound);
            assert_eq!(
                error.message,
                "storage backend 'json' is not registered (registered: none)"
            );
            runtime.shutdown().await;
        });
    }

    #[test]
    fn backend_and_form_registrations_belong_to_the_published_hub() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&StoragePlugin).await.unwrap();
            let storage = runtime
                .get::<Storage>(STORAGE_SERVICE_KEY)
                .expect("storage service is published");
            let backend = storage
                .backend
                .register("json", Arc::new(NoopBackend))
                .expect("first registration wins");
            assert_eq!(storage.backend.names(), ["json".to_owned()]);
            assert_eq!(storage_backend_service_key("json"), "storage.backend.json");
            let duplicate = storage
                .backend
                .register("json", Arc::new(NoopBackend))
                .err()
                .expect("duplicate backend rejected");
            assert_eq!(duplicate.code, StorageErrorCode::DuplicateBackend);
            let form = storage.mount("domain", Arc::new(Facility(7))).expect("form mounts");
            assert_eq!(storage.form::<Facility>("domain").expect("form resolves").0, 7);
            let duplicate = storage
                .mount("domain", Arc::new(Facility(8)))
                .err()
                .expect("duplicate mount rejected");
            assert_eq!(duplicate.code, StorageErrorCode::DuplicateMount);
            assert_eq!(
                storage.form::<Facility>("other").err().expect("unmounted form fails loud").message,
                "storage form 'other' is not mounted"
            );
            drop(form);
            assert!(storage.form::<Facility>("domain").is_err());
            drop(backend);
            assert!(storage.backend.names().is_empty());
            runtime.shutdown().await;
        });
    }

    #[test]
    fn a_second_hub_provider_is_rejected() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&StoragePlugin).await.unwrap();
            let error = runtime.mount(&StoragePlugin).await.err().expect("duplicate provider rejected");
            assert!(format!("{error:#}").contains("already has a provider"), "{error:#}");
            runtime.shutdown().await;
        });
    }
}
