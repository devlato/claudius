# Skills for the agents working on ludwie

These skills are for the agents that work on ludwie's code; Claude Code reads them from here. They are not the
skills ludwie gives assistants for making music, which are in `skills/` at the root and ship with ludwie.

| Skill | What it is for | Where it comes from | Licence |
|---|---|---|---|
| `ui-design` | how a change to the studio's look is made and checked, in Rust: which skill does what, how to see each screen, how advice written for the web turns into egui | ludwie | MIT, as the repository |
| `impeccable` | a design method (critique, polish, layout, typeset, colorize, distill, bolder, quieter, clarify and more) and a way to choose a new look | [pbakaus/impeccable](https://github.com/pbakaus/impeccable), `.claude/skills/impeccable/` at `skill-v4.10.0` (commit b49177d3) | Apache-2.0 (`impeccable/LICENSE`, `impeccable/NOTICE.md`) |
| `macos-design-guidelines` | Apple's guidelines for Mac apps as rules: menus, keys, windows, the pointer, accessibility | [ehmo/platform-design-skills](https://github.com/ehmo/platform-design-skills), `skills/macos/SKILL.md` at commit dc2be825 | MIT (`macos-design-guidelines/LICENSE`) |

## What was left out, and why

ludwie's UI is Rust and stays Rust, so what works only on HTML pages is not here:

- From Impeccable: the scripts of its live mode (`scripts/live-browser*.js`, `scripts/modern-screenshot.umd.js`) and
  the font data of its HTML detector (`scripts/data/`). Its design hook is off (`.impeccable/config.json`). Its
  subagents are not installed: the skill does their work itself (`reference/degraded/`).
- From the platform pack: its web guidelines (`skills/web`), which are about HTML, ARIA and CSS and would pull agents
  towards web technology. Its iOS, Android and other guidelines are for platforms ludwie does not run on.

Impeccable's launcher (`scripts/impeccable`) downloads Impeccable's engine from its GitHub releases the first time it
runs, into `~/.impeccable/bin/`, and refuses one whose SHA-256 is not the one in `scripts/engine-checksums.txt`.

## Updating one

Copy the skill again from the new release, leave out the same parts, and change its version here and in `NOTICE`.
For Impeccable, fetch the release's tarball (`gh api repos/pbakaus/impeccable/tarball/skill-vX.Y.Z`) and replace
`.claude/skills/impeccable/` with its `.claude/skills/impeccable/`, its `LICENSE` and its `NOTICE.md`, without the
parts above. Read the difference before you commit it: a skill is instructions an agent follows.
