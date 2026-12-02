# Workflow

**English** · [Русский](../ru/workflow.md)

How work moves from an idea to `main`. These rules are short on purpose: if a rule needs a
paragraph of justification, it is probably the wrong rule.

## Branches

| Branch | Purpose | History | Who writes to it |
| --- | --- | --- | --- |
| `main` | Releases only | **Non-linear**, merge commits | Nobody directly; only merges from `dev` |
| `dev` | Integration, always working | **Linear**, no merge commits | Merges from short-lived branches |
| `feat/*` `fix/*` `docs/*` `chore/*` `perf/*` `refactor/*` `test/*` `ci/*` | One change each | Whatever, it is deleted after merge | The author |

`dev` is the default branch. Pull requests target `dev`, not `main`.

### Naming

`<type>/<short-slug>`, lowercase, kebab-case, under about 40 characters:

```
feat/lod-selection
fix/shader-hot-reload-panic
docs/ru-architecture-sync
```

The type must match the commit type of the work inside.

### Lifetime

A branch lives hours, not weeks. Target: merged within three days. If a change cannot be finished
that fast, it is two changes.

## The daily loop

```bash
# 1. start from an up-to-date dev
git switch dev
git pull --ff-only

# 2. branch
git switch -c feat/lod-selection

# 3. work in small commits
git add -p
git commit -m "feat(auto): pick lod level from screen coverage"

# 4. stay current, resolve conflicts on your side
git fetch origin
git rebase origin/dev

# 5. land it on dev, linearly
git switch dev
git merge --ff-only feat/lod-selection
git push
git branch -d feat/lod-selection
```

On GitHub the same result comes from **squash and merge**: one commit on `dev`, message taken
from the pull request title. Squash is the default; rebase-and-merge is acceptable; **merge
commits are not allowed on `dev`**.

**Before the remote exists**, the loop is the same without the pull and push: create the branch,
commit, rebase onto `dev` if it moved, merge with `--ff-only`, delete the branch. The branch is
not optional just because nobody is watching — it is what makes a change separable and
revertable. Never commit directly to `dev`.

### Why `dev` is linear

- `git bisect` finds the commit that broke something instead of a merge that contains twenty
  changes.
- Reverting a change is one `git revert` instead of surgery on a merge.
- The log reads as a list of changes, which is what a log is for.

`dev` has "Require linear history" enabled in branch protection. A merge commit on `dev` is a
mistake to fix, not a precedent to follow.

## Commits

