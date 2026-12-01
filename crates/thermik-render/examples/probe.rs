//! Reports what the machine's GPU adapters offer and whether their timestamp
//! queries can actually be written.
//!
//! Run with `cargo run -p thermik-render --example probe`. The output is the
//! evidence behind the timestamp-query findings in `docs/*/rendering.md`, so it
//! prints facts, not conclusions.

use std::time::Instant;

const WORKGROUPS: u32 = 4096;
const WORKGROUP_SIZE: u32 = 64;
const SAMPLES: usize = 5;

const SHADER: &str = r#"
@group(0) @binding(0) var<storage, read_write> data: array<u32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    var value = id.x;
    for (var i = 0u; i < 256u; i = i + 1u) {
        value = value * 1664525u + 1013904223u;
    }
    data[id.x] = value;
}
"#;

fn main() {
    pollster::block_on(run());
}

async fn run() {
    let instance = wgpu::Instance::default();
    let adapters = instance.enumerate_adapters(wgpu::Backends::all()).await;

    if adapters.is_empty() {
        println!("no adapters found");
        return;
    }

    for (index, adapter) in adapters.iter().enumerate() {
        if index > 0 {
            println!();
        }
        report(adapter).await;
    }
}

async fn report(adapter: &wgpu::Adapter) {
    let info = adapter.get_info();
    let features = adapter.features();

    println!("adapter      {}", info.name);
    println!("backend      {:?}", info.backend);
    println!("device type  {:?}", info.device_type);
    println!("driver       {} {}", info.driver, info.driver_info);
    println!("features     {features:?}");

    let query = features.contains(wgpu::Features::TIMESTAMP_QUERY);
    let encoders = features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
    let passes = features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES);
    println!("timestamp query");
    println!("  TIMESTAMP_QUERY                 {query}");
    println!("  TIMESTAMP_QUERY_INSIDE_ENCODERS {encoders}");
    println!("  TIMESTAMP_QUERY_INSIDE_PASSES   {passes}");

    if !query {
        println!("measurement  skipped: the adapter has no timestamp queries");
        return;
    }

    match measure(adapter, encoders).await {
        Some(outcome) => outcome.report(),
        None => println!("measurement  failed: the device could not be created"),
    }
}

struct Outcome {
    /// GPU time of one pass, in microseconds, when timestamps could be written.
    pass_us: Option<Vec<f64>>,
    /// Why the pass was not measurable, or the caveat under which it was.
    note: Option<String>,
    /// Wall clock from submit to a finished poll, in microseconds.
    round_trip_us: Vec<f64>,
}

impl Outcome {
    fn report(&self) {
        println!("measurement");
        match &self.pass_us {
            Some(samples) => {
                println!(
                    "  pass        {:.1} us, median of {} ({}x{} invocations, 256 steps each)",
                    median(samples),
                    samples.len(),
                    WORKGROUPS,
                    WORKGROUP_SIZE
                );
            }
            None => println!("  pass        not measurable"),
        }
        if let Some(note) = &self.note {
            println!("  note");
            for line in note.lines().filter(|line| !line.trim().is_empty()) {
                println!("    {line}");
            }
        }
        println!(
            "  round trip  {:.1} us, median of {} (submit, then wait for the GPU)",
            median(&self.round_trip_us),
            self.round_trip_us.len()
        );
    }
}

