---
name: claudius-setup
description: >-
  Installs, connects and troubleshoots claudius, the music producer with MCP tools for assistants: the installers, the
  sample packs and listening models (claudius setup), checking an installation (claudius doctor), adding claudius to
  Claude Desktop, Claude Code, Cursor, Codex or a cloud assistant such as ChatGPT (claudius connect, a tunnel and a
  token), opening the studio, and fixing what goes wrong. Use it when claudius is not installed or not connected, its
  tools are missing or failing, the verdict has no ears, sounds or packs are missing, the port is taken, or someone
  asks how to set claudius up for an assistant.
---

# Setting up claudius

## Install

| system | command |
|---|---|
| macOS (Apple silicon, Intel), Linux (x86_64, ARM64, glibc 2.38+) | `curl -fsSL https://github.com/devlato/claudius/releases/latest/download/install.sh \| sh` |
| Windows (preview) | `irm https://github.com/devlato/claudius/releases/latest/download/install.ps1 \| iex` in PowerShell |
| from source, with a Rust toolchain | `cargo install --locked --path crates/claudius-cli` and `--path crates/claudius-packs` in a clone |

`claudius update` installs the latest release the way claudius was installed (the studio offers it too). The
installer puts `claudius` and `claudius-packs` in `~/.local/bin` (on a Mac, as links into Claudius.app, which it
installs in Applications; on Windows, in a folder it adds to `PATH`). On Linux without ALSA it installs the headless
build, which serves the studio to a browser instead of opening a window.

Then:

```sh
claudius setup      # the default sample packs (a 3.2 GB download) and the listening and stem models (1.1 GB); asks first
claudius doctor     # what is installed and what is missing, with the fix for each
```

Someone who uses only the studio can download the packs there instead: it offers **Download the packs** when they
are missing (**Download the instruments** when packs installed earlier lack instruments claudius has gained since), and
fetches the models by itself the first time it starts.

`setup --yes` does not ask, `--no-packs` and `--no-models` leave either out, and `--tags` adds the AudioSet tagger
(about 0.35 GB more). Without the packs, claudius plays synthesized sounds only; without the models, the verdict
judges with meters and music theory but has no genre or production reading. Intel Macs have no models at all: ONNX
Runtime has no build for them.

## Connect an assistant

`claudius connect <client>` adds claudius to an assistant and installs these skills where that assistant reads
them. `--remove` takes both out again. Someone without a terminal (the Mac app, the Windows installer) can do the
same in the studio: **?** in the bottom right corner, then **Connect an assistant**.

| client | command | MCP | skills |
|---|---|---|---|
| Claude Code | `claudius connect claude-code` | through `claude mcp add`, for every project | `~/.claude/skills/` |
| Cursor | `claudius connect cursor` | `~/.cursor/mcp.json` | `~/.cursor/skills/` |
| Codex | `claudius connect codex` | `~/.codex/config.toml` | `~/.codex/skills/` |
| Claude Desktop | `claudius connect claude-desktop` | its `claude_desktop_config.json` | zips to upload in Claude's settings, written to a folder it prints |
| anything else | `claudius connect print` | prints the configuration | `claudius skills --out DIR` writes them |

Two installs bring claudius in without its command line. Claude Code's plugin has the MCP server and the skills:
`claude plugin marketplace add devlato/claudius`, then `claude plugin install claudius@claudius`; it starts the
`claudius` on `PATH`, or the path set as its **Claudius program** (`/plugin configure claudius@claudius`). On a Mac,
Claude Desktop's extension is the release's `claudius-<version>.mcpb`: opening it installs it, and it starts
`/Applications/Claudius.app/Contents/MacOS/Claudius` unless its setting names another path. It has no skills, and
neither has a client that cannot take them: the MCP tool `guide` reads them out (topic `songs` first).

- Desktop clients start `claudius mcp` themselves. Quit and reopen Claude Desktop after connecting.
- With `--http`, Claude Code and Cursor connect to a studio that is already running (`http://127.0.0.1:7878/mcp`)
  instead of starting their own.
- When a studio is running, `claudius mcp` drives it, so the assistant edits the song the person has open and they
  hear each change. With no studio, it starts a session of its own and prints the address of its web studio.
