//! Browser-trust fence defending the local HTTP API from DNS rebinding and
//! cross-site browser requests.

use serde::{Deserialize, Serialize};

pub use dsh_client_connection_trust::*;

/// Recovery timing for generation readiness and automatic reconnection.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectionRecoveryConfig {
    pub backoff_base_ms: u64,
    pub backoff_factor: f64,
    pub backoff_max_ms: u64,
    pub generation_ready_warn_ms: u64,
    pub generation_ready_timeout_ms: u64,
}

impl Default for ConnectionRecoveryConfig {
    fn default() -> Self {
        Self {
            backoff_base_ms: 500,
            backoff_factor: 2.0,
            backoff_max_ms: 10_000,
            generation_ready_warn_ms: 3_000,
            generation_ready_timeout_ms: 15_000,
        }
    }
}

impl ConnectionRecoveryConfig {
    pub fn validate(self) -> Result<Self, String> {
        const MAX: u64 = 2_147_483_647;
        if self.backoff_base_ms == 0
            || self.backoff_base_ms > MAX
            || self.backoff_max_ms == 0
            || self.backoff_max_ms > MAX
            || self.generation_ready_warn_ms == 0
            || self.generation_ready_warn_ms > MAX
            || self.generation_ready_timeout_ms == 0
            || self.generation_ready_timeout_ms > MAX
            || !self.backoff_factor.is_finite()
            || self.backoff_factor < 1.0
        {
            return Err("connection recovery timing is outside the accepted timer range".into());
        }
        Ok(self)
    }

    pub fn backoff_cap(&self, attempt: u32) -> u64 {
        let exponent = attempt.saturating_sub(1) as i32;
        (self.backoff_base_ms as f64 * self.backoff_factor.powi(exponent))
            .min(self.backoff_max_ms as f64) as u64
    }
}