async fn measure(adapter: &wgpu::Adapter, can_write_timestamps: bool) -> Option<Outcome> {
    let required = if can_write_timestamps {
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
    } else {
        wgpu::Features::TIMESTAMP_QUERY
    };

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("probe"),
            required_features: required,
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::Off,
        })
        .await
        .ok()?;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("probe"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });

    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("probe"),
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });

    let data = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("data"),
        size: u64::from(WORKGROUPS) * u64::from(WORKGROUP_SIZE) * 4,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("probe"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: data.as_entire_binding(),
        }],
    });

    let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("probe"),
        ty: wgpu::QueryType::Timestamp,
        count: 2,
    });

    // A buffer cannot be both a query resolve target and mappable, so the ticks
    // land here first and are copied into a readable buffer.
    let resolved = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("resolved"),
        size: 16,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: 16,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    // When the flag is missing the write is still attempted: whether wgpu
    // rejects it at record time, at submit time or not at all is the finding.
    let (pass_us, note) = if can_write_timestamps {
        let samples = sample_pass(
            &device,
            &queue,
            &queries,
            &resolved,
            &readback,
            &pipeline,
            &bind_group,
        )
        .await;
        (Some(samples), None)
    } else {
        let attempt = attempt_unflagged(
            &device,
            &queue,
            &queries,
            &resolved,
            &readback,
            &pipeline,
            &bind_group,
        )
        .await;
        match attempt {
            Ok(samples) => {
                let note = "measured without TIMESTAMP_QUERY_INSIDE_ENCODERS, which wgpu does not \
                            report for this adapter";
                (Some(samples), Some(note.to_string()))
            }
            Err(error) => (None, Some(error)),
        }
    };

    let mut round_trip_us = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let recorded = encode_pass(&device, &pipeline, &bind_group);
        let started = Instant::now();
        queue.submit(Some(recorded));
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .ok()?;
        round_trip_us.push(started.elapsed().as_secs_f64() * 1e6);
    }

    Some(Outcome {
        pass_us,
        note,
        round_trip_us,
    })
}

/// Records one compute pass, ready to be submitted.
fn encode_pass(
    device: &wgpu::Device,
    pipeline: &wgpu::ComputePipeline,
    bind_group: &wgpu::BindGroup,
) -> wgpu::CommandBuffer {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("probe"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("probe"),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.dispatch_workgroups(WORKGROUPS, 1, 1);
    }
    encoder.finish()
}

/// Runs the pass `SAMPLES` times and returns the GPU time of each run.
async fn sample_pass(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    queries: &wgpu::QuerySet,
    resolved: &wgpu::Buffer,
    readback: &wgpu::Buffer,
    pipeline: &wgpu::ComputePipeline,
    bind_group: &wgpu::BindGroup,
) -> Vec<f64> {
    let period = f64::from(queue.get_timestamp_period());
    let mut samples = Vec::with_capacity(SAMPLES);

    for _ in 0..SAMPLES {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("probe"),
        });
        encoder.write_timestamp(queries, 0);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("probe"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.dispatch_workgroups(WORKGROUPS, 1, 1);
        }
        encoder.write_timestamp(queries, 1);
        encoder.resolve_query_set(queries, 0..2, resolved, 0);
        encoder.copy_buffer_to_buffer(resolved, 0, readback, 0, 16);
        queue.submit(Some(encoder.finish()));

        let ticks = match read_ticks(device, readback).await {
            Some(ticks) => ticks,
            None => break,
        };
        samples.push(ticks as f64 * period / 1000.0);
    }

    samples
}

async fn read_ticks(device: &wgpu::Device, readback: &wgpu::Buffer) -> Option<u64> {
    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .ok()?;
    receiver.recv().ok()?.ok()?;

    let ticks = {
        let mapped = slice.get_mapped_range().ok()?;
        let start = u64::from_le_bytes(mapped[0..8].try_into().ok()?);
        let end = u64::from_le_bytes(mapped[8..16].try_into().ok()?);
        end.saturating_sub(start)
    };
    readback.unmap();
    Some(ticks)
}

/// Runs the timestamped pass on a device that does not claim to support writing
/// timestamps, and reports what wgpu does about it.
async fn attempt_unflagged(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    queries: &wgpu::QuerySet,
    resolved: &wgpu::Buffer,
    readback: &wgpu::Buffer,
    pipeline: &wgpu::ComputePipeline,
    bind_group: &wgpu::BindGroup,
) -> Result<Vec<f64>, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);

    let samples = sample_pass(
        device, queue, queries, resolved, readback, pipeline, bind_group,
    )
    .await;

    if let Some(error) = scope.pop().await {
        return Err(error.to_string());
    }
    if samples.is_empty() {
        return Err("the timestamps could not be read back".to_string());
    }
    if samples.iter().all(|sample| *sample <= 0.0) {
        return Err("the timestamps resolved to the same value".to_string());
    }
    Ok(samples)
}

fn median(samples: &[f64]) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}
