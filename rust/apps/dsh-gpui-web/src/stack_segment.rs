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
        if is_segment(layout) {
            let spare = self.spare.swap(ptr::null_mut(), Ordering::Relaxed);
            if !spare.is_null() {
                return spare;
            }
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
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
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        unsafe { System.realloc(block, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: SegmentCache = SegmentCache {
    spare: AtomicPtr::new(ptr::null_mut()),
};
