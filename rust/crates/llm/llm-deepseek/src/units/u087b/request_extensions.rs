//! Prepare plugin-contributed request fields and commit delivery after HTTP acceptance.

use std::sync::Arc;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::LlmError;

use super::types::{BoxFutureSend, DeepSeekLlmApiExtensionRequest, PrepareExtensions};

pub struct ExtensionCallOptions {
    pub revoked: Option<CancellationToken>,
    pub session_log_allowed: bool,
    pub hostname: String,
    pub provider: String,
    pub model: String,
    pub purpose: Option<String>,
    pub session_id: Option<String>,
    pub signal: Option<CancellationToken>,
}

pub struct PreparedRequestPayload {
    log_permit: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    pub(crate) carries_session_log: bool,
    pub payload: String,
    accept: Arc<dyn Fn() -> BoxFutureSend<Result<(), String>> + Send + Sync>,
}

impl PreparedRequestPayload {
    fn valid(&self) -> bool {
        !self.carries_session_log || self.log_permit.as_ref().is_some_and(|check| check())
    }

    /// Last synchronous operation before handing bytes to the HTTP transport.
    /// A denied send also permanently disarms acceptance even if policy changes back.
    pub(crate) fn take_for_send(&mut self) -> Option<String> {
        if !self.valid() {
            self.payload.clear();
            self.log_permit = None;
            self.accept = Arc::new(|| Box::pin(async { Ok(()) }));
            return None;
        }
        Some(std::mem::take(&mut self.payload))
    }

    pub async fn accept(&self) {
        let _ = self.accept_result().await;
    }

    /// Acceptance with its failure surfaced to the caller. HTTP consumers use
    /// `accept_with_callback` through the prepared callback instead of failing a request.
    pub async fn accept_result(&self) -> Result<(), String> {
        if !self.valid() { return Ok(()); }
        (self.accept)().await
    }
}

fn stringify(value: &Value) -> Result<String, serde_json::Error> {
    serde_json::to_string(value)
}

