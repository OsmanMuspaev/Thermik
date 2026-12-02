//! Per-pass timing: GPU timestamps when the adapter can write them, CPU encode time otherwise.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use thermik_diag::{FrameStats, TimingSource};

/// The graph never has more passes than this, so one query set covers a frame.
const MAX_TIMED_PASSES: u32 = 8;

/// Readback buffers kept in flight at once.
///
/// One is not enough: frame N's copy can still be waiting for the GPU while frame N+1 is encoded.
/// A frame that finds every buffer busy drops its timestamps, which is honest, instead of
/// borrowing a buffer that still describes a different frame.
const READBACK_SLOTS: usize = 3;

/// Where a pass duration came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Timestamp pairs around each pass, resolved after submit.
    GpuTimestamp,
    /// A CPU `Instant` around the `encode_*` call.
    CpuEncode,
}

/// Whether a readback buffer is free, waiting for the GPU, or ready to be read.
enum Readback {
    Free,
    Pending(Arc<AtomicBool>),
    Ready,
}

/// Names of the passes encoded in the frame being built.
///
/// A readback slot owns the batch it was written for, so a late map cannot pick up names from a
/// later frame. The helper keeps that rule testable without a device.
#[derive(Default)]
struct PassNames {
    current: Vec<&'static str>,
}

impl PassNames {
    /// Starts a new frame, forgetting names that were never submitted.
    fn begin_frame(&mut self) {
        self.current.clear();
    }

    /// Adds one pass in the order it was encoded.
    fn push(&mut self, name: &'static str) {
        self.current.push(name);
    }

    /// The most recently encoded pass, used by CPU timings.
    fn last(&self) -> Option<&'static str> {
        self.current.last().copied()
    }

    /// Moves the frame's names into a readback slot.
    fn move_to(&mut self, destination: &mut Vec<&'static str>) -> bool {
        if self.current.is_empty() {
            return false;
        }
        *destination = std::mem::take(&mut self.current);
        true
    }
}

/// One readback buffer and the frame whose timestamps it holds.
///
/// The names travel with the buffer they were written for. Keeping them in one list and clearing
/// it every frame is what applied one frame's names to another frame's data once the readback
/// arrived late.
struct Slot {
    buffer: wgpu::Buffer,
    state: Readback,
    /// Pass names of the frame in this buffer, in the order the passes were encoded.
    names: Vec<&'static str>,
    /// When that frame started, so the warmup gate judges the frame that was measured.
    elapsed: Duration,
    /// The buffer was copied into and still needs `map_async` after submit.
    needs_map: bool,
}

/// Measures each pass of one frame.
///
/// Encoder-level timestamp writes need `TIMESTAMP_QUERY` and
/// `TIMESTAMP_QUERY_INSIDE_ENCODERS`; an adapter with only `TIMESTAMP_QUERY` cannot write a
/// query, so it gets CPU encode timings labelled as such instead. The two sources never share a
/// sample: a pass is recorded under the label of the measurement that produced it.
pub(crate) struct PassTimer {
    mode: Mode,
    started: Instant,
    queries: Option<wgpu::QuerySet>,
    resolved: Option<wgpu::Buffer>,
    slots: Vec<Slot>,
    period_ms: f64,
    query_index: u32,
    names: PassNames,
    cpu_mark: Option<Instant>,
}

