//! Adapter from the native `deepseekAuth` service to this plugin's narrow seam.
//!
//! `packages/web/web-deepseek-api/src/index.ts` calls `ctx.deepseekAuth` with
//! `{consumer, accepts, billing, route, destination, connections}` and reads the
//! ordered candidates (or the unresolved kind that stopped the order). The
//! native service owns that ordering; this module only translates the request
//! and candidate types, so both sides keep their own vocabulary.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use dsh_account_deepseek_auth::units::u004a::{
    AuthorizeFailure, CredentialRef, DeepSeekAuth, DeepSeekAuthBilling, DeepSeekAuthCandidate,
    DeepSeekAuthCandidateResolution, DeepSeekAuthConnection, DeepSeekAuthDestination,
    DeepSeekAuthKind, DeepSeekAuthRequest,
};
use dsh_web_web::units::u109b::CancellationToken;

use crate::units::u112b::{
    AuthCandidateResolution, AuthCandidatesRequest, AuthConnection, AuthDestination, AuthUnresolved,
    Billing, DeepSeekAuthService, UnresolvedWhat,
};
use crate::units::u112b::{
    DeepSeekAuthKind as WebAuthKind, DeepSeekWebAuthorization, DeepSeekWebCredentialCandidate,
    CredentialFailure,
};

fn web_kind(kind: DeepSeekAuthKind) -> WebAuthKind {
    match kind {
        DeepSeekAuthKind::ApiKey => WebAuthKind::ApiKey,
        DeepSeekAuthKind::Account => WebAuthKind::Account,
    }
}

fn native_kind(kind: WebAuthKind) -> DeepSeekAuthKind {
    match kind {
        WebAuthKind::ApiKey => DeepSeekAuthKind::ApiKey,
        WebAuthKind::Account => DeepSeekAuthKind::Account,
    }
}

fn billing(billing: Billing) -> DeepSeekAuthBilling {
    match billing {
        Billing::Auto => DeepSeekAuthBilling::Auto,
        Billing::ApiKey => DeepSeekAuthBilling::ApiKey,
        Billing::Account => DeepSeekAuthBilling::Account,
    }
}

/// One candidate of the native service, exposed as a web credential candidate.
struct NativeCandidate {
    candidate: DeepSeekAuthCandidate,
    reference: Option<String>,
}

#[async_trait]
impl DeepSeekWebCredentialCandidate for NativeCandidate {
    fn kind(&self) -> WebAuthKind {
        web_kind(self.candidate.kind())
    }

    fn endpoint(&self) -> &str {
        self.candidate.endpoint()
    }

    fn reference(&self) -> Option<&str> {
        self.reference.as_deref()
    }

    async fn configured(&self) -> Result<bool, CredentialFailure> {
        self.candidate
            .configured()
            .await
            .map_err(|failure| CredentialFailure::error(authorize_failure(&failure)))
    }

    async fn resolve(
        &self,
        cancellation: &CancellationToken,
    ) -> Result<Option<DeepSeekWebAuthorization>, CredentialFailure> {
        match self.candidate.resolve(Some(cancellation)).await {
            Ok(Some(authorization)) => Ok(Some(DeepSeekWebAuthorization {
                kind: web_kind(authorization.kind),
                endpoint: authorization.endpoint,
                headers: authorization.headers,
                reject: authorization.reject.map(adapt_reject),
                revoked: authorization.revoked,
            })),
            Ok(None) => Ok(None),
            Err(failure) => Err(CredentialFailure::error(authorize_failure(&failure))),
        }
    }
}

/// The native `reject` callback settles `Result<(), E>`; the web seam carries
/// the JavaScript `Promise<void>` settlement instead.
fn adapt_reject(reject: dsh_account_deepseek_auth::units::u004a::RejectCallback) -> crate::units::u112b::RejectCallback {
    Arc::new(move || {
        let settled = reject();
        Box::pin(async move {
            settled.await;
            Ok(())
        })
    })
}

/// The message the TypeScript service would produce for one failure: a coded
/// `DeepSeekAuthError` stringifies as its message alone.
fn authorize_failure(failure: &AuthorizeFailure) -> String {
    failure.to_string()
}

/// `ctx.deepseekAuth` narrowed to what this plugin asks.
pub struct NativeDeepSeekAuth {
    service: Arc<DeepSeekAuth>,
}

impl NativeDeepSeekAuth {
    /// Wrap the composition's authentication service.
    pub fn new(service: Arc<DeepSeekAuth>) -> Self {
        Self { service }
    }
}

fn connections(
    connections: &BTreeMap<WebAuthKind, AuthConnection>,
) -> BTreeMap<DeepSeekAuthKind, DeepSeekAuthConnection> {
    connections
        .iter()
        .map(|(kind, connection)| {
            (
                native_kind(*kind),
                DeepSeekAuthConnection {
                    base_url: connection.base_url.clone(),
                    reference: connection
                        .reference
                        .as_deref()
                        .and_then(|reference| CredentialRef::new(reference).ok()),
                    owner: connection.owner.clone(),
                },
            )
        })
        .collect()
}

fn destination(destination: &AuthDestination) -> DeepSeekAuthDestination {
    match destination {
        AuthDestination::Path(path) => DeepSeekAuthDestination::Path(path.clone()),
        AuthDestination::Url(url) => DeepSeekAuthDestination::Url(url.clone()),
    }
}

impl DeepSeekAuthService for NativeDeepSeekAuth {
    fn route_kind(&self, route: Option<&str>) -> Option<WebAuthKind> {
        self.service.route_kind(route).map(web_kind)
    }

    fn candidates(&self, request: &AuthCandidatesRequest) -> Vec<AuthCandidateResolution> {
        let native = DeepSeekAuthRequest {
            consumer: request.consumer.clone(),
            accepts: request.accepts.iter().copied().map(native_kind).collect(),
            billing: Some(billing(request.billing)),
            route: request.route.clone(),
            destination: destination(&request.destination),
            connections: connections(&request.connections),
            api_key_headers: None,
        };
        self.service
            .candidates(&native)
            .into_iter()
            .map(|resolution| match resolution {
                DeepSeekAuthCandidateResolution::Candidate(candidate) => {
                    let reference = candidate.reference().map(|ref_| ref_.as_str().to_owned());
                    AuthCandidateResolution::Candidate(Arc::new(NativeCandidate {
                        candidate,
                        reference,
                    }))
                }
                DeepSeekAuthCandidateResolution::Unresolved(unresolved) => {
                    AuthCandidateResolution::Unresolved(AuthUnresolved {
                        kind: web_kind(unresolved.kind),
                        unresolved: match unresolved.unresolved {
                            dsh_account_deepseek_auth::units::u004a::UnresolvedWhat::Connection => {
                                UnresolvedWhat::Connection
                            }
                            dsh_account_deepseek_auth::units::u004a::UnresolvedWhat::Deployment => {
                                UnresolvedWhat::Deployment
                            }
                        },
                        error: unresolved.error.to_string(),
                    })
                }
            })
            .collect()
    }
}
