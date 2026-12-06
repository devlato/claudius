# Working with AI agents

AI coding agents work on ludwie the way people do: on a branch, through a pull request with a Conventional
Commit title, with `cargo xtask ci` run before every push. Everything after that runs on GitHub and is driven with
`gh`, so an agent can take a change from a branch to a published release, and a person can follow every step in
the web interface.

Agents read `AGENTS.md` at the root of the repository. This page shows the same text, so the rules for people and
for agents cannot drift apart. [Releasing](releasing.md) explains what each release step does.

{{#include ../../../AGENTS.md:rules}}

## Claude Code

Claude Code reads `CLAUDE.md`, which loads `AGENTS.md` and adds what is particular to Claude Code.
`.claude/settings.json` has it run `.claude/hooks/guard.sh` before each command and each edit, to hold it to the
rules above that a script can check:

- An edit to a file git tracks needs a branch named `<type>/<topic>`: not `main`, and not a detached commit unless a
  rebase, merge or cherry-pick is under way.
- `--no-verify` is refused, and so is pushing a `v*` tag.
- `git push` and `gh pr create` wait until `cargo xtask ci` has passed on the commit, with nothing left uncommitted.

The checks run through `.claude/hooks/ci.sh`, which you can also start yourself. It runs `cargo xtask ci` the way
GitHub's runners see a machine: with `LUDWIE_PACKS` pointing at nothing and a home of its own, so the packs and
models on your computer do not change what the tests do, and with the settings CI builds with (no incremental
builds, and debug information only for line tables) unless your environment sets its own. It writes its log to
`target/claude-ci.log` and remembers each tree it passed on, in any worktree of the repository, so a push of that tree
from any of them goes out without a second run. One run goes at a time in the repository, because a build in each of
two checkouts at once can fill a disk.

Settings of your own go in `.claude/settings.local.json`, and notes for your own sessions in `CLAUDE.local.md`; git
leaves both out. `/effort max` lasts only for the session it is typed in; with
`{"env": {"CLAUDE_CODE_EFFORT_LEVEL": "max"}}` in `.claude/settings.local.json`, every session in the repository
starts at the highest effort, at the cost of more tokens.

## Design skills

Work on the studio's look goes through design skills, which Claude Code finds in `.claude/skills/` and which any
other agent can read as plain Markdown. [Their README](https://github.com/devlato/claudius/tree/main/.claude/skills)
says where each comes from, under which licence, and how to update it.

- `ui-design` is ludwie's own and comes first: how to see each screen with a scripted run (`shot:`, with `size:`
  and `look:`, [Scripted runs](../engineering/ui.md#scripted-runs)), which skill does what, and how advice written for
  the web turns into egui.
- `impeccable` is a design method: critique scored by a rubric, polish, layout, type, colour, distilling, making a
  screen bolder or quieter, the words, and a way to choose a new look. Type `/impeccable` for its commands.
- `macos-design-guidelines` holds Apple's guidelines for Mac apps as rules: menus, keys, windows, the pointer and
  accessibility. ludwie takes its rules for behaviour, not its look.

The skills read two files at the root of the repository. `PRODUCT.md` says who the studio is for, what egui draws and
what it does not, and each platform's ways. `DESIGN.md` says what the look is. The look is the same on every platform;
what differs from one to another is behaviour.

The studio stays in Rust ([0008](../design/0008-egui.md)). Most design advice is written for the web, so the skills
are used for their judgement, and what they suggest is built in `theme.rs` and `widgets.rs`. Impeccable's tools for
HTML pages (live mode, its detector and its hook) are left out or off. `deny.toml` bans the crates that would put the
studio in a webview or a web framework.

Anthropic's design plugin adds a critique, an accessibility review and a guide to interface copy that work from a
screenshot:

```sh
claude plugin marketplace add anthropics/knowledge-work-plugins
claude plugin install design@knowledge-work-plugins
```
