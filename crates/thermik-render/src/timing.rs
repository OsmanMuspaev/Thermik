//! Per-pass timing: GPU timestamps when the adapter can write them, CPU encode time otherwise.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use thermik_diag::{FrameStats, TimingSource};

/// The graph never has more passes than this, so one query set covers a frame.
const MAX_TIMED_PASSES: u32 = 8;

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

/// Measures each pass of one frame.
///
/// Encoder-level timestamp writes need `TIMESTAMP_QUERY` and
/// `TIMESTAMP_QUERY_INSIDE_ENCODERS`; an adapter with only `TIMESTAMP_QUERY` cannot write a
/// query, so it gets CPU encode timings labelled as such instead.
pub(crate) struct PassTimer {
    mode: Mode,
    started: Instant,
    queries: Option<wgpu::QuerySet>,
    resolved: Option<wgpu::Buffer>,
    readback: Option<wgpu::Buffer>,
    readback_state: Readback,
    /// A buffer was copied into this frame and still needs `map_async` after submit.
    pending_map: bool,
    period_ms: f64,
    query_index: u32,
    pending_names: Vec<&'static str>,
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
        let (queries, resolved, readback) = if gpu_timestamps {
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
            let readback = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("thermik timestamp readback"),
                size: byte_count,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            (Some(queries), Some(resolved), Some(readback))
        } else {
            (None, None, None)
        };
        Self {
            mode,
            started: Instant::now(),
            queries,
            resolved,
            readback,
            readback_state: Readback::Free,
            pending_map: false,
            period_ms: f64::from(queue.get_timestamp_period()) / 1e6,
            query_index: 0,
            pending_names: Vec::new(),
            cpu_mark: None,
        }
    }

    /// Collects a completed GPU readback and resets the per-frame state.
    pub(crate) fn begin_frame(&mut self, stats: &mut FrameStats) {
        if matches!(self.readback_state, Readback::Ready) {
            let buffer = self.readback.as_ref().expect("gpu mode has a readback");
            if let Ok(view) = buffer.slice(..).get_mapped_range() {
                let count = self.pending_names.len().min(MAX_TIMED_PASSES as usize);
                for (index, name) in self.pending_names[..count].iter().enumerate() {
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
                        self.started.elapsed(),
                        name,
                        TimingSource::GpuTimestamp,
                        Duration::from_secs_f64(ticks as f64 * self.period_ms / 1000.0),
                    );
                }
                drop(view);
                buffer.unmap();
            }
            self.readback_state = Readback::Free;
        }
        self.query_index = 0;
        self.pending_names.clear();
    }

    /// Marks the start of one pass.
    pub(crate) fn begin_pass(&mut self, name: &'static str, encoder: &mut wgpu::CommandEncoder) {
        self.pending_names.push(name);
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
                let name = *self.pending_names.last().expect("begin_pass ran");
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

    /// Copies the frame's timestamps into the readback buffer, if one is free.
    pub(crate) fn finish(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if self.mode != Mode::GpuTimestamp || self.query_index == 0 {
            return;
        }
        if !matches!(self.readback_state, Readback::Free) {
            return;
        }
        let queries = self.queries.as_ref().expect("gpu mode has a query set");
        let resolved = self
            .resolved
            .as_ref()
            .expect("gpu mode has a resolve buffer");
        let readback = self.readback.as_ref().expect("gpu mode has a readback");
        let range = 0..self.query_index * 2;
        encoder.resolve_query_set(queries, range, resolved, 0);
        encoder.copy_buffer_to_buffer(resolved, 0, readback, 0, self.query_index as u64 * 16);
        self.readback_state = Readback::Pending(Arc::new(AtomicBool::new(false)));
        self.pending_map = true;
    }

    /// Arms the readback after submit and polls without waiting for the GPU.
    pub(crate) fn after_submit(&mut self, device: &wgpu::Device) {
        if self.mode != Mode::GpuTimestamp {
            return;
        }
        let _ = device.poll(wgpu::PollType::Poll);
        if let Readback::Pending(flag) = &self.readback_state {
            if flag.load(Ordering::Acquire) {
                self.readback_state = Readback::Ready;
            }
        }
        if self.pending_map {
            self.pending_map = false;
            if let Readback::Pending(flag) = &self.readback_state {
                let flag = Arc::clone(flag);
                let readback = self.readback.as_ref().expect("gpu mode has a readback");
                readback.map_async(wgpu::MapMode::Read, .., move |result| {
                    if result.is_ok() {
                        flag.store(true, Ordering::Release);
                    }
                });
            }
        }
    }
}