Format: [Conventional Commits](https://www.conventionalcommits.org/).

```
<type>(<scope>): <subject>

[optional body]

[optional footer]
```

### Type

| Type | Use for |
| --- | --- |
| `feat` | A new capability visible to a user of the engine |
| `fix` | A bug fix |
| `docs` | Documentation only |
| `style` | Formatting, whitespace, no behaviour change |
| `refactor` | Restructuring with no behaviour change |
| `perf` | A change made for performance |
| `test` | Tests only |
| `build` | Build system, Cargo manifests, dependencies |
| `ci` | CI configuration |
| `chore` | Maintenance that fits nowhere else |
| `revert` | Reverting an earlier commit |

### Scope

The crate or area, without the `thermik-` prefix: `core`, `render`, `assets`, `auto`, `diag`,
`platform`, `physics`, `audio`, `script`, `api`, `docs`, `ci`, `deps`. Omit the scope when the
change is repository-wide.

### Subject

- Imperative mood: "add", not "added" and not "adds". It completes the sentence *"If applied,
  this commit will …"*.
- Lowercase first letter, no trailing period.
- At most 72 characters for the whole first line.
- Says what changed, not how you feel about it.

```
feat(render): add motion vector pass
fix(assets): keep texture handle alive during reload
perf(auto): reuse instance buffer across frames
docs(ru): sync architecture with the crate split
build(deps): bump wgpu to 0.20
chore(release): 0.3.0
```

Not this:

```
Update stuff                     # says nothing
fix bug                          # which bug
feat: Added LOD system.          # past tense, capital letter, trailing period
wip                              # not a commit, a save point
```

### Body

Optional. Use it when the *why* is not obvious from the diff: the constraint that forced the
choice, the alternative that was rejected, the bug that is being worked around. Wrap at 72
characters. Bullet points are fine.

Do not describe *what* the diff already shows.

### Footer

- `Refs: #12` — related issue.
- `Closes: #12` — closes the issue on merge.
- `BREAKING CHANGE: <description>` — the API changed incompatibly.

### What a commit must not contain

- Attribution trailers, "generated with" lines, co-author lines added by tooling, or names of the
  tools used to produce the change. A commit describes the change, not the process.
- Emoji.
- References to local files, personal notes or instructions that exist only on one machine.
- Secrets, tokens, absolute paths from a personal machine.

If a tool writes a commit for you, the message is still yours and still has to follow this
format.

## Pull requests

- **Title is the commit message.** It must follow the same format, because squash merge uses it
  verbatim. CI checks it.
- **One change per pull request.** A pull request that touches unrelated things is split.
- **Description** follows the template: what changed, why, how it was verified.
- **Self-review before requesting review.** Read your own diff; most problems are visible there.
- **No merge commits from `dev` into the branch.** Rebase instead.

The one exception to squash is the release pull request (`dev` → `main`): it must be merged with
a **merge commit**. Squashing it would flatten `main` into a copy of `dev` and destroy the
release boundaries the branch exists for.

## Releases

`main` holds released states. It is the only branch with merge commits, and that is deliberate:
each merge commit marks a release point.

```bash
git switch dev
git pull --ff-only

git switch main
git pull --ff-only
git merge --no-ff dev -m "chore(release): 0.3.0"

git tag -a v0.3.0 -m "v0.3.0"
git push origin main --follow-tags
```

Then create the GitHub release from the tag. The release notes are the list of `feat` and `fix`
commits since the previous tag, edited by hand into something a user can read.

**Before the first release**, `main` has no merge commits and simply points at an older commit on
`dev`'s line. That is expected, not a violation: the model describes how commits *enter* `main`,
not what the graph looks like while nothing has been released. After the first `--no-ff` merge,
`main` stops being an ancestor of `dev` and every release adds one merge commit that groups
everything shipped in it.

### Versioning

Semantic versioning. While the version is `0.x`:

- **minor** — anything, including breaking changes;
- **patch** — fixes and internal work only.

After `1.0.0`, breaking changes require a major version.

### Hotfixes

A fix for a released version branches from `main`, not `dev`:

```bash
git switch -c fix/crash-on-empty-scene main
# fix, commit
# pull request into main, merged with --no-ff
git tag -a v0.3.1 -m "v0.3.1"

# bring it back to dev without breaking linearity
git switch dev
git cherry-pick <commits>
```

Cherry-picking duplicates the change under a new hash. That is the price of keeping `dev` linear,
and it is cheaper than a merge commit that hides which changes came from where. If a fix is not
needed on `dev` (the code was rewritten there), say so in the pull request instead of
cherry-picking blindly.

## CI

Every push to `dev` and `main`, and every pull request, runs:

| Check | What it enforces |
| --- | --- |
| `commit-messages` | Pull request title follows the commit format |
| `rust / fmt` | `cargo fmt --all -- --check` |
| `rust / clippy` | `cargo clippy --all-targets -- -D warnings` |
| `rust / test` | `cargo test --all` |
| `rust / doc` | `cargo doc --no-deps` builds without warnings |

The Rust jobs skip themselves while the workspace does not exist yet; they activate as soon as
`Cargo.toml` is committed at the repository root. This is temporary scaffolding, not a permanent
condition — a check that silently passes is worse than no check, so it prints why it skipped.

A red check is never merged around. If a check is wrong, fix the check in its own pull request.

## Verification before a pull request

CI runs four static checks. They are necessary and not sufficient: a frame that fails a `wgpu`
validation error compiles, lints, tests and documents cleanly, because no test owns a GPU. Every
change to the renderer, the facade or the examples is therefore also run in a window, one example
at a time, with the binary started directly:

```bash
export PATH="$HOME/.cargo/bin:$PATH"

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

cargo build -q --release --example many_lights
THERMIK_FRAMES=5 THERMIK_OVERLAY=1 timeout -s KILL 20 ./target/release/examples/many_lights
THERMIK_FRAMES=5 THERMIK_OVERLAY=1 THERMIK_DEBUG=motion timeout -s KILL 20 ./target/release/examples/many_lights
THERMIK_FRAMES=5 THERMIK_OVERLAY=1 THERMIK_DEBUG=depth timeout -s KILL 20 ./target/release/examples/many_lights
THERMIK_FRAMES=5 timeout -s KILL 20 ./target/release/examples/many_lights
pgrep -fl 'examples/(many_lights|load_model|cube)' || echo none
```

Each run must exit with code 0 and print nothing on stderr. `timeout` wraps the binary and never
`cargo run`: killing the wrapper leaves the window alive, and the last command is what finds a
window that was left behind. The three panel runs are there because the panel changes the frame
graph and the format of the pass that writes the final image; v0.5.0 passed every other check and
aborted on the first frame with the panel open.

A benchmark is a measurement only when it prints `presented N/M` with at least three intervals
after the warmup. With fewer, `THERMIK_BENCH` says `nothing measured` instead of printing a
median of two frames.

## Branch protection

Set once the repository is on a remote:

- `dev` — require a pull request, require the CI checks, require linear history, no force push,
  no deletion.
- `main` — require a pull request from `dev`, no direct pushes, no force push.

Force push is allowed only on your own feature branch, and only before it is reviewed.

## Local setup

```bash
rustup toolchain install stable
rustup component add rustfmt clippy

git config --local pull.ff only     # pull never creates a merge commit by accident
```

`pull.ff only` is the single most useful setting here: it turns "I pulled and got an unexpected
merge commit" into an error message.
