# Vision and scope

**English** · [Русский](../ru/vision.md)

## What Thermik is

An engine for 2D and 3D games, written in Rust, that:

- runs on several operating systems and **picks the graphics backend for the machine**;
- **targets macOS first**; other platforms are added later;
- has a **small API** in which performance and quality are enabled by default;
- lets you **drop to a lower level** (native APIs) when needed, without breaking the rest of
  the engine.

## The main idea

Good defaults that the engine chooses itself, and an explanation of those choices in plain
language. The developer writes simple commands; merging of identical objects, culling of
invisible geometry, LOD and adaptive quality are already on.

Most engines make you choose between "easy" and "fast". Thermik tries to make the easy path
also the fast one, and to say out loud what it did on your behalf.

## Principles

1. **Simple outside, control inside.** Every automatic decision is visible and overridable in
   one line.
2. **Measurability.** Every claim of "fast", "simple" or "small" is backed by a number. See
   [metrics](metrics.md).
3. **Not everything at once.** A working base first, then the automation, then the extras.
4. **Honest boundaries.** What the engine cannot do, it says plainly instead of failing silently.
5. **Transparent automation.** The engine does not "do what it wants": it shows what it decided
   and why.

### The tension to keep in mind

"Maximally simple", "maximally fast" and "maximally pretty" pull in different directions.
Heavy effects improve the image but lower the frame rate; automatic decisions simplify the code
but take control away. So the goals are ranked:

1. **Ease of starting and clarity.**
2. **Stable performance** (target frame rate).
3. **Image quality within the frame budget.**

When they conflict, the higher one wins. The order can be changed, but that must be a
deliberate decision, recorded as a change to this document.

## Scope of v1

### Included

- macOS, Apple Silicon in priority.
- 2D and 3D games.
- Window, input, rendering, scene, models, textures, basic lighting and shadows, audio, basic
  physics.
- Automatic performance tuning.
- Clear errors, a diagnostics overlay, hot reload of shaders and assets.
- One scripting language, or Rust only. See [architecture](architecture.md#scripting).

### Excluded

- Windows, Linux, mobile, web. The architecture must allow them; v1 does not implement them.
- Application-style interfaces (forms, tables, accessibility, native dialogs). Game engines are
  usually weak here, and it is a separate problem.
- A visual editor.
- Frame generation, third-party upscalers (DLSS, XeSS), ray tracing.
- Automatic translation of code between languages.
- Consoles.

The exclusions are not permanent rejections. They are statements that v1 is finished without
them, and that adding them must not require redesigning what exists.

## What success looks like

A person with basic Rust knowledge writes a scene in about fifteen lines, gets a correct image
on the first run, and when it is slow, the engine tells them why and fixes what it can without
being asked. Every claim on the project page is reproducible by running a command in the
repository.
