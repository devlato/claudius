# Claude Code in ludwie

@AGENTS.md

The line above loads `AGENTS.md`, the rules for every agent and person working here. This file adds what is
particular to Claude Code; [Working with AI agents](docs/src/contributing/agents.md) explains the setup for people.

Its Experiments section is how we work on anything machine learning or AI and on every change that might not be an
improvement: a benchmark of real music, the baseline of the last accepted change, a comparison item by item with
statistics, and only a significant improvement ships. Read it, and
[Benchmarks](docs/src/contributing/benchmarks.md), before such work.

## The hooks

`.claude/settings.json` runs `.claude/hooks/guard.sh` before each command and each edit. It holds you to the rules
of `AGENTS.md` that a script can check:

- A file git tracks changes only on a branch named `<type>/<topic>`: not on `main`, and not on a detached commit
  unless a rebase, merge or cherry-pick is under way.
- `--no-verify` is refused, and so is pushing a `v*` tag.
- `git push` and `gh pr create` go out only once `cargo xtask ci` has passed on the commit, with nothing left
  uncommitted, in each checkout the command pushes from. Name that folder in plain words (`cd /path && git push`,
  `git -C /path push`): through a variable, a substitution or a subshell, a quoted `cd` after the first, `cd -` or
  `popd`, the hook cannot tell which checkout it is, and refuses the push.

The checks run through `.claude/hooks/ci.sh`, the way GitHub's runners would: without the sample packs and models
installed on this computer, in a home of their own, with CI's build settings. They take minutes, so start
`.claude/hooks/ci.sh` in the background once the last commit is made and carry on with something else; when it has
passed, the push goes out at once, from whichever worktree of the repository holds that commit. A refusal says what
to fix. If the hook is wrong, say so instead of working around it.

## Design work

The design skills are in `.claude/skills/` ([their sources and licences](.claude/skills/README.md)). Load
`ui-design` first for any change to how the studio looks or behaves. It says how to see each screen, how to carry
advice written for the web into egui, and which skill does what:

- `impeccable` (`/impeccable critique`, `polish`, `layout`, `typeset` and the rest), against `PRODUCT.md` and
  `DESIGN.md`;
- `macos-design-guidelines`, for the Mac app's behaviour;
- the design plugin's critique, accessibility review and UX copy, where it is installed.

The UI stays in Rust. Impeccable's web tools (live mode, the detector, its hook, HTML sketches) are left out or off,
and its advice lands in `theme.rs` and `widgets.rs`, never in HTML, CSS or JavaScript.

## Keeping what you are told

- Write a standing instruction down when it is given, one that outlasts the task at hand: in `CLAUDE.local.md` when
  it is about how the person you work for likes things done (the file is theirs, and git leaves it out), and in
  `AGENTS.md` or the contributor guide, through a pull request, when it is a rule for everyone.
- Long work keeps its plan and its progress in a file under `target/`, which git leaves out, so that they survive
  the conversation being compacted. Read that file again after a compaction.
- Write each decision from the conversation into the private docs' `decisions.md` in the same turn, and comment on
  its ticket. "Keep the docs in step" in `AGENTS.md` says where those docs live. Search the decisions and the tickets
  before you ask anything: a question about something already decided is the failure this rule prevents.
