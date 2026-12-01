<!--
Title format: <type>(<scope>): <subject>
Example:    feat(render): add motion vector pass
The title becomes the commit message on dev. CI checks it.
-->

## What changed

<!-- One paragraph. What the change does, in terms a reader of the docs understands. -->

## Why

<!-- The problem, the constraint, the bug. Link the issue if there is one: Refs: #12 -->

## How it was verified

<!-- Tests added, commands run, scenes measured. "It compiles" is not verification. -->

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test --all`
- [ ] Documentation updated in **both** `docs/en/` and `docs/ru/`
- [ ] Benchmarks re-run if this claims a performance change

## Notes for the reviewer

<!-- Optional: the part you are unsure about, the alternative you rejected, what to look at first. -->
