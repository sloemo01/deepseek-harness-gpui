//! GPUI binding for the theme runtime: re-render a view whenever the service
//! publishes a snapshot. Notifications coalesce into one bounded in-flight
//! signal, so rapid setting/system-theme bursts cannot grow a queue.

use std::sync::Arc;

use dsh_ui_prelude::futures::StreamExt;
use dsh_ui_prelude::futures::channel::mpsc;
use dsh_ui_prelude::gpui::{Context, Task};

use crate::units::u138a::ThemeRuntime;

/// Keeps a theme observation alive; dropping it unsubscribes the runtime and
/// drops the executor task.
pub struct ThemeRuntimeObservation {
    stop: Option<Box<dyn FnOnce() + Send>>,
    _task: Task<()>,
}

impl Drop for ThemeRuntimeObservation {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

/// Call `cx.notify()` on the observing entity after every published theme
/// snapshot. The channel capacity is one: a second publication while a wake-up
/// is pending intentionally drops into that pending wake-up, and the task
/// drains any synchronous burst before notifying once.
pub fn observe_theme_runtime<V: 'static>(
    runtime: &Arc<ThemeRuntime>,
    cx: &mut Context<V>,
) -> ThemeRuntimeObservation {
    let (tx, mut rx) = mpsc::channel::<()>(1);
    let stop = runtime.subscribe(move |_| {
        let mut tx = tx.clone();
        let _ = tx.try_send(());
    });
    let task = cx.spawn(async move |this, cx| {
        while rx.next().await.is_some() {
            while rx.try_recv().is_ok() {}
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    });
    ThemeRuntimeObservation {
        stop: Some(stop),
        _task: task,
    }
}
