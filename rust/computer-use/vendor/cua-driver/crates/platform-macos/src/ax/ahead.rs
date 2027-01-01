//! Reads the next elements of a walk while the walker works on the current one.
//!
//! An application answers one accessibility question at a time. With a single
//! reader it waits for the next question after each answer. Further readers
//! keep one waiting for it. The walk stays as it is: the walker visits the
//! elements in the same order, within the same limits, and takes what was
//! already read for it.

use super::batch::{ChildrenRead, NodeAttributes};
use super::bindings::{copy_action_names, AXUIElementRef, AXUIElementSetMessagingTimeout};
use super::responsiveness::{waited_out_timeout, AX_MESSAGING_TIMEOUT_SECONDS};
use core_foundation::base::{CFRelease, CFRetain, CFTypeRef};
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Most elements read before the walker asked for them. A walk that stops at
/// one of its limits has read at most this many for nothing.
const MOST: usize = 16;

/// Readers beside the walker. A third did not make a read any faster.
const READERS: usize = 2;

/// What the walker needs of one element.
pub(super) struct Found {
    pub(super) attrs: NodeAttributes,
    /// How long the application took for `attrs`.
    pub(super) waited: Duration,
    /// Its action names, when they were read as well.
    pub(super) actions: Option<Vec<String>>,
}

// SAFETY: a reply is an immutable Core Foundation array, and the element of a
// refused one is a Core Foundation object. Both may be used from any thread,
// and only one thread holds a `Found` at a time.
unsafe impl Send for Found {}

/// The attributes of `element`, and how long the application took for them.
///
/// # Safety
///
/// `element` must be live for as long as the returned value is used.
pub(super) unsafe fn read(element: AXUIElementRef, children: ChildrenRead) -> Found {
    let _ = AXUIElementSetMessagingTimeout(element, AX_MESSAGING_TIMEOUT_SECONDS);
    let started = Instant::now();
    let attrs = NodeAttributes::read(element, children);
    Found {
        attrs,
        waited: started.elapsed(),
        actions: None,
    }
}

/// Reads one element for the walker. False when the application stopped
/// answering, so that no further element is asked for.
fn read_ahead(element: AXUIElementRef, children: ChildrenRead) -> (Found, bool) {
    // SAFETY: `Ahead::work` holds a reference to the element during the call,
    // and the walker holds one for as long as it uses the result.
    unsafe {
        let mut found = read(element, children);
        if let Some(error) = found.attrs.unanswered_error() {
            let goes_on = !waited_out_timeout(error, found.waited);
            return (found, goes_on);
        }
        if matches!(found.attrs, NodeAttributes::Batch(_)) {
            found.actions = Some(copy_action_names(element));
        }
        (found, true)
    }
}

/// One element of a list handed to [`Ahead::offer`].
#[derive(Clone, Copy)]
pub(super) struct Ticket {
    list: u64,
    position: usize,
}

enum Slot<T> {
    Reading,
    Ready(T),
}

/// The children of one element, each with a reference of its own.
struct List<T> {
    id: u64,
    children: Vec<usize>,
    read: ChildrenRead,
    /// The first child nobody has begun to read.
    next: usize,
    slots: HashMap<usize, Slot<T>>,
}

struct State<T> {
    /// From the top of the walk down to where the walker is.
    lists: Vec<List<T>>,
    /// Elements being read or waiting for the walker.
    held: usize,
    last: u64,
    ended: bool,
}

/// What the walker and the readers share during one walk.
pub(super) struct Ahead<T = Found> {
    state: Mutex<State<T>>,
    changed: Condvar,
    read: fn(AXUIElementRef, ChildrenRead) -> (T, bool),
}

impl Ahead {
    pub(super) fn new() -> Self {
        Self::with(read_ahead)
    }
}

impl<T> Ahead<T> {
    fn with(read: fn(AXUIElementRef, ChildrenRead) -> (T, bool)) -> Self {
        Self {
            state: Mutex::new(State {
                lists: Vec::new(),
                held: 0,
                last: 0,
                ended: false,
            }),
            changed: Condvar::new(),
            read,
        }
    }

