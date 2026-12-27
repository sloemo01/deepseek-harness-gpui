// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Cua AI, Inc.

//! How long the stages of one tool call took, for a host that asks.
//!
//! [`scope`] collects what [`measure`] times inside it, also on blocking
//! threads started with [`spawn_blocking`]. Outside a scope nothing is timed.
//! A stage holds a name fixed in the code and a duration, never call data.

use std::cell::RefCell;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Stages kept for one call; a long batch drops the rest.
const KEPT: usize = 512;

type Stages = Arc<Mutex<Vec<(&'static str, Duration)>>>;

tokio::task_local! {
    static CALL: Stages;
}

thread_local! {
    static WORKER: RefCell<Option<Stages>> = const { RefCell::new(None) };
}

fn current() -> Option<Stages> {
    WORKER
        .with(|worker| worker.borrow().clone())
        .or_else(|| CALL.try_with(Clone::clone).ok())
}

/// Run `future` and return its output with the stages timed inside it.
pub async fn scope<F: Future>(future: F) -> (F::Output, Vec<(&'static str, Duration)>) {
    let stages = Stages::default();
    let output = CALL.scope(stages.clone(), future).await;
    let stages = std::mem::take(&mut *stages.lock().unwrap());
    (output, stages)
}

/// Run `work`, noting its duration as `stage` when a scope collects them.
pub fn measure<T>(stage: &'static str, work: impl FnOnce() -> T) -> T {
    let Some(stages) = current() else {
        return work();
    };
    let started = Instant::now();
    let output = work();
    let mut stages = stages.lock().unwrap();
    if stages.len() < KEPT {
        stages.push((stage, started.elapsed()));
    }
    output
}

/// `tokio::task::spawn_blocking` whose [`measure`] calls reach the caller's
/// scope.
pub fn spawn_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> tokio::task::JoinHandle<T> {
    let stages = current();
    tokio::task::spawn_blocking(move || {
        struct Clear;
        impl Drop for Clear {
            fn drop(&mut self) {
                WORKER.with(|worker| worker.borrow_mut().take());
            }
        }
        WORKER.with(|worker| *worker.borrow_mut() = stages);
        let _clear = Clear;
        work()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stages_of_a_call_are_collected_also_from_its_blocking_work() {
        let (output, stages) = scope(async {
            let inner = spawn_blocking(|| measure("capture", || 2)).await.unwrap();
            measure("scale", || inner + 1)
        })
        .await;
        assert_eq!(output, 3);
        let names: Vec<_> = stages.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["capture", "scale"]);
        // The pool thread keeps no scope for its next, unrelated work.
        let (_, stages) = scope(async {
            tokio::task::spawn_blocking(|| measure("stray", || ()))
                .await
                .unwrap()
        })
        .await;
        assert!(stages.is_empty(), "{stages:?}");
    }

    #[tokio::test]
    async fn an_encode_reports_scaling_and_encoding_apart() {
        use crate::image_utils::{CapturedImage, RgbaFrame, ScreenshotEncoding};
        let frame = |side: u32| {
            CapturedImage::Rgba(RgbaFrame {
                width: side,
                height: side,
                rgba: vec![200; (side * side * 4) as usize],
            })
        };
        let names = |side: u32| async move {
            let (_, stages) = scope(async {
                frame(side)
                    .encode(16, ScreenshotEncoding::Jpeg { quality: 85 })
                    .unwrap()
            })
            .await;
            stages.into_iter().map(|(name, _)| name).collect::<Vec<_>>()
        };
        assert_eq!(names(32).await, ["scale", "encode"]);
        assert_eq!(names(8).await, ["encode"]);
    }
}
