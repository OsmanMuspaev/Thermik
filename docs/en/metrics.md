# Metrics

**English** · [Русский](../ru/metrics.md)

Every claim is checked with numbers. Target values are set after the first measurements, not
guessed in advance.

| What | How it is measured | Target |
| --- | --- | --- |
| Simplicity | Lines of code to a window with a rotating model | ~10–15 (reference) |
| Performance | Frame rate on a reference scene, no manual tuning | Not below the comparison engine (for example Bevy) with default settings; exact target after measurement |
| Effect of automation | Frame rate with automation and without it, same scene | Difference recorded and reproducible |
| Frame stability | Share of frames longer than the target frame time | Set after measurement |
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
   after load, which includes shader compilation and asset upload.
5. **Result** — average frame rate **and** the share of frames over the target time. An average
   alone hides stutter.

Where a number is stored, it goes next to the benchmark that produced it, so it can be re-run.

## Recorded measurements

| What | Result | Machine | Build | Method |
| --- | --- | --- | --- | --- |
| Simplicity — lines to a window with a rotating model | 10 non-empty, non-comment lines | Not machine-dependent | commit `e4f0ca7`, any build | `awk 'NF && $1 !~ /^\/\// {n++} END {print n}' crates/thermik/examples/load_model.rs`; blank lines and lines starting with `//` are excluded, and the same file is what `cargo run --example load_model` runs |
| Startup — time to the first frame | 269 ms, median of 7 runs (252 to 692 ms) | Apple M5, integrated GPU, 24 GB, macOS 27.2.1 | `--release`, commit `8f9e183`, no feature flags | `THERMIK_FRAMES=1`; wall clock from process start to exit after the first presented frame; window 1280×720, focused |

The spread is the cold start: the first run of a session takes about 700 ms, every later one about
260 ms. The median is reported, as the protocol asks.

The frame-rate rows stay empty on purpose: they need the reference scenes and a benchmark harness,
which arrive with M3 and later. The size row waits for the empty application that M10 defines;
measuring an example binary would answer a different question.

## What is deliberately not measured

- Synthetic micro-benchmarks of a single function, unless a stage exit criterion needs one. They
  measure the compiler more than the engine.
- Numbers from a debug build. They are not representative and inviting them invites wrong
  decisions.
