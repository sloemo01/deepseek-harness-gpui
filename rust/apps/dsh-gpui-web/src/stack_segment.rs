//! Global allocator that keeps one spare `stacker` stack segment.
//!
//! GPUI's element and layout recursion runs under `#[stacksafe]`. On
//! `wasm32-unknown-unknown`, `stacker` cannot read the stack limit, so every
//! outermost stack-safe call allocates a fresh segment of
//! `stacksafe::get_stack_allocation_size()` bytes (2 MiB) from the global
//! allocator and frees it on return, dozens of times per frame. Freed segments
//! let small long-lived allocations land inside them, after which the next
//! segment needs new linear memory: a one-time step of about 2 MiB at an
//! unpredictable turn. Retaining one freed segment and handing it back to the
//! next request of the same layout removes both the churn and the step.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

/// `stacker` rounds its segment to this alignment before allocating.
const SEGMENT_ALIGN: usize = 16;

struct SegmentCache {
    spare: AtomicPtr<u8>,
}

fn is_segment(layout: Layout) -> bool {
    let size = stacksafe::get_stack_allocation_size().div_ceil(SEGMENT_ALIGN) * SEGMENT_ALIGN;
    layout.align() == SEGMENT_ALIGN && layout.size() == size
}

// SAFETY: every path forwards to `System` with the caller's layout, except a
// retained segment, which is only returned for a request of that same layout.
unsafe impl GlobalAlloc for SegmentCache {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let allocated = |address: *mut u8| {
            #[cfg(test)]
            if !address.is_null() {
                measurement::change(layout.size() as isize);
            }
            address
        };
        if is_segment(layout) {
            let spare = self.spare.swap(ptr::null_mut(), Ordering::Relaxed);
            if !spare.is_null() {
                return allocated(spare);
            }
        }
        allocated(unsafe { System.alloc(layout) })
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        #[cfg(test)]
        measurement::change(-(layout.size() as isize));
        if is_segment(layout)
            && self
                .spare
                .compare_exchange(ptr::null_mut(), block, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            return;
        }
        unsafe { System.dealloc(block, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let address = unsafe { System.alloc_zeroed(layout) };
        #[cfg(test)]
        if !address.is_null() {
            measurement::change(layout.size() as isize);
        }
        address
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let address = unsafe { System.realloc(block, layout, new_size) };
        #[cfg(test)]
        if !address.is_null() {
            measurement::change(new_size as isize - layout.size() as isize);
        }
        address
    }
}

#[global_allocator]
static ALLOCATOR: SegmentCache = SegmentCache {
    spare: AtomicPtr::new(ptr::null_mut()),
};

#[cfg(test)]
pub(crate) mod measurement {
    use std::cell::Cell;

    #[derive(Clone, Copy, Default)]
    pub(crate) struct Bytes {
        pub(crate) retained: isize,
        pub(crate) peak: isize,
    }

    thread_local! {
        static SAMPLE: Cell<Option<Bytes>> = const { Cell::new(None) };
    }

    pub(super) fn change(bytes: isize) {
        let _ = SAMPLE.try_with(|sample| {
            if let Some(mut memory) = sample.get() {
                memory.retained += bytes;
                memory.peak = memory.peak.max(memory.retained);
                sample.set(Some(memory));
            }
        });
    }

    pub(crate) fn current() -> Bytes {
        SAMPLE.with(|sample| sample.get().expect("measurement in progress"))
    }

    /// Net live allocation and maximum delta on the caller's thread.
    pub(crate) fn measured(f: impl FnOnce()) -> Bytes {
        SAMPLE.with(|sample| assert!(sample.replace(Some(Bytes::default())).is_none()));
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        let bytes = SAMPLE.with(|sample| sample.replace(None).unwrap());
        if let Err(error) = outcome {
            std::panic::resume_unwind(error);
        }
        bytes
    }
}
