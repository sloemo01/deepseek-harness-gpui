//! Buffers shared between the CPU and the GPU.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// Buffers at or below four times this size are always kept.
const SHRINK_FLOOR: u64 = 1 << 18;

/// The GPU may still read the buffer.
const IN_USE: u8 = 0;
/// The buffer is mapped and can be written.
const READY: u8 = 1;
/// Mapping failed, as after a lost device: the buffer is of no more use.
const FAILED: u8 = 2;

/// Buffers the CPU writes and the GPU reads without a copy in between.
///
/// A copy command in every frame makes Metal keep about 60 MB of driver
/// memory while a window draws. Each frame writes into a buffer no earlier
/// frame still uses, so the ring grows to the number of frames in flight.
pub(super) struct SharedBuffers {
    usage: wgpu::BufferUsages,
    ring: Vec<(wgpu::Buffer, Arc<AtomicU8>)>,
}

impl Default for SharedBuffers {
    fn default() -> Self {
        Self::new(wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE)
    }
}

impl SharedBuffers {
    /// The feature that lets the GPU read a buffer the CPU has mapped.
    pub(super) const FEATURE: wgpu::Features = wgpu::Features::MAPPABLE_PRIMARY_BUFFERS;

    pub(super) fn new(usage: wgpu::BufferUsages) -> Self {
        Self { usage, ring: Vec::new() }
    }

    /// Write `data`, whose length is a multiple of four, into a buffer of its
    /// own for this frame. Submit the frame, then [`Self::give_back`] it.
    pub(super) fn write(&mut self, device: &wgpu::Device, data: &[u8]) -> wgpu::Buffer {
        let needed = (data.len() as u64).max(wgpu::COPY_BUFFER_ALIGNMENT);
        let wanted = needed.next_power_of_two().max(4096);
        let mut ready = None;
        // Buffers far from the wanted size go once the GPU is done with them.
        self.ring.retain(|(buffer, state)| match state.load(Ordering::Acquire) {
            IN_USE => true,
            READY if buffer.size() >= needed && buffer.size() <= wanted.max(SHRINK_FLOOR) * 4 => {
                if ready.is_some() {
                    return true;
                }
                ready = Some(buffer.clone());
                false
            }
            _ => false,
        });
        let buffer = ready.unwrap_or_else(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shared"),
                size: wanted,
                usage: self.usage | wgpu::BufferUsages::MAP_WRITE,
                mapped_at_creation: true,
            })
        });
        if !data.is_empty() {
            buffer
                .get_mapped_range_mut(..data.len() as u64)
                .expect("the buffer is mapped and the length a multiple of four")
                .copy_from_slice(data);
        }
        buffer.unmap();
        buffer
    }

    /// Take back the buffer of a submitted frame: it is free again as soon as
    /// the GPU has read it.
    pub(super) fn give_back(&mut self, buffer: wgpu::Buffer) {
        let state = Arc::new(AtomicU8::new(IN_USE));
        let mapped = state.clone();
        buffer.map_async(wgpu::MapMode::Write, .., move |result| {
            mapped.store(if result.is_ok() { READY } else { FAILED }, Ordering::Release);
        });
        self.ring.push((buffer, state));
    }

    pub(super) fn bytes(&self) -> usize {
        self.ring.iter().map(|(buffer, _)| buffer.size() as usize).sum()
    }
}
