# Contributing

**English** · [Русский](CONTRIBUTING.ru.md)

## Before your first change

Read two documents, in this order:

1. [Workflow](docs/en/workflow.md) — branches, commit format, pull requests, releases.
2. [Code style](docs/en/style.md) — formatting, naming, comments, error messages.

## The short version

- Branch from `dev`, name it `<type>/<slug>`, for example `feat/lod-selection`.
- Commit in Conventional Commits format: `feat(render): add motion vector pass`.
  Imperative mood, lowercase, no trailing period, first line up to 72 characters.
- Keep `dev` linear. Squash merge or rebase, never a merge commit.
- `main` only receives releases, merged from `dev` with `--no-ff`.
- Every pull request title is a valid commit message — it becomes the commit on `dev`.
- Run `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test --all` before
  pushing.

## What a good change looks like

- One purpose. If the description needs "and", split it.
- Tested. A bug fix comes with a test that failed before it.
- Documented. If behaviour changed, the document that describes it changed in the same pull
  request. Documentation exists in two languages; keep the pair in sync.
- Measured. A performance claim points at a benchmark.

## Contributions and rights

The project is licensed under [PolyForm Small Business 1.0.0](LICENSE), and the maintainer also
sells commercial licenses to companies above the threshold. That only works if the rights to all
code in the repository belong to the maintainer.

By submitting a pull request you confirm that:

1. You wrote the contribution, or have the right to submit it, and it does not copy code from a
   project whose license forbids this.
2. You grant the maintainer a perpetual, worldwide, non-exclusive, royalty-free, irrevocable
   license to use, reproduce, modify, distribute and **relicense** your contribution under any
   terms, including commercial licenses.
3. You keep the copyright to your contribution; this is a license, not an assignment.

If that is not acceptable to you, open an issue before writing code — do not send the patch.

## Commit and comment rules that get pull requests rejected

- Comments that restate the code.
- Commit messages that do not follow the format.
- Attribution trailers or tool names in commits, comments or pull request descriptions.
- Commented-out code.
- A merge commit on `dev`.

## Documentation languages

Every page exists in English under `docs/en/` and in Russian under `docs/ru/`. Each page starts
with a language switch linking to its counterpart. Adding a page means adding both, and updating
the index tables in both.
