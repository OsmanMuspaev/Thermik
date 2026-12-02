# Risks and open questions

**English** · [Русский](../ru/risks.md)

## Risks

| Risk | What it threatens | Mitigation |
| --- | --- | --- |
| Too broad a goal ("games and apps and everything, maximally") | Nothing gets finished | Hold the v1 boundaries in [vision](vision.md#scope-of-v1) |
| Automatic tuning makes bad decisions | Worse image or frame rate, lost trust | Transparency, override, a single switch to turn it off |
| MetalFX through `wgpu` turns out to be hard | Stage 8 slips | Fall back to FSR; research `wgpu-hal` early |
| API changes in `wgpu` and other libraries | Constant rework | Pin versions, upgrade deliberately, keep the upgrade in its own pull request |
| No uniqueness | The engine becomes a weak copy of existing ones | Prove the central feature with measurements on reference scenes |
| The license is not OSI-approved | Some companies and developers refuse non-open-source licenses outright, whatever the terms | Publish a plain-language [licensing](licensing.md) page; if adoption stalls for this reason, reconsider the license before blaming the product |
| Floating point and replay | Non-reproducibility between machines | Promise reproducibility on one machine only |
| The scope is large for one person | Burnout, unfinished project | Small stages with a visible result; do not start the next before the current one is done |
| Generated LOD changes a silhouette | A hero object looks wrong at a distance | `auto_lod(false)`, hysteresis, and a human check of the reference scene; the coarse mesh is a box from the mesh's own bounds |
| Quality levels are chosen, not measured optima | A developer treats 0.85 or 1024 as a recommendation | [rendering](rendering.md#adaptive-quality-m6) calls them starting steps; the controller uses a measured median and a target FPS |
| The reference scene is synthetic | A real game may not show the same on/off difference | The measurement records machine, commit, object count and presented frames; [metrics](metrics.md#recorded-measurements) does not generalise it |

### Reading the risks

The two that actually decide the outcome are the first and the last. A too-broad goal and a
project that stalls are the same failure seen from different ends. The rest are technical and have
known answers; these two are about discipline, and discipline is what the [roadmap](roadmap.md)
and the stage exit criteria exist to enforce.

M6 adds a narrower trust risk: the engine may make a change the developer did not ask for. The
decision log, the per-object LOD override and `manual()` address it directly. At 600 objects the
on/off benchmark showed no difference because both states sat on vertical sync, so the default
scene was made heavier before a result was published. The earlier 1 ms overlay limit is still
unconfirmed; M6 does not claim it.

## Open questions

Each of these blocks something specific. An answer goes into this file and into the document it
affects, in the same pull request.

| # | Question | Blocks | Status |
| --- | --- | --- | --- |
| 1 | Project name | Repository name, crate names, docs | **Answered: Thermik** |
| 2 | License: open or closed, commercial terms | Publishing the repository, using dependencies with copyleft terms | **Answered: PolyForm Small Business 1.0.0.** Source-available, free below 100 people and 1M USD revenue, commercial license above. See [licensing](licensing.md) |
| 3 | ECS: own implementation or an existing crate | Stage 3 | **Answered: a minimal implementation of our own.** M2 needs five component types and one linear scan per frame; `hecs` or `bevy_ecs` would add a dependency and an API to wrap for queries the milestone does not use. The cost: no archetype queries, no parallel iteration, and a hash lookup per component access; the decision is revisited when a frame spends measurable time in the ECS, and `World` is small enough to be replaced without touching the scene API. |
| 4 | Math library: `glam` or `nalgebra` | Stage 2 | **Answered: `glam`.** Rapier exposes glam types through parry, so the scene and the physics world use one vector type and nothing has to be converted at that boundary; `nalgebra` would be a second algebra sitting next to the one rapier already carries. The cost: glam is built for graphics rather than general linear algebra, and it has no dynamically sized matrices. |
| 5 | First scripting language: Lua or Python | Stage 11 | Open |
| 6 | Reference engine for comparison (for example Bevy) | [Metrics](metrics.md) targets | Open |
| 7 | Threshold values for metrics | Exit criteria of stages 7 and 8 | Open, after the first measurements |
| 8 | Experience level in Rust and graphics | How detailed stages 1–3 are documented | Open |
| 9 | Can the overlay overhead be measured with a presented window on this machine? | Confirming the 1 ms limit of M5 under vertical sync | **Answered in v0.5.1: the window presents, the limit stays unconfirmed.** Six runs of 1200 frames presented 1199 frames each, so the earlier figure was replaced by a real one. Both states then sit on the 60 Hz refresh interval, and the 0.01 ms difference between their medians is the rounding of that interval rather than the panel's cost; [metrics](metrics.md#recorded-measurements) records what the runs do show. Confirming 1 ms needs a frame that is not waiting for vertical sync, which the engine has no switch for yet. |

### How to close an open question

1. Write the answer as a sentence, not as a preference.
2. State what it costs: what becomes harder, what is given up.
3. Update the document that depended on it.
4. Change the status here to **Answered** with the answer, and leave the row — the record of what
   was decided and when is more useful than a clean table.