    fn state(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State<T>>) -> MutexGuard<'a, State<T>> {
        self.changed
            .wait(state)
            .unwrap_or_else(|error| error.into_inner())
    }

    /// Hands over the children the walker visits next, in their order. The
    /// walker reads the first itself. `None` when there is nothing to gain.
    ///
    /// # Safety
    ///
    /// Every child must be live during this call.
    pub(super) unsafe fn offer(
        &self,
        children: &[AXUIElementRef],
        read: ChildrenRead,
    ) -> Option<u64> {
        if children.len() < 2 {
            return None;
        }
        for &child in children {
            CFRetain(child as CFTypeRef);
        }
        let mut state = self.state();
        state.last += 1;
        let id = state.last;
        state.lists.push(List {
            id,
            children: children.iter().map(|&child| child as usize).collect(),
            read,
            next: 1,
            slots: HashMap::new(),
        });
        drop(state);
        self.changed.notify_all();
        Some(id)
    }

    pub(super) fn ticket(list: Option<u64>, position: usize) -> Option<Ticket> {
        list.map(|list| Ticket { list, position })
    }

    /// What was read for this element, waiting for it if it is being read.
    /// `None` when the walker has to read it itself.
    pub(super) fn take(&self, ticket: Ticket) -> Option<T> {
        let mut state = self.state();
        loop {
            let list = state.lists.iter_mut().rfind(|list| list.id == ticket.list)?;
            match list.slots.remove(&ticket.position) {
                Some(Slot::Ready(found)) => {
                    state.held -= 1;
                    drop(state);
                    self.changed.notify_all();
                    return Some(found);
                }
                Some(Slot::Reading) => {
                    list.slots.insert(ticket.position, Slot::Reading);
                    state = self.wait(state);
                }
                None => {
                    list.next = list.next.max(ticket.position + 1);
                    return None;
                }
            }
        }
    }

    /// The walker is through with this list.
    pub(super) fn finish(&self, list: Option<u64>) {
        let Some(id) = list else { return };
        let mut state = self.state();
        let Some(at) = state.lists.iter().rposition(|list| list.id == id) else {
            return;
        };
        let list = state.lists.remove(at);
        // One still being read is counted off by its reader.
        state.held -= list
            .slots
            .values()
            .filter(|slot| matches!(slot, Slot::Ready(_)))
            .count();
        drop(state);
        self.changed.notify_all();
        for child in list.children {
            // SAFETY: `offer` took this reference.
            unsafe { CFRelease(child as CFTypeRef) };
        }
    }

    /// Ends [`Self::work`].
    fn end(&self) {
        self.state().ended = true;
        self.changed.notify_all();
    }

    /// One reader: reads until the walk ends.
    fn work(&self) {
        let mut state = self.state();
        while !state.ended {
            // The innermost list is the one the walker needs first.
            let next = if state.held < MOST {
                state
                    .lists
                    .iter_mut()
                    .rfind(|list| list.next < list.children.len())
            } else {
                None
            };
            let Some(list) = next else {
                state = self.wait(state);
                continue;
            };
            let (id, position, read) = (list.id, list.next, list.read);
            let element = list.children[position] as AXUIElementRef;
            list.next += 1;
            list.slots.insert(position, Slot::Reading);
            // SAFETY: the list holds a reference; this one outlasts the list
            // when the walker is through with it first.
            unsafe { CFRetain(element as CFTypeRef) };
            state.held += 1;
            drop(state);
            let (found, goes_on) = (self.read)(element, read);
            state = self.state();
            if !goes_on {
                state.ended = true;
            }
            match state.lists.iter_mut().rfind(|list| list.id == id) {
                Some(list) => {
                    list.slots.insert(position, Slot::Ready(found));
                }
                None => state.held -= 1,
            }
            self.changed.notify_all();
            unsafe { CFRelease(element as CFTypeRef) };
        }
    }
}