- Each assistant's own command adds the MCP server as well, without the skills:
  `claude mcp add --scope user claudius -- claudius mcp` (Claude Code; without `--scope user` it is for the current
  folder only), `codex mcp add claudius -- claudius mcp` (Codex), or the `mcpServers` entry
  `"claudius": { "command": "claudius", "args": ["mcp"] }` in `~/.cursor/mcp.json`. Claude Desktop needs the full
  path, and so does the Mac app dragged from its disk image (`/Applications/Claudius.app/Contents/MacOS/Claudius`);
  `claudius connect print` prints all of them with the full path.

### Assistants in the cloud (ChatGPT, claude.ai)

They cannot start a program or reach 127.0.0.1, so claudius needs a public HTTPS address and a token:

```sh
TOKEN=$(openssl rand -hex 16); echo "$TOKEN"
claudius serve --public --token "$TOKEN"
cloudflared tunnel --url http://127.0.0.1:7878
```

Add a custom connector with `https://<tunnel>/mcp?token=<token>` (ChatGPT's developer mode), or send
`Authorization: Bearer <token>` where the client can. `https://<tunnel>/?token=<token>` opens the studio through the
same tunnel. A shared claudius reads and writes files only in its own folders. Treat the token like a password: who
has it controls claudius.

## Open the studio

- `claudius studio`: the native window with the engine inside; it also serves the web studio, the API and MCP on
  port 7878. `claudius studio FILE` opens a song in it (a `.claudius` project, a `blueprint.json` or a `.rhai`
  script); double-clicking a `.claudius` file opens it in the installed app.
- `claudius serve`: the engine and the web studio at `http://127.0.0.1:7878`, for a browser or a machine without a
  display.

## When something goes wrong

Run `claudius doctor` first; it names most problems. The common ones:

| symptom | cause and fix |
|---|---|
| the verdict has no genre or production scores, or says `earshot is unavailable` | the models are missing: `claudius setup --no-packs`. On Intel Macs this is expected |
| `unknown sound 'piano'`, or `sampled instruments need packs` | the packs are not installed: `claudius setup --no-models`, or `claudius-packs install <pack>` |
| `sampled instruments are off in this session (--synth-only)` | the session was started with `--synth-only`; start it without |
| `port 7878 is taken` | another claudius (then just use it) or another program: `--port` picks another |
| `macOS keeps claudius out of your Downloads folder` (or Desktop, Documents) | macOS protects the folder until the person lets claudius in: they turn it on in System Settings, Privacy & Security, Files and Folders, for the app the message names; or move the file into `~/Music/claudius`. Do not guess at other paths |
| `there is no file at ...: its folder holds ...` | the name was almost right (a straight quote for a curly one, a space): use the name the message gives |
| the assistant shows no claudius tools | the client was not restarted, or its configuration points at an old path: run `claudius connect <client>` again |
| `asks for a token` | the running claudius was started with a token: pass `--token` (or set `CLAUDIUS_TOKEN`) to `claudius mcp` |
| the assistant and the studio show different songs, or the person says the studio does not show what you changed | call `version`: it says which claudius you drive and whether a studio follows it. None follows when `claudius mcp` started before the studio, with a session of its own (restart the assistant once the studio runs), or when an older claudius holds the port (below). No `version` tool at all means the assistant was set up with a claudius before 0.11: ask the person to connect it again from the studio and restart it |
| the assistant knows fewer genres, tools or commands than this claudius has, or the studio says an older claudius holds the port | an older copy (often `~/.local/bin/claudius` from the install script) is what the assistant starts, and what you change goes to its song, not the studio's: the studio's banner, **Stop it and take port 7878**, saves its song, stops it and serves the studio there; `claudius doctor` names it; run `claudius connect <assistant>` from the new one, remove or update the old copy, then restart the assistant |
| `“Claudius” Not Opened` (macOS) | a release older than 0.8.0, or a build of one's own, which Apple has not notarized (the releases since are): download the latest, install with the `curl` command above, or System Settings, Privacy & Security, Open Anyway |
| `busy (rendering)` | a job is running: wait and call `status`; `stop` ends a mutation or an evolution early, but a render always finishes |
| `AAC needs Core Audio (macOS) or ffmpeg` | Windows or Linux without ffmpeg: install it, or export MP3 or Opus |

The full guide, with every message, is in the claudius docs under Troubleshooting.
