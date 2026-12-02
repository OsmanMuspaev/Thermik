# Metrics

**English** · [Русский](../ru/metrics.md)

Every claim is checked with numbers. Target values are set after the first measurements, not
guessed in advance.

| What | How it is measured | Target |
| --- | --- | --- |
| Simplicity | Lines of code to a window with a rotating model | ~10–15 (reference) |
| Performance | Frame rate on a reference scene, no manual tuning | Not below the comparison engine (for example Bevy) with default settings; exact target after measurement |
| Effect of automation | Frame rate with automation and without it, same scene | Difference recorded and reproducible |
| Frame stability | Share of frames longer than 25 ms, a missed slot at 60 Hz | Under 1% on the reference scene |
| Size | Size of an empty application | Set after the first build |
| Startup | Time to the first frame | Baseline recorded below |
| Errors | Coverage of the clear-error list by tests | 100% of the list in [features](features.md#clear-errors-and-hints) |

## Reference scenes

A set of 3–4 scenes lives in `examples/` and `benches/`:

1. **Many identical objects** — stresses instancing and culling.
2. **Complex geometry** — stresses LOD and vertex throughput.
3. **Many lights** — stresses the lighting path and shadow passes.
4. **2D UI over 3D** — stresses layer ordering and blending.

Comparisons with other engines are made on these scenes, not on hand-picked demos.

## Measurement protocol

Numbers are only comparable when they are taken the same way. Every recorded measurement states:

1. **Machine** — chip, GPU, RAM, macOS version.
2. **Build** — `--release` (debug builds are never reported), commit hash, feature flags.
3. **Run** — scene, resolution, window mode, and whether the app had focus.
4. **Method** — at least three runs; report the median, not the best. Discard the first second
   after load, which includes shader compilation and asset upload. A run counts only if at least
   three presented intervals survived that warmup, and the `presented N/M` count that
   `THERMIK_BENCH` prints is part of the result: a run with fewer intervals prints `nothing
   measured`, and a run that presented nothing timed the loop, not a frame.
5. **Result** — average frame rate **and** the share of frames over the target time. An average
   alone hides stutter.

Where a number is stored, it goes next to the benchmark that produced it, so it can be re-run.

## Recorded measurements

| What | Result | Machine | Build | Method |
| --- | --- | --- | --- | --- |
| Simplicity — lines to a window with a rotating model | 10 non-empty, non-comment lines | Not machine-dependent | commit `e4f0ca7`, any build | `awk 'NF && $1 !~ /^\/\// {n++} END {print n}' crates/thermik/examples/load_model.rs`; blank lines and lines starting with `//` are excluded, and the same file is what `cargo run --example load_model` runs |
| Startup — time to the first frame | 269 ms, median of 7 runs (252 to 692 ms) | Apple M5, integrated GPU, 24 GB, macOS 27.2.1 | `--release`, commit `8f9e183`, no feature flags | `THERMIK_FRAMES=1`; wall clock from process start to exit after the first presented frame; window 1280×720, focused |
| Frame time — `many_lights` | Median 16.67 ms (60.0 fps) across two complete runs, average 58.8–60.0 fps; 49.3–49.7% of intervals over 16.67 ms and 0.00–0.09% over 25 ms | Apple M5, integrated GPU, 24 GB, macOS 27.2.1 | `--release`, commit `5607294`, no feature flags | `THERMIK_FRAMES=1200 THERMIK_BENCH=1 cargo run --release --example many_lights`; window 1280×720, focused, display awake; first second discarded; two complete runs, the third blocked by a locked display |
| Frame time — `many_lights` at `THERMIK_SCALE=1.0` | Median 16.65 ms (60.0 fps) across three complete runs, average 60.0 fps; 48.68–49.91% of intervals over 16.67 ms and 0.00% over 25 ms | Apple M5, integrated GPU, 24 GB, macOS 27.2.1 | `--release`, commit `3f44f3b`, no feature flags | `THERMIK_FRAMES=1200 THERMIK_BENCH=1 cargo run --release --example many_lights`; window 1280×720, kept above other applications, display awake; first second discarded; three runs, each waited for the display |
| Frame time — `many_lights` at `THERMIK_SCALE=0.67` | Median 16.65 ms (60.0 fps) across three complete runs, average 60.0 fps; 47.76–49.96% of intervals over 16.67 ms and 0.00% over 25 ms | Apple M5, integrated GPU, 24 GB, macOS 27.2.1 | `--release`, commit `3f44f3b`, no feature flags | the same command with `THERMIK_SCALE=0.67`; six attempts, three waited for the display, two measured the loop because the window stopped waiting for vertical sync, and one ended inside the warmup |
| Overlay overhead — `many_lights` | Median difference 0.01 ms (off 16.66 ms, on 16.67 ms) across three runs per state; every run presented 1199 of 1200 frames. Both states sit on the 60 Hz refresh, so the difference is the rounding of that interval and does not measure the panel | Apple M5, integrated GPU, 24 GB, macOS 27.2.1 | `--release`, commit `c6eafc8`, no feature flags | `THERMIK_FRAMES=1200 THERMIK_BENCH=1 ./target/release/examples/many_lights`, with and without `THERMIK_OVERLAY=1`; three runs each, window 1280×720 kept above other applications, display awake, first second discarded; 0.00% of frames over 25 ms in all six runs |
| Automation on/off — `auto_tuning`, 3000 objects | On: median 16.65 ms (60.0 fps), average 60.0–60.1 fps, 45.31–53.23% of intervals over 16.67 ms and 0.00% over 25 ms; 119/120 presented in each run. Off: median 48.13 ms (20.8 fps), average 20.7–20.8 fps, 100.00% over both 16.67 ms and 25 ms; presented 119/120, 119/120 and 120/121 | Apple M5, integrated GPU, 24 GB, macOS 27.2.1 | `--release`, commit `71dcb43`, no feature flags | `THERMIK_FRAMES=120 THERMIK_BENCH=1 ./target/release/examples/auto_tuning`, with and without `THERMIK_MANUAL=1`; three runs per state, default `THERMIK_OBJECT_COUNT=3000`, window 1280×720 kept above other applications, display awake, first second discarded |

The startup spread is the cold start: the first run of a session takes about 700 ms, every later
one about 260 ms. The median is reported, as the protocol asks.

The frame-time row needs its explanation, because two of its numbers look contradictory. The
built-in panel delivers a frame every 16.68 ms, so the median is the refresh interval, not the
engine's capacity, and the share over exactly 16.67 ms is jitter around that interval rather than
stutter. The second share, over 25 ms, counts frames that missed a whole slot and is the number a
person feels; across the runs it was between zero and one frame in a thousand.

The protocol asks for three runs and this row has two. The third could not be taken: once the
display locks, the window stops waiting for the vertical blank, the loop runs as fast as it can and
the whole run falls inside the discarded first second. The benchmark now says that out loud instead
of printing nothing. The row is therefore a median of two, and a third run with the screen awake
would settle it; the command above is the whole recipe.

The two upscaler rows are a pair, and they say something the milestone did not promise: both
scales sit on the 60 Hz refresh. At 1280×720 this machine is not limited by the engine, so rendering
at 0.67 removes work that was not on the critical path and the frame time does not move. The rows
show that the reduced-resolution path, the motion pass and the extra post passes cost less than one
refresh interval; they do not show a speed-up, because there is nothing to speed up yet. A scene
that misses the refresh, or a target above 60 Hz, is where the difference will appear.

Three of the six runs at 0.67 did not wait for the display: two measured 68.1 and 217.9 fps on
average, and one ended inside the warmup. A window that is not presented stops waiting for vertical
sync, and the loop then times the CPU. The benchmark now raises its window above other
applications, which fixed most of it, but a display that goes to sleep still produces such a run.
Those runs are excluded because they answer a different question.

The overlay row replaces an earlier one that recorded 0.01 ms as the difference between 0.07 and
0.08 ms. That row is withdrawn: the window never presented during those runs, so the loop timed
the CPU between frames the surface refused, and the numbers were never frame times at all. The
replacement takes the same difference with the panel actually drawn and presented — 1199 of 1200
frames in each of the six runs — and it lands on the same 0.01 ms for a different reason.

That reason is the refresh interval. At 60 Hz with a presented window both states deliver a frame
every 16.66 or 16.67 ms, which is the same 16.667 ms period rounded to a hundredth of a
millisecond in each run's median. The difference between the two medians is therefore rounding,
not work, and this method cannot resolve the panel's cost: any cost smaller than the frame's slack
disappears behind the refresh. What the six runs do show is that the panel does not push a frame
past its slot — no frame in any run took longer than 25 ms — so its cost is below one refresh
interval, not below 1 ms. The 1 ms limit in [roadmap](roadmap.md) is not demonstrated by this
measurement and is not claimed here; a method that resolves it needs a frame that is not waiting
for vertical sync, which the engine has no switch for yet.

The automation row is the first A/B pair that does not sit on the refresh interval in both
states. At 600 objects both states measured 16.6 ms, so the default scene was raised to 3000
objects rather than reporting a difference that was not there. With automation on, the engine
culls 176 objects behind the camera, draws the remaining 2825 identical toruses in one instance
call plus one call for the floor, and stays at the 60 Hz refresh. With `THERMIK_MANUAL=1` every
object is drawn on its own in three geometry passes and the median misses two refresh slots.
The share over 16.67 ms in the on state is jitter around vertical sync; the share over 25 ms is
the meaningful one and stays at zero. The two states differ by 31.48 ms of median frame time,
which is this machine and this scene, not a promise for other scenes.

The size row waits for the empty application that M10 defines; measuring an example binary would
answer a different question.

## What is deliberately not measured

- Synthetic micro-benchmarks of a single function, unless a stage exit criterion needs one. They
  measure the compiler more than the engine.
- Numbers from a debug build. They are not representative and inviting them invites wrong
  decisions.
