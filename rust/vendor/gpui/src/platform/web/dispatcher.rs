use crate::{PlatformDispatcher, TaskLabel};
use async_task::Runnable;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Duration,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

/// Upper bound on how long one queue drain runs before yielding to the
/// browser so input, layout, and `requestAnimationFrame` callbacks can run.
const DRAIN_BUDGET_MS: f64 = 8.0;

/// Initial run-queue capacity; the queue keeps its high-water capacity.
const RUN_QUEUE_CAPACITY: usize = 256;

thread_local! {
    static RUN_QUEUE: RefCell<VecDeque<Runnable>> =
        RefCell::new(VecDeque::with_capacity(RUN_QUEUE_CAPACITY));
    static DRAIN_POSTED: Cell<bool> = const { Cell::new(false) };
    static SCHEDULER: Scheduler = Scheduler::new();
}

/// Posts drain requests through a `MessageChannel`. Its messages are
/// macrotasks without `setTimeout`'s nesting clamp, and unlike microtasks
/// they let the browser render and dispatch input between drains.
struct Scheduler {
    sender: web_sys::MessagePort,
    _receiver: web_sys::MessagePort,
    _on_message: Closure<dyn FnMut(JsValue)>,
}

impl Scheduler {
    fn new() -> Self {
        let channel = web_sys::MessageChannel::new().expect("MessageChannel is unavailable");
        let on_message = Closure::<dyn FnMut(JsValue)>::new(|_| drain_run_queue());
        let receiver = channel.port1();
        receiver.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        Self {
            sender: channel.port2(),
            _receiver: receiver,
            _on_message: on_message,
        }
    }

    fn post(&self) {
        self.sender
            .post_message(&JsValue::NULL)
            .expect("MessagePort.postMessage failed");
    }
}

fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now())
}

fn post_drain() {
    if !DRAIN_POSTED.replace(true) {
        SCHEDULER.with(Scheduler::post);
    }
}

fn drain_run_queue() {
    let start = now_ms();
    loop {
        // Release the queue borrow before running: runnables enqueue more work.
        let Some(runnable) = RUN_QUEUE.with_borrow_mut(VecDeque::pop_front) else {
            DRAIN_POSTED.set(false);
            return;
        };
        runnable.run();
        if now_ms() - start > DRAIN_BUDGET_MS {
            break;
        }
    }
    if RUN_QUEUE.with_borrow(VecDeque::is_empty) {
        DRAIN_POSTED.set(false);
    } else {
        SCHEDULER.with(Scheduler::post);
    }
}

/// Single-threaded dispatcher for the browser main thread.
///
/// Background and foreground work share one queue: wasm32-unknown-unknown has
/// no threads, so "background" futures run cooperatively between foreground
/// tasks. Futures that block a thread are therefore not supported.
pub(crate) struct WebDispatcher;

impl WebDispatcher {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl PlatformDispatcher for WebDispatcher {
    fn is_main_thread(&self) -> bool {
        true
    }

    fn dispatch(&self, runnable: Runnable, _label: Option<TaskLabel>) {
        RUN_QUEUE.with_borrow_mut(|queue| queue.push_back(runnable));
        post_drain();
    }

    fn dispatch_on_main_thread(&self, runnable: Runnable) {
        RUN_QUEUE.with_borrow_mut(|queue| queue.push_back(runnable));
        post_drain();
    }

    fn dispatch_after(&self, duration: Duration, runnable: Runnable) {
        let callback = Closure::once_into_js(move || {
            RUN_QUEUE.with_borrow_mut(|queue| queue.push_back(runnable));
            post_drain();
        });
        let millis = duration.as_millis().min(i32::MAX as u128) as i32;
        web_sys::window()
            .expect("dispatch_after requires a browser window")
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                callback.unchecked_ref(),
                millis,
            )
            .expect("setTimeout failed");
    }
}
