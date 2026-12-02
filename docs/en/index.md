# Thermik documentation

**English** · [Русский](../ru/index.md)

Thermik is a 2D/3D game engine written in Rust, targeting macOS first. This page is the entry
point to the documentation.

## Status

Pre-alpha. The engine loads a glTF model through the public API, lights it with a sun and point
lights, and the renderer is upscaler-ready: linear HDR, motion vectors, a jittered projection and a
reduced-resolution path with a placeholder upscale. The documents below describe the intended
design and the conventions the code is written under. Anything marked **verify** is an assumption
that must be confirmed by documentation or an experiment before code depends on it.

## Reading order

If you are new to the project, read in this order:

1. [Vision and scope](vision.md) — what the engine is for, and what it deliberately leaves out.
2. [Architecture](architecture.md) — how the code is organised and why.
3. [Public API](api.md) — what a user of the engine writes.
4. [Features](features.md) — the parts that make it different from existing engines.
5. [Rendering](rendering.md) — the subsystem with the most constraints on the rest.
6. [Roadmap](roadmap.md) — the order of work.

Read these before touching the repository:

- [Workflow](workflow.md) — branches, commits, pull requests, releases, CI.
- [Code style](style.md) — formatting, naming, comments.
- [Licensing](licensing.md) — what you may do with the code, and when a commercial license is
  required.

## All documents

| Document | Contents |
| --- | --- |
| [Vision and scope](vision.md) | Goals, principles, priority order, what v1 includes and excludes |
| [Architecture](architecture.md) | Layer boundaries, crate layout, frame lifecycle, render graph, stack, scripting |
| [Public API](api.md) | API goals, a draft example, override rules |
| [Features](features.md) | Automatic performance, error messages, profiler overlay, hot reload, replay, 2D in 3D, packaging, size and startup |
| [Rendering](rendering.md) | Renderer baseline, upscaler preparation, MetalFX and fallbacks |
| [Roadmap](roadmap.md) | Milestones with task lists, exit criteria and the deferred list |
| [Metrics](metrics.md) | What is measured, how, and against what |
| [Workflow](workflow.md) | Branch model, commit format, review and release flow, CI checks |
| [Code style](style.md) | Rust formatting, naming, comment and error-message rules |
| [Licensing](licensing.md) | Free and commercial use, the threshold, obligations |
| [Risks and open questions](risks.md) | Known risks with mitigations, and decisions still open |

## Conventions for this documentation

- English and Russian trees mirror each other file by file. Every page carries a language
  switch at the top; keep the pair in sync when editing.
- Two files are English-only by nature and are not translated: `LICENSE` (legal text must stay
  verbatim) and `CHANGELOG.md` (written from commit messages).
- Documents describe the current intent. When the code and a document disagree, the code wins
  and the document is a bug.
- Diagrams are ASCII or Mermaid, so they stay readable in a terminal and in review diffs.
