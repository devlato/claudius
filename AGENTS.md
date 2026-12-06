# Instructions for AI coding agents

These rules are for any agent working in this repository (Claude Code, Cursor, Codex, and others), and they are
the same rules people follow. The contributor guide in `docs/src/contributing/` explains the reasons; this file is
what you need to act.

<!-- ANCHOR: rules -->
## Rules

- **Never work on `main`.** Make a branch named `<type>/<topic>`, where the type is the kind of change:
  `feat/euclid-patterns`, `fix/render-error-session`, `docs/swing-chapter`. Branches named `release/*` and
  `hotfix/*` belong to the release process; do not make them unless you were asked to release.
- **Every change goes in through a pull request whose title is a Conventional Commit**, because the title becomes
  the commit on `main` and the line in the changelog: `feat(script): add euclid() to patterns`. The type is one of
  `feat`, `fix`, `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`; a `!` after it marks a breaking change
  (`feat(api)!: rename /api/state`). Write it for someone reading the changelog.
- **Run `cargo xtask ci` before you push.** It runs formatting, clippy with warnings as errors (also on the builds
  without the ears or the studio window), the tests and the examples in the docs, which is what CI checks first.
  Fix what it finds. If you touched the docs, the site, dependencies or workflows, run the matching checks from
  `docs/src/contributing/setup.md` too.
- **Keep the skills in step.** `skills/` teaches assistants the MCP tools, the commands and the script language. A
  change to a tool, a command, a message or a function they quote changes the skill in the same pull request; their
  examples run with the docs examples.
- **Keep the credits in step.** A model, a port, a font, a source of sounds or a paper ludwie newly draws on goes
  into `docs/src/credits.md` in the same pull request. The list of libraries writes itself from Cargo.lock.
- **Keep the docs in step.** A change to how ludwie works updates its public docs (`docs/src`) in the same pull
  request. Notes that are not for publication go into the maintainers' private docs: decisions, internal design, CI,
  infrastructure. They live in `docs/` of the private plan repository (devlato/claudius-plan). When this repository
  becomes private, they move to `docs/private/` here, which the site does not publish. Record each decision there on
  the day the person you work for makes it, with their words and the date, and update its ticket. Read those docs
  before you ask that person a question. Never write a secret in any doc.
- **Keep the two features apart.** Code that needs earshot goes behind `#[cfg(feature = "ears")]`, code that needs
  the native window behind `studio`. The Intel Mac and Windows builds have no ears, and the headless Linux build
  has no window, so both have to keep compiling.
- **Keep the UI in Rust.** The studio, in the app and in the browser, is egui (`crates/ludwie-ui`): never move any
  of it to HTML, CSS, JavaScript, a webview or a web framework, and draw sketches and mockups in egui too.
  `deny.toml` bans the webview and web UI crates.
- **Design from `DESIGN.md`.** The look is `DESIGN.md`'s and the same on every platform; what differs by platform is
  behaviour, as `PRODUCT.md` lists it. The design skills in `.claude/skills/` are written mostly for the web, and
  `ui-design` says how their advice turns into egui. A change to how the UI looks shows screenshots before and after.
- **Leave `rust-toolchain.toml` and the workflows' `ubuntu-24.04` alone in a change of your own.** Moving to a newer
  Rust or a newer Ubuntu is a pull request of its own, with the lints the new clippy brings or the fixes the new
  image needs.
- **Keep a pull request to one change**, and describe in it how you checked it.
- **Notes for the changelog** that need more than the PR title (an upgrade step, a highlight) go under
  `## [Unreleased]` in `CHANGELOG.md`, in the same pull request.

## Experiments

