# Skills for AI assistants

These folders teach an assistant how to make music with ludwie: what to do first, how to read the critic and act on
it, how to write the script language, and how to talk about the changes. They are [Agent
Skills](https://agentskills.io): a `SKILL.md` with a short description the assistant reads up front, and reference files
it opens when it needs them.

| skill | for |
|---|---|
| [ludwie-songs](ludwie-songs/SKILL.md) | making and editing songs: the loop of listening, reading the verdict and changing one thing; the script language; the sixty-six genres |
| [ludwie-remix](ludwie-remix/SKILL.md) | working from a recording: analysing it, remixing it in another genre (or remaking its skeleton), chopping it and flipping it into a song |
| [ludwie-setup](ludwie-setup/SKILL.md) | installing ludwie, connecting an assistant, and fixing what goes wrong |

The MCP tools give an assistant the controls; the skills give it the craft. They work with the tools and with the
`ludwie` command alike.

## Installing them

`ludwie connect` installs them along with the MCP server, and `--remove` takes both out again:

| assistant | command | where the skills go |
|---|---|---|
| Claude Code | `ludwie connect claude-code` | `~/.claude/skills/` |
| Cursor | `ludwie connect cursor` | `~/.cursor/skills/` |
| Codex | `ludwie connect codex` | `~/.codex/skills/` |
| Claude Desktop and claude.ai | `ludwie connect claude-desktop` | zips in `~/Music/ludwie/skills/`, to upload in Claude's settings under Capabilities |

`ludwie skills --out <folder>` writes them anywhere, as folders and as zips: for a project's own `.claude/skills/`
or `.cursor/skills/`, or for another assistant that reads skills. An assistant that doesn't read skills can still be
given `ludwie-songs/SKILL.md` as instructions, for example in a ChatGPT project.

The skills are built into the `ludwie` binary, so the ones it installs always match the ludwie that runs them.

## Keeping them right

Every `js` block in these files is run by `cargo test -p ludwie --test docs_examples`, like the examples in the
book, so a skill cannot teach a function that no longer exists. Plain `js` blocks run without the sample packs; mark
a block `js packs` when it needs them, and `js no-run` for a fragment. `skills::FILES` in
`crates/ludwie-cli/src/skills.rs` lists every file a skill has, and a test fails when a file is added here but not
there.

The tool names, commands and messages they quote come from the code: when one of those changes, change the skill in
the same pull request.
