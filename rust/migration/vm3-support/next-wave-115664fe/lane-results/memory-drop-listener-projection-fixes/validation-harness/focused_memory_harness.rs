//! Focused compile/run harness for exact edited memory-management modules.
//! The wire/error faces are minimal type-compatible stubs; behavior under test
//! is included verbatim from the lane worktree.

use std::collections::BTreeMap;

mod units {
    pub mod u002 {
        pub mod wire {
            use dsh_prelude::serde_json::Value;
            use std::collections::BTreeMap;

            pub type SessionId = String;
            pub type JsonMap = BTreeMap<String, Value>;

            #[derive(Debug, Clone, PartialEq)]
            pub struct SessionProjectionBaseline {
                pub as_of_seq: i64,
                pub values: JsonMap,
            }

            #[derive(Debug, Clone, PartialEq)]
            pub struct SessionWireEvent {
                pub event_type: String,
                pub seq: i64,
                pub time: i64,
                pub data: Value,
                pub ignorable: Option<bool>,
                pub source_event_seqs: Option<Value>,
                pub surface_op: Option<Value>,
            }

            #[derive(Debug, Clone, PartialEq)]
            pub struct ProjectionChange {
                pub key: String,
                pub val: Value,
            }

            #[derive(Debug, Clone, PartialEq)]
            pub enum SessionControlFrame {
                Baseline { value: SessionControlBaseline },
                Projection {
                    session_id: SessionId,
                    seq: i64,
                    changes: Vec<ProjectionChange>,
                },
            }

            #[derive(Debug, Clone, PartialEq)]
            pub struct SessionControlBaseline {
                pub projections: BTreeMap<SessionId, SessionProjectionBaseline>,
            }

            #[derive(Debug, Clone, PartialEq)]
            pub enum SessionProjectionFrame {
                Ready,
                Projection {
                    seq: i64,
                    changes: Vec<ProjectionChange>,
                },
            }
        }

        pub mod error {
            pub type RemoteResult<T> = Result<T, RemoteError>;

            #[derive(Debug, Clone, PartialEq)]
            pub struct RemoteError {
                pub message: String,
            }

            impl RemoteError {
                pub fn internal(message: impl Into<String>) -> Self {
                    Self {
                        message: message.into(),
                    }
                }
            }
        }

        pub mod control {
            include!("generated/control.rs");
        }

        pub mod listeners {
            include!("generated/listeners.rs");
        }
    }

    pub mod u003 {
        pub mod events {
            use std::sync::Arc;
            pub type Listener = Arc<dyn Fn() + Send + Sync + 'static>;
        }

        pub mod wire {
            use dsh_prelude::serde_json::Value;
            use std::collections::BTreeMap;

            pub type JsonValue = Value;
            pub type SessionProjectionValues = BTreeMap<String, JsonValue>;
            pub type SessionSeqCursor = i64;

            #[derive(Clone, Debug, PartialEq)]
            pub struct SessionProjectionBaseline {
                pub as_of_seq: SessionSeqCursor,
                pub values: SessionProjectionValues,
            }
        }

        pub mod projections {
            include!("generated/projections.rs");
        }
    }
}

fn main() {
    let _ = BTreeMap::<String, String>::new();
}