Work on anything that learns or listens (the critic, the analysis of recordings, the stems, the request model, the
generator's choices) and every change that might not be an improvement is an experiment, measured before it ships.
`docs/src/contributing/benchmarks.md` (Benchmarks in the contributor guide) explains why and how.

- **Measure against real music.** The yardstick is a large, varied corpus of real songs people listen to: many in
  each genre, across decades, languages and cultures, instruments, and ways of mixing and producing. Never ludwie's
  own songs: ludwie's songs before and after a change, judged by ludwie's own critic, show breakage and nothing
  more.
- **Keep a baseline.** Every accepted change keeps its benchmark results, item by item, as the baseline the next
  experiment is compared with.
- **Compare item by item, with statistics.** Run the experiment on the same benchmark, pair each item with the
  baseline's, and give the difference with a confidence interval and a significance test, overall and in every slice
  (genre, decade, language, source). Name the items that got worse, not only the averages.
- **Ship only an improvement.** A change goes in when it improves the benchmark significantly and no slice gets
  significantly worse. If it does not, iterate on it until it does. Never loosen a benchmark, a test or the bar to
  get there.
- **Tune on one part, confirm on another.** Choose settings on a tuning split and report the result on a held-out
  split the tuning never saw. A sealed set is read only through its scores.
- **Show it in the pull request:** the benchmark, the baseline, the comparison, its slices and the items that got
  worse.

## Commands

Make a change and open a pull request:

```sh
git switch -c feat/euclid-patterns
# edit, then
cargo xtask ci
git add -A && git commit -m "feat(script): add euclid() to patterns"
git push -u origin HEAD
gh pr create --title "feat(script): add euclid() to patterns" --body "What changes, why, and how I checked it."
```

Watch the checks, and let GitHub merge once the required check, *ci ok*, passes:

```sh
gh pr checks --watch
gh pr merge --auto --squash
```

`main` merges through GitHub's merge queue: `--auto` puts the pull request in the queue once its checks pass, and
the queue runs CI again on the queued pull requests together on top of `main`, so a branch needs no rebase when
another merges first.

If a check fails, read its log (`gh run view <run id> --log-failed`), fix the cause on the same branch, and push
again.

A release goes out by itself every day that `main` has a feature, a fix or a breaking change since the last one
(`daily-release.yml`; "Every day" in `docs/src/contributing/releasing.md`), so there is rarely a need to start one.
Release by hand only when the person you work for asks for it:

```sh
gh workflow run release-pr.yml -f bump=minor      # or patch, major, or an exact version such as 0.4.0
gh run list --workflow release-pr.yml --limit 1   # the run; `gh run watch <id>` follows it
gh pr view release/v0.4.0                          # the release PR, "release: v0.4.0"; read its notes
gh pr checks release/v0.4.0 --watch                # if no checks appear: gh workflow run ci.yml --ref release/v0.4.0
gh pr merge release/v0.4.0 --squash                # this publishes the release
```

Then check what was published:

```sh
gh run list --workflow release.yml --limit 1       # `gh run watch <id>` until it finishes
gh release view v0.4.0
gh release download v0.4.0 --pattern 'ludwie-0.4.0-aarch64-apple-darwin.tar.gz' --pattern SHA256SUMS
shasum -a 256 --check --ignore-missing SHA256SUMS
gh attestation verify ludwie-0.4.0-aarch64-apple-darwin.tar.gz --repo devlato/claudius \
  --signer-workflow devlato/claudius/.github/workflows/release.yml --source-ref refs/heads/main
gh release download v0.4.0 --pattern install.sh --pattern SHA256SUMS --clobber && shasum -a 256 --check --ignore-missing SHA256SUMS
```

## Never

- Push to `main` or force-push it, or rewrite its history.
- Get a check to pass by going around it: no `--no-verify`, no `#[allow(...)]`, `#[ignore]` or deleted assertions to
  silence a failure, no edits to workflows or `deny.toml` that drop a failing check. If a check is wrong, say so in
  the pull request.
- Commit secrets, tokens, `.env` files, downloaded models or sample packs, or anything from `target/` and `out/`.
- Change the version in `Cargo.toml`, the released sections of `CHANGELOG.md`, or `v*` tags by hand. Versions
  change only through the release PR that `release-pr.yml` opens.
- Start a release or merge a release PR without being asked to.
<!-- ANCHOR_END: rules -->
