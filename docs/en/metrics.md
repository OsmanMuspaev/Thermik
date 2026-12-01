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
| Startup | Time to the first frame | Set after the first build |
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

## What is deliberately not measured

- Synthetic micro-benchmarks of a single function, unless a stage exit criterion needs one. They
  measure the compiler more than the engine.
- Numbers from a debug build. They are not representative and inviting them invites wrong
  decisions.