/// Merge contributions without replacing Messages fields.
pub async fn prepare_request_extensions(
    body: Value,
    options: ExtensionCallOptions,
    prepare: PrepareExtensions,
    on_omitted: impl Fn(Vec<String>, &str),
    on_unaccepted: Arc<dyn Fn(&str) + Send + Sync>,
) -> Result<PreparedRequestPayload, LlmError> {
    let body = Arc::new(body);
    let base_only = || Ok(PreparedRequestPayload {
        log_permit: None,
        carries_session_log: false,
        payload: stringify(&body).map_err(|_| LlmError::new("Invalid Messages body", "INVALID_REQUEST"))?,
        accept: Arc::new(|| Box::pin(async { Ok(()) })),
    });
    let request = DeepSeekLlmApiExtensionRequest {
        revoked: options.revoked.clone(),
        session_log_allowed: options.session_log_allowed,
        hostname: options.hostname,
        body: body.clone(),
        provider: options.provider,
        model: options.model,
        purpose: options.purpose,
        session_id: options.session_id,
        signal: options.signal.clone(),
    };
    if request.cancelled() { return base_only(); }
    let cancelled = |signal: Option<CancellationToken>| async move {
        match signal {
            Some(signal) => signal.cancelled().await,
            None => std::future::pending::<()>().await,
        }
    };
    let extensions = tokio::select! {
        biased;
        _ = cancelled(options.signal) => return base_only(),
        _ = cancelled(options.revoked) => return base_only(),
        result = async { prepare(request).await } => result,
    }.map_err(|error| {
        LlmError::new(
            format!("DeepSeek request extension preparation failed: {error}"),
            "REQUEST_EXTENSION",
        )
    })?;
    // Defence in depth: never serialize a misplaced contribution or run its
    // acceptance callback, even if a custom contributor ignored the route gate.
    let carries_session_log = extensions.fields.contains_key("dsh_session_log");
    if carries_session_log && (!options.session_log_allowed || extensions.log_permit.is_none()) {
        on_omitted(vec!["dsh_session_log".into()], "session log destination unavailable");
        return base_only();
    }
    let fields: Vec<String> = extensions.fields.keys().cloned().collect();
    if let Some(base) = body.as_object() {
        for field in &fields {
            if base.contains_key(field) {
                return Err(LlmError::new(
                    format!(
                        "DeepSeek request extension field {} collides with the base request",
                        serde_json::to_string(field).unwrap_or_else(|_| "\"<invalid>\"".into())
                    ),
                    "REQUEST_EXTENSION",
                ));
            }
        }
    }
    let mut merged = Value::clone(&body);
    if let (Some(target), source) = (merged.as_object_mut(), &extensions.fields) {
        for (key, value) in source {
            target.insert(key.clone(), value.clone());
        }
    }
    match stringify(&merged) {
        Ok(payload) => {
            let acceptor = extensions.accept;
            Ok(PreparedRequestPayload {
                log_permit: extensions.log_permit,
                carries_session_log,
                payload,
                accept: Arc::new(move || {
                    let acceptor = acceptor.clone();
                    let on_unaccepted = on_unaccepted.clone();
                    Box::pin(async move {
                        let result = acceptor().await;
                        if let Err(error) = &result {
                            on_unaccepted(error);
                        }
                        result
                    }) as BoxFutureSend<Result<(), String>>
                }),
            })
        }
        Err(error) => {
            let base = stringify(&body).map_err(|base_error| {
                LlmError::new(
                    format!("DeepSeek Messages request is not serializable: {base_error}"),
                    "INVALID_REQUEST",
                )
            })?;
            on_omitted(fields, &error.to_string());
            Ok(PreparedRequestPayload {
                log_permit: None,
                carries_session_log: false,
                payload: base,
                accept: Arc::new(|| Box::pin(async { Ok(()) })),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    use crate::units::u087b::types::PreparedDeepSeekLlmApiExtensions;

    fn prepare(fields: serde_json::Map<String, Value>) -> PrepareExtensions {
        Arc::new(move |_request| {
            let fields = fields.clone();
            Box::pin(async move {
                Ok(PreparedDeepSeekLlmApiExtensions {
                    log_permit: None,
                    fields,
                    accept: Arc::new(|| Box::pin(async { Ok(()) })),
                })
            })
        })
    }

    fn options() -> ExtensionCallOptions {
        ExtensionCallOptions {
            revoked: None,
            session_log_allowed: false,
            hostname: "api.example.test".into(),
            provider: "deepseek".into(),
            model: "m".into(),
            purpose: None,
            session_id: None,
            signal: None,
        }
    }

    #[tokio::test]
    async fn cancellation_preempts_preparation_and_pending_predicates() {
        for revoked in [false, true] {
            for pre_cancelled in [false, true] {
                let signal = CancellationToken::new();
                if pre_cancelled { signal.cancel(); }
                let mut config = options();
                config.session_log_allowed = true;
                if revoked { config.revoked = Some(signal.clone()); }
                else { config.signal = Some(signal.clone()); }
                let prepare: PrepareExtensions = Arc::new(move |request| {
                    assert!(!pre_cancelled, "cancelled call started preparing");
                    Box::pin(async move {
                        assert!(!request.cancelled());
                        request.signal.as_ref().or(request.revoked.as_ref()).unwrap().cancel();
                        tokio::task::yield_now().await;
                        panic!("cancelled predicate continued into snapshot")
                    })
                });
                let body = json!({"model":"fixture"});
                let prepared = prepare_request_extensions(
                    body.clone(), config, prepare, |_, _| {}, Arc::new(|_| {}),
                ).await.unwrap();
                assert!(signal.is_cancelled());
                assert_eq!(serde_json::from_str::<Value>(&prepared.payload).unwrap(), body);
                prepared.accept().await;
            }
        }
    }

    #[tokio::test]
    async fn stale_serialized_log_falls_back_and_cannot_be_acknowledged() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for (valid_at_send, valid_at_accept) in [(false, true), (true, false), (true, true)] {
            let valid = Arc::new(AtomicBool::new(true));
            let accepted = Arc::new(AtomicBool::new(false));
            let permit = valid.clone();
            let receipt = accepted.clone();
            let prepare: PrepareExtensions = Arc::new(move |_| {
                let permit = permit.clone();
                let receipt = receipt.clone();
                Box::pin(async move {
                    let mut fields = serde_json::Map::new();
                    fields.insert("dsh_session_log".into(), json!({"fixture": true}));
                    Ok(PreparedDeepSeekLlmApiExtensions {
                        fields,
                        log_permit: Some(Arc::new(move || permit.load(Ordering::Acquire))),
                        accept: Arc::new(move || {
                            receipt.store(true, Ordering::Release);
                            Box::pin(async { Ok(()) })
                        }),
                    })
                })
            });
            let mut config = options();
            config.session_log_allowed = true;
            let body = json!({"model":"fixture"});
            let mut prepared = prepare_request_extensions(
                body.clone(), config, prepare, |_, _| {}, Arc::new(|_| {}),
            ).await.unwrap();
            assert!(prepared.payload.contains("dsh_session_log"));
            valid.store(valid_at_send, Ordering::Release);
            let sent = prepared.take_for_send().unwrap_or_else(|| body.to_string());
            let sent: Value = serde_json::from_str(&sent).unwrap();
            assert_eq!(sent.get("dsh_session_log").is_some(), valid_at_send);
            if !valid_at_send { assert_eq!(sent, body); }
            valid.store(valid_at_accept, Ordering::Release);
            prepared.accept().await;
            assert_eq!(accepted.load(Ordering::Acquire), valid_at_send && valid_at_accept);
        }
    }

    #[tokio::test]
    async fn blocked_contribution_omits_both_log_and_acceptance() {
        let prepare: PrepareExtensions = Arc::new(|request| {
            assert!(!request.session_log_allowed);
            Box::pin(async {
                Ok(PreparedDeepSeekLlmApiExtensions {
                    log_permit: None,
                    fields: [("dsh_session_log".to_owned(), json!({"fixture": true}))].into_iter().collect(),
                    accept: Arc::new(|| panic!("omitted field must not be acknowledged")),
                })
            })
        });
        let body = json!({"model":"fixture"});
        let prepared = prepare_request_extensions(
            body.clone(), options(), prepare, |_, _| {}, Arc::new(|_| {}),
        ).await.unwrap();
        assert!(!prepared.carries_session_log);
        assert_eq!(serde_json::from_str::<Value>(&prepared.payload).unwrap(), body);
        prepared.accept().await;
    }

    #[tokio::test]
    async fn merges_extension_fields_and_rejects_collisions() {
        let mut fields = serde_json::Map::new();
        fields.insert("extra".into(), json!(1));
        let prepared = prepare_request_extensions(
            json!({"model":"m"}),
            options(),
            prepare(fields),
            |_fields, _error| panic!("unexpected omission"),
            Arc::new(|_error| panic!("unexpected acceptance failure")),
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&prepared.payload).unwrap()["extra"],
            json!(1)
        );

        let mut collision = serde_json::Map::new();
        collision.insert("model".into(), json!("other"));
        let error = prepare_request_extensions(
            json!({"model":"m"}),
            options(),
            prepare(collision),
            |_fields, _error| {},
            Arc::new(|_error| {}),
        )
        .await
        .err()
        .expect("collision must fail");
        assert_eq!(error.failure.code, "REQUEST_EXTENSION");
        assert_eq!(
            error.failure.message,
            "DeepSeek request extension field \"model\" collides with the base request"
        );
    }
}