impl<T: Send> Ahead<T> {
    /// Runs `walk` with the readers beside it.
    pub(super) fn beside<R>(&self, walk: impl FnOnce() -> R) -> R {
        /// Ends the readers also when the walk panics: the scope waits for them.
        struct End<'a, T>(&'a Ahead<T>);
        impl<T> Drop for End<'_, T> {
            fn drop(&mut self) {
                self.0.end();
            }
        }
        std::thread::scope(|scope| {
            let _end = End(self);
            for _ in 0..READERS {
                // Without a thread the walker reads everything itself.
                let _ = std::thread::Builder::new()
                    .name("ax-ahead".into())
                    .spawn_scoped(scope, || self.work());
            }
            walk()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_foundation::base::TCFType;
    use core_foundation::string::CFString;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    fn elements(count: usize) -> Vec<CFString> {
        // Long enough that none is stored in the pointer itself.
        (0..count)
            .map(|n| CFString::new(&format!("an element of the walk, number {n}")))
            .collect()
    }

    fn pointers(elements: &[CFString]) -> Vec<AXUIElementRef> {
        elements
            .iter()
            .map(|element| element.as_CFTypeRef() as AXUIElementRef)
            .collect()
    }

    fn name(element: AXUIElementRef) -> String {
        unsafe { CFString::wrap_under_get_rule(element as _) }.to_string()
    }

    fn named(element: AXUIElementRef, _: ChildrenRead) -> (String, bool) {
        std::thread::sleep(Duration::from_micros(200));
        (name(element), true)
    }

    #[test]
    fn the_walker_gets_every_element_in_its_order() {
        let ahead = Ahead::with(named);
        let (outer, inner) = (elements(40), elements(7));
        let mut early = 0;
        ahead.beside(|| unsafe {
            let list = ahead.offer(&pointers(&outer), ChildrenRead::Batched);
            for (position, element) in outer.iter().enumerate() {
                if let Some(found) = ahead.take(Ahead::<String>::ticket(list, position).unwrap()) {
                    assert_eq!(found, element.to_string());
                    early += 1;
                }
                // Each has children of its own, which are needed first.
                let below = ahead.offer(&pointers(&inner), ChildrenRead::Batched);
                for (position, element) in inner.iter().enumerate() {
                    let ticket = Ahead::<String>::ticket(below, position).unwrap();
                    if let Some(found) = ahead.take(ticket) {
                        assert_eq!(found, element.to_string());
                    }
                }
                ahead.finish(below);
            }
            ahead.finish(list);
        });
        assert!(early > 0);
        let state = ahead.state();
        assert!(state.lists.is_empty() && state.held == 0);
    }

    #[test]
    fn a_walk_that_stops_early_has_read_few_elements_for_nothing() {
        static READ: AtomicUsize = AtomicUsize::new(0);
        let ahead = Ahead::with(|_, _| {
            READ.fetch_add(1, SeqCst);
            ((), true)
        });
        let many = elements(500);
        ahead.beside(|| unsafe {
            let list = ahead.offer(&pointers(&many), ChildrenRead::Batched);
            while READ.load(SeqCst) < MOST {
                std::thread::yield_now();
            }
            std::thread::sleep(Duration::from_millis(20));
            ahead.finish(list);
        });
        assert_eq!(READ.load(SeqCst), MOST);
        // The lists gave back what they held.
        for element in &many {
            assert_eq!(element.retain_count(), 1);
        }
    }

    #[test]
    fn an_application_that_stopped_answering_is_not_asked_again() {
        static READ: AtomicUsize = AtomicUsize::new(0);
        let ahead = Ahead::with(|_, _| {
            READ.fetch_add(1, SeqCst);
            ((), false)
        });
        let some = elements(9);
        ahead.beside(|| unsafe {
            let list = ahead.offer(&pointers(&some), ChildrenRead::Batched);
            while READ.load(SeqCst) == 0 {
                std::thread::yield_now();
            }
            assert!(ahead.take(Ahead::<()>::ticket(list, 1).unwrap()).is_some());
            // Each reader may have been asking already, but asks no more.
            let next = Ahead::<()>::ticket(list, READERS + 1).unwrap();
            assert!(ahead.take(next).is_none());
            ahead.finish(list);
        });
        assert!(READ.load(SeqCst) <= READERS);
    }
}