impl PassTimer {
    /// Creates the query resources only when the adapter can actually write timestamps.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, gpu_timestamps: bool) -> Self {
        let mode = if gpu_timestamps {
            Mode::GpuTimestamp
        } else {
            Mode::CpuEncode
        };
        let (queries, resolved, slots) = if gpu_timestamps {
            let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("thermik pass timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: MAX_TIMED_PASSES * 2,
            });
            let byte_count = u64::from(MAX_TIMED_PASSES * 2) * 8;
            let resolved = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("thermik timestamp resolve"),
                size: byte_count,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let slots = (0..READBACK_SLOTS)
                .map(|_| Slot {
                    buffer: device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("thermik timestamp readback"),
                        size: byte_count,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    }),
                    state: Readback::Free,
                    names: Vec::new(),
                    elapsed: Duration::ZERO,
                    needs_map: false,
                })
                .collect();
            (Some(queries), Some(resolved), slots)
        } else {
            (None, None, Vec::new())
        };
        Self {
            mode,
            started: Instant::now(),
            queries,
            resolved,
            slots,
            period_ms: f64::from(queue.get_timestamp_period()) / 1e6,
            query_index: 0,
            names: PassNames::default(),
            cpu_mark: None,
        }
    }

    /// Collects every completed GPU readback and resets the per-frame state.
    pub(crate) fn begin_frame(&mut self, stats: &mut FrameStats) {
        for slot in &mut self.slots {
            if !matches!(slot.state, Readback::Ready) {
                continue;
            }
            if let Ok(view) = slot.buffer.slice(..).get_mapped_range() {
                let count = slot.names.len().min(MAX_TIMED_PASSES as usize);
                for (index, name) in slot.names[..count].iter().enumerate() {
                    let offset = index * 16;
                    if offset + 16 > view.len() {
                        break;
                    }
                    let start =
                        u64::from_le_bytes(view[offset..offset + 8].try_into().expect("8 bytes"));
                    let end = u64::from_le_bytes(
                        view[offset + 8..offset + 16].try_into().expect("8 bytes"),
                    );
                    let ticks = end.saturating_sub(start);
                    stats.record_pass(
                        slot.elapsed,
                        name,
                        TimingSource::GpuTimestamp,
                        Duration::from_secs_f64(ticks as f64 * self.period_ms / 1000.0),
                    );
                }
                drop(view);
                slot.buffer.unmap();
            }
            slot.state = Readback::Free;
        }
        self.query_index = 0;
        self.names.begin_frame();
    }

    /// Marks the start of one pass.
    pub(crate) fn begin_pass(&mut self, name: &'static str, encoder: &mut wgpu::CommandEncoder) {
        self.names.push(name);
        match self.mode {
            Mode::CpuEncode => self.cpu_mark = Some(Instant::now()),
            Mode::GpuTimestamp => {
                let queries = self.queries.as_ref().expect("gpu mode has a query set");
                encoder.write_timestamp(queries, self.query_index * 2);
            }
        }
    }

    /// Marks the end of one pass and records it when the source is CPU encode.
    pub(crate) fn end_pass(&mut self, stats: &mut FrameStats, encoder: &mut wgpu::CommandEncoder) {
        match self.mode {
            Mode::CpuEncode => {
                let duration = self.cpu_mark.expect("begin_pass ran").elapsed();
                let name = self.names.last().expect("begin_pass ran");
                stats.record_pass(
                    self.started.elapsed(),
                    name,
                    TimingSource::CpuEncode,
                    duration,
                );
            }
            Mode::GpuTimestamp => {
                let queries = self.queries.as_ref().expect("gpu mode has a query set");
                encoder.write_timestamp(queries, self.query_index * 2 + 1);
                self.query_index += 1;
            }
        }
    }

    /// Copies the frame's timestamps into a free readback buffer, together with their names.
    pub(crate) fn finish(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if self.mode != Mode::GpuTimestamp || self.query_index == 0 {
            return;
        }
        let Some(slot) = self
            .slots
            .iter_mut()
            .find(|slot| matches!(slot.state, Readback::Free))
        else {
            // Every buffer still belongs to an earlier frame. The timestamps of this one are
            // dropped rather than written over a buffer whose names would then be wrong.
            return;
        };
        // The names move with this frame's copy. A later `begin_frame` cannot take them away.
        self.names.move_to(&mut slot.names);
        let queries = self.queries.as_ref().expect("gpu mode has a query set");
        let resolved = self
            .resolved
            .as_ref()
            .expect("gpu mode has a resolve buffer");
        let range = 0..self.query_index * 2;
        // One resolve buffer serves every slot: submissions run in order, so this frame's copy
        // completes before the next frame resolves into the same buffer.
        encoder.resolve_query_set(queries, range, resolved, 0);
        encoder.copy_buffer_to_buffer(resolved, 0, &slot.buffer, 0, self.query_index as u64 * 16);
        slot.elapsed = self.started.elapsed();
        slot.state = Readback::Pending(Arc::new(AtomicBool::new(false)));
        slot.needs_map = true;
    }

    /// Arms the readback after submit and polls without waiting for the GPU.
    pub(crate) fn after_submit(&mut self, device: &wgpu::Device) {
        if self.mode != Mode::GpuTimestamp {
            return;
        }
        let _ = device.poll(wgpu::PollType::Poll);
        for slot in &mut self.slots {
            let mapped = match &slot.state {
                Readback::Pending(flag) => flag.load(Ordering::Acquire),
                _ => false,
            };
            if mapped {
                slot.state = Readback::Ready;
            }
            if slot.needs_map {
                slot.needs_map = false;
                if let Readback::Pending(flag) = &slot.state {
                    let flag = Arc::clone(flag);
                    // A failed map frees the buffer as well: reading it then records nothing,
                    // which beats a slot that waits forever for a callback that will not come.
                    slot.buffer
                        .map_async(wgpu::MapMode::Read, .., move |_result| {
                            flag.store(true, Ordering::Release);
                        });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_readback_keeps_the_names_of_its_own_frame() {
        let mut names = PassNames::default();
        names.begin_frame();
        names.push("shadow");
        names.push("scene");
        let mut late_slot = Vec::new();
        assert!(names.move_to(&mut late_slot));

        // The next frame starts before the readback arrives.
        names.begin_frame();
        names.push("upscale");

        assert_eq!(late_slot, vec!["shadow", "scene"]);
        assert_eq!(names.last(), Some("upscale"));
    }

    #[test]
    fn a_frame_without_passes_does_not_overwrite_a_slot() {
        let mut names = PassNames::default();
        let mut slot = vec!["earlier"];
        names.begin_frame();

        assert!(!names.move_to(&mut slot));
        assert_eq!(slot, vec!["earlier"]);
    }
}
