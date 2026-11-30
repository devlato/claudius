//! `ludwie connect`: add ludwie to an assistant: its MCP configuration, and the skills that teach it ludwie.
//! The studio's "Connect an assistant" does the same through [`FromTheStudio`], which also keeps the studio's answer
//! about usage statistics and hands it the updater (`update.rs`).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Client {
    /// Claude Desktop (claude_desktop_config.json)
    ClaudeDesktop,
    /// Claude Code (through the `claude` command)
    ClaudeCode,
    /// Cursor (~/.cursor/mcp.json)
    Cursor,
    /// Codex (~/.codex/config.toml)
    Codex,
    /// print the configuration for any other client
    Print,
}

impl Client {
    /// the assistants the studio offers to connect
    pub const ASSISTANTS: [Client; 4] = [Client::ClaudeDesktop, Client::ClaudeCode, Client::Cursor, Client::Codex];

    /// as the command line names it (`claude-desktop`)
    pub fn id(self) -> String {
        clap::ValueEnum::to_possible_value(&self).map(|v| v.get_name().to_string()).unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        match self {
            Client::ClaudeDesktop => "Claude Desktop",
            Client::ClaudeCode => "Claude Code",
            Client::Cursor => "Cursor",
            Client::Codex => "Codex",
            Client::Print => "another client",
        }
    }
}

fn exe() -> Result<PathBuf> {
    let e = std::env::current_exe().context("cannot find the ludwie executable")?;
    Ok(e.canonicalize().unwrap_or(e))
}

/// why an assistant should not start ludwie from `exe`: a place macOS takes away again
pub fn temporary(exe: &Path) -> Option<&'static str> {
    let s = exe.to_string_lossy();
    if s.contains("/AppTranslocation/") {
        Some("the copy macOS runs of an app opened where it was downloaded")
    } else if s.to_ascii_lowercase().starts_with("/volumes/ludwie ") {
        Some("its disk image")
    } else {
        None
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default()
}

pub fn claude_desktop_config() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Claude/claude_desktop_config.json")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home).join("Claude/claude_desktop_config.json")
    } else {
        home().join(".config/Claude/claude_desktop_config.json")
    }
}

pub fn cursor_config() -> PathBuf {
    home().join(".cursor/mcp.json")
}

pub fn codex_config() -> PathBuf {
    home().join(".codex/config.toml")
}

/// where a client reads skills, for those that read them from a folder
fn skills_dir(client: Client) -> Option<PathBuf> {
    match client {
        Client::ClaudeCode => Some(home().join(".claude/skills")),
        Client::Cursor => Some(home().join(".cursor/skills")),
        Client::Codex => Some(home().join(".codex/skills")),
        Client::ClaudeDesktop | Client::Print => None,
    }
}

/// how an assistant's configuration has ludwie
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setup {
    Missing,
    /// the assistant starts this command
    Command(String),
    /// the assistant connects to a running ludwie at this URL
    Url(String),
}

fn setup_of(command: Option<&str>, url: Option<&str>) -> Setup {
    match (command, url) {
        (Some(c), _) => Setup::Command(c.to_string()),
        (None, Some(u)) => Setup::Url(u.to_string()),
        (None, None) => Setup::Command(String::new()),
    }
}

/// ludwie in Codex's TOML config
fn codex_setup(path: &Path) -> Setup {
    let doc = std::fs::read_to_string(path).ok().and_then(|t| t.parse::<toml_edit::DocumentMut>().ok());
    match doc.as_ref().and_then(|d| d.get("mcp_servers")).and_then(|s| s.get("ludwie")) {
        Some(e) => setup_of(e.get("command").and_then(|c| c.as_str()), e.get("url").and_then(|u| u.as_str())),
        None => Setup::Missing,
    }
}

/// set or remove `[mcp_servers.ludwie]` in Codex's config, keeping everything else (comments included) and a backup
fn edit_codex(path: &Path, exe: Option<&str>) -> Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut doc: toml_edit::DocumentMut = text.parse().with_context(|| {
        format!("{} is not valid TOML; fix it or move it aside, then run this again", path.display())
    })?;
    match exe {
        Some(exe) => {
            let servers = doc.entry("mcp_servers").or_insert_with(|| {
                let mut t = toml_edit::Table::new();
                t.set_implicit(true);
                toml_edit::Item::Table(t)
            });
            let Some(servers) = servers.as_table_mut() else {
                bail!("mcp_servers in {} is not a table", path.display())
            };
            let mut entry = toml_edit::Table::new();
            entry.insert("command", toml_edit::value(exe));
            entry.insert("args", toml_edit::value(toml_edit::Array::from_iter(["mcp"])));
            servers.insert("ludwie", toml_edit::Item::Table(entry));
        }
        None => {
            if let Some(servers) = doc.get_mut("mcp_servers").and_then(|s| s.as_table_mut()) {
                servers.remove("ludwie");
            }
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if path.exists() {
        std::fs::copy(path, path.with_extension("toml.bak"))?;
    }
    std::fs::write(path, doc.to_string()).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(())
}

/// install the skills where the client reads them, or take them out again
fn skills(client: Client, remove: bool, out: &mut Vec<String>) -> Result<()> {
    let names = crate::skills::names().join(", ");
    match (skills_dir(client), client) {
        (Some(dir), _) if remove => {
            if crate::skills::uninstall(&dir)? > 0 {
                out.push(format!("removed the ludwie skills from {}", dir.display()));
            }
        }
        (Some(dir), _) => {
            crate::skills::install(&dir)?;
            out.push(format!("installed the ludwie skills ({names}) in {}", dir.display()));
        }
        (None, Client::ClaudeDesktop) if !remove => {
            let dir = ludwie::config::songs_dir().join("skills");
            crate::skills::zips(&dir)?;
            out.push(format!(
                "wrote the ludwie skills ({names}) as zips in {}: upload each in Claude's settings, under \
                 Capabilities, to use them in Claude Desktop and on claude.ai",
                dir.display()
            ));
        }
        (None, Client::ClaudeDesktop) => {
            out.push(
                "skills uploaded to Claude stay there: remove them in Claude's settings, under Capabilities".into(),
            );
        }
        (None, _) => {}
    }
    Ok(())
}

/// ludwie in a JSON config (Claude Desktop's, Cursor's, and Claude Code's `~/.claude.json`)
fn json_setup(path: &Path) -> Setup {
    let entry = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.pointer("/mcpServers/ludwie").cloned());
    match entry {
        Some(e) => setup_of(e.get("command").and_then(Value::as_str), e.get("url").and_then(Value::as_str)),
        None => Setup::Missing,
    }
}

/// one assistant on this computer, as `connect` sees it
pub struct Found {
    pub client: Client,
    pub setup: Setup,
    /// installed here, as far as ludwie can tell from the folders it keeps
    pub installed: bool,
}

/// the assistants the studio offers, and how each has ludwie
pub fn assistants() -> Vec<Found> {
    let parent_exists = |p: &Path| p.parent().is_some_and(Path::exists);
    Client::ASSISTANTS
        .into_iter()
        .map(|client| {
            let (setup, installed) = match client {
                Client::ClaudeDesktop => {
                    let path = claude_desktop_config();
                    let app = cfg!(target_os = "macos") && Path::new("/Applications/Claude.app").exists();
                    (json_setup(&path), app || parent_exists(&path))
                }
                Client::ClaudeCode => {
                    let found = home().join(".claude").exists() || claude_command().is_some();
                    (json_setup(&home().join(".claude.json")), found)
                }
                Client::Cursor => (json_setup(&cursor_config()), parent_exists(&cursor_config())),
                Client::Codex | Client::Print => (codex_setup(&codex_config()), parent_exists(&codex_config())),
            };
            Found { client, setup, installed }
        })
        .collect()
}

/// the `claude` command: on PATH, or where its installers put it, since an app opened from the Finder or the Start
/// menu gets a short PATH
fn claude_command() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let usual = [
        home().join(".local/bin"),
        home().join(".claude/local"),
        home().join(".npm-global/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    find_in(path.iter().chain(&usual), names)
}

fn find_in<'a>(dirs: impl IntoIterator<Item = &'a PathBuf>, names: &[&str]) -> Option<PathBuf> {
    dirs.into_iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// where an assistant finds a bare `ludwie`: PATH, and where the installers put it, for the assistants opened from
/// the Finder or the Start menu, which get a short PATH
fn program_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> =
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    dirs.extend([
        home().join(".local/bin"),
        home().join(".cargo/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    dirs
}

/// a word on each ludwie older than this one in `dirs`, where a terminal looks ([`program_dirs`]): a terminal, and an
/// assistant set up with a bare `ludwie`, start that one instead of `exe`
fn older_elsewhere(exe: &Path, dirs: &[PathBuf]) -> Vec<String> {
    let name = if cfg!(windows) { "ludwie.exe" } else { "ludwie" };
    let mut seen = vec![exe.to_path_buf()];
    let mut out = Vec::new();
    for file in dirs.iter().map(|d| d.join(name)) {
        let Ok(real) = file.canonicalize() else { continue };
        if seen.contains(&real) {
            continue;
        }
        seen.push(real);
        if let Some(v) = version_of(&file).filter(|v| ludwie_api::older(v, env!("CARGO_PKG_VERSION"))) {
            out.push(format!(
                "An older ludwie ({v}) is at {}: a terminal, and an assistant set up with a bare `ludwie`, start \
                 that one instead of this. Remove it if this one is all you use, or install it again the way you did \
                 to update it.",
                shown(&file)
            ));
        }
    }
    out
}

/// the version the ludwie at `path` says it is (`ludwie --version`), if it says within a few seconds
fn version_of(path: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut child = Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > std::time::Duration::from_secs(3) {
            child.kill().ok();
            child.wait().ok();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let mut said = String::new();
    child.stdout.take()?.read_to_string(&mut said).ok()?;
    let mut words = said.split_whitespace();
    (words.next() == Some("ludwie")).then(|| words.next().map(str::to_owned)).flatten()
}

/// whether an assistant's `command` starts the ludwie at `exe`: its path, a link to it, or a bare name that finds
/// it in `dirs`, as one set up with the assistant's own command (`claude mcp add ... -- ludwie mcp`) has
fn starts(command: &str, exe: &Path, dirs: &[PathBuf]) -> bool {
    let path = Path::new(command);
    let file = if path.parent().is_some_and(|p| !p.as_os_str().is_empty()) {
        Some(path.to_path_buf())
    } else {
        let exe_name = format!("{command}.exe");
        let names = if cfg!(windows) { vec![exe_name.as_str(), command] } else { vec![command] };
        find_in(dirs, &names)
    };
    file.and_then(|f| f.canonicalize().ok()).is_some_and(|f| f == exe)
}

/// a path as a terminal takes it
fn shown(path: &Path) -> String {
    let s = path.to_string_lossy();
    if s.contains(' ') { format!("\"{s}\"") } else { s.into_owned() }
}

/// Cursor's install link for an `mcpServers` entry: Cursor asks before it adds it. The entry goes in base64, with `+`
/// escaped, since a query string reads `+` as a space.
fn cursor_link(entry: &Value) -> String {
    use base64::Engine as _;
    let config = base64::engine::general_purpose::STANDARD.encode(entry.to_string()).replace('+', "%2B");
    format!("cursor://anysphere.cursor-deeplink/mcp/install?name=ludwie&config={config}")
}

/// runs `claude` with its own folder first on PATH: an npm install of it is a node script, and node is usually
/// installed in the same folder
fn claude(claude: &Path, args: &[impl AsRef<OsStr>]) -> Result<Output> {
    let mut path: Vec<PathBuf> = claude.parent().map(Path::to_path_buf).into_iter().collect();
    path.extend(std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default());
    Command::new(claude)
        .args(args)
        .env("PATH", std::env::join_paths(path)?)
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot run {}", claude.display()))
}

/// change `mcpServers.ludwie` in a JSON config, keeping everything else and a backup of the original
fn edit_config(path: &Path, entry: Option<Value>) -> Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into());
    let mut root: Value =
        serde_json::from_str(if text.trim().is_empty() { "{}" } else { &text }).with_context(|| {
            format!("{} is not valid JSON; fix it or move it aside, then run this again", path.display())
        })?;
    let Some(obj) = root.as_object_mut() else { bail!("{} does not hold a JSON object", path.display()) };
    let servers = obj.entry("mcpServers").or_insert_with(|| Value::Object(Map::new()));
    let Some(servers) = servers.as_object_mut() else { bail!("mcpServers in {} is not an object", path.display()) };
    match entry {
        Some(e) => {
            servers.insert("ludwie".into(), e);
        }
        None => {
            servers.remove("ludwie");
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if path.exists() {
        std::fs::copy(path, path.with_extension("json.bak"))?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&root)? + "\n")
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(())
}

/// the name assistants knew ludwie by before the rename (design 0031)
const OLD_NAME: &str = "claudius";

/// the skills by their names before the rename
const OLD_SKILLS: [&str; 3] = ["claudius-songs", "claudius-remix", "claudius-setup"];

/// whether an assistant's `command` names a program by a path that is not there any more
fn gone(command: &str) -> bool {
    let path = Path::new(command);
    path.is_absolute() && !path.exists()
}

/// Assistants set up before the rename (design 0031) start `claudius` by a path that the update to ludwie took away:
/// the Mac app's (Claudius.app is ludwie.app now) or the Windows installer's (its folder is Programs\ludwie now).
/// Each such entry is set up again for this ludwie, under ludwie's name, with its arguments and a backup of the file,
/// as `connect` keeps one. An entry whose program is still there, such as a link by the old name that the update
/// kept, stays as it is. The skills installed by claudius's names are installed again by ludwie's. What was done, in
/// lines.
pub fn carry_over() -> Vec<String> {
    let Ok(exe) = exe() else { return Vec::new() };
    if temporary(&exe).is_some() {
        return Vec::new();
    }
    let results = [
        (Client::ClaudeDesktop, carry_json(&claude_desktop_config(), &exe)),
        (Client::Cursor, carry_json(&cursor_config(), &exe)),
        (Client::Codex, carry_codex(&codex_config(), &exe)),
        (Client::ClaudeCode, carry_claude_code(&home().join(".claude.json"), &exe)),
    ];
    let mut out = Vec::new();
    for (client, result) in results {
        match result {
            Ok(true) => out.push(format!(
                "{} started claudius from a place that the update to ludwie took away; it starts ludwie now, from {}",
                client.name(),
                exe.display()
            )),
            Ok(false) => {}
            Err(e) => out.push(format!(
                "{} starts claudius from a place that is gone, and setting it up for ludwie failed ({e:#}): run \
                 `ludwie connect {}`",
                client.name(),
                client.id()
            )),
        }
    }
    for client in [Client::ClaudeCode, Client::Cursor, Client::Codex] {
        let Some(dir) = skills_dir(client) else { continue };
        let old: Vec<PathBuf> = OLD_SKILLS.iter().map(|name| dir.join(name)).filter(|d| d.is_dir()).collect();
        if old.is_empty() {
            continue;
        }
        let done = old.iter().try_for_each(std::fs::remove_dir_all).map_err(anyhow::Error::from);
        match done.and_then(|()| crate::skills::install(&dir)) {
            Ok(_) => out.push(format!("the skills in {} are ludwie's now", dir.display())),
            Err(e) => out.push(format!("the skills in {} could not be renamed ({e:#})", dir.display())),
        }
    }
    out
}

/// a JSON config's `mcpServers.claudius` that starts a program which is gone, set up again as `mcpServers.ludwie` for
/// `exe`; whether it was
fn carry_json(path: &Path, exe: &Path) -> Result<bool> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(false) };
    let Ok(mut root) = serde_json::from_str::<Value>(&text) else { return Ok(false) };
    let Some(servers) = root.get_mut("mcpServers").and_then(Value::as_object_mut) else { return Ok(false) };
    let Some(old) = servers.get(OLD_NAME) else { return Ok(false) };
    if !old.get("command").and_then(Value::as_str).is_some_and(gone) {
        return Ok(false);
    }
    let mut entry = old.clone();
    entry["command"] = Value::String(exe.to_string_lossy().into_owned());
    servers.remove(OLD_NAME);
    servers.entry("ludwie").or_insert(entry);
    std::fs::copy(path, path.with_extension("json.bak"))?;
    std::fs::write(path, serde_json::to_string_pretty(&root)? + "\n")
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(true)
}

/// the same in Codex's TOML config, keeping everything else in it
fn carry_codex(path: &Path, exe: &Path) -> Result<bool> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(false) };
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else { return Ok(false) };
    let Some(servers) = doc.get_mut("mcp_servers").and_then(|s| s.as_table_mut()) else { return Ok(false) };
    let Some(old) = servers.get(OLD_NAME) else { return Ok(false) };
    if !old.get("command").and_then(|c| c.as_str()).is_some_and(gone) {
        return Ok(false);
    }
    let mut entry = toml_edit::Table::new();
    entry.insert("command", toml_edit::value(exe.to_string_lossy().into_owned()));
    match old.get("args") {
        Some(args) => entry.insert("args", args.clone()),
        None => entry.insert("args", toml_edit::value(toml_edit::Array::from_iter(["mcp"]))),
    };
    servers.remove(OLD_NAME);
    if !servers.contains_key("ludwie") {
        servers.insert("ludwie", toml_edit::Item::Table(entry));
    }
    std::fs::copy(path, path.with_extension("toml.bak"))?;
    std::fs::write(path, doc.to_string()).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(true)
}

/// the same in Claude Code's own config (`config`, ~/.claude.json), through the `claude` command, which owns that file
fn carry_claude_code(config: &Path, exe: &Path) -> Result<bool> {
    let Ok(text) = std::fs::read_to_string(config) else { return Ok(false) };
    let Ok(root) = serde_json::from_str::<Value>(&text) else { return Ok(false) };
    let Some(old) = root.pointer(&format!("/mcpServers/{OLD_NAME}")) else { return Ok(false) };
    if !old.get("command").and_then(Value::as_str).is_some_and(gone) {
        return Ok(false);
    }
    let Some(cmd) = claude_command() else { bail!("the `claude` command is not on PATH") };
    let args: Vec<String> = old
        .get("args")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_else(|| vec!["mcp".into()]);
    claude(&cmd, &["mcp", "remove", "--scope", "user", OLD_NAME])?;
    claude(&cmd, &["mcp", "remove", "--scope", "user", "ludwie"])?;
    let mut add = vec!["mcp".to_string(), "add".into(), "--scope".into(), "user".into(), "ludwie".into(), "--".into()];
    add.push(exe.to_string_lossy().into_owned());
    add.extend(args);
    let o = claude(&cmd, &add)?;
    if !o.status.success() {
        let why = String::from_utf8_lossy(if o.stderr.is_empty() { &o.stdout } else { &o.stderr });
        bail!("`claude {}` failed: {}", add.join(" "), why.trim());
    }
    Ok(true)
}

pub fn run(client: Client, http: bool, remove: bool, port: u16, with_skills: bool) -> Result<()> {
    for line in carry_over() {
        println!("{line}");
    }
    for line in connect(client, http, remove, port, with_skills)? {
        println!("{line}");
    }
    Ok(())
}

/// connects ludwie to an assistant, or takes it out with `remove`: what was done and what to do next, in lines
pub fn connect(client: Client, http: bool, remove: bool, port: u16, with_skills: bool) -> Result<Vec<String>> {
    let exe = exe()?;
    if !remove && let Some(why) = temporary(&exe) {
        bail!(
            "ludwie is running from {}, {why}, which goes away: move ludwie into Applications, open it \
             from there, and connect again",
            exe.display()
        );
    }
    let mut out = Vec::new();
    let url = format!("http://127.0.0.1:{port}/mcp");
    let stdio = json!({ "command": exe.to_string_lossy(), "args": ["mcp"] });
    match client {
        Client::ClaudeDesktop => {
            if http {
                bail!("Claude Desktop starts local servers itself; leave out --http");
            }
            let path = claude_desktop_config();
            edit_config(&path, (!remove).then_some(stdio))?;
            if remove {
                out.push(format!("removed ludwie from {}", path.display()));
            } else {
                out.push(format!("added ludwie to {}", path.display()));
                out.push("Quit and reopen Claude Desktop; ludwie shows up under the tools menu.".into());
            }
        }
        Client::Codex => {
            if http {
                bail!("Codex starts local servers itself; leave out --http");
            }
            let path = codex_config();
            edit_codex(&path, (!remove).then(|| exe.to_string_lossy().into_owned()).as_deref())?;
            out.push(format!(
                "{} ludwie {} {}",
                if remove { "removed" } else { "added" },
                if remove { "from" } else { "to" },
                path.display()
            ));
            if !remove {
                out.push("Start a new Codex session to load it.".into());
            }
        }
        Client::Cursor => {
            let path = cursor_config();
            let entry = if http { json!({ "url": url }) } else { stdio };
            edit_config(&path, (!remove).then_some(entry))?;
            out.push(format!(
                "{} ludwie {} {}",
                if remove { "removed" } else { "added" },
                if remove { "from" } else { "to" },
                path.display()
            ));
            if !remove {
                out.push("Restart Cursor, or reload its window, to load it.".into());
            }
        }
        Client::ClaudeCode => {
            let args: Vec<String> = if remove {
                vec!["mcp".into(), "remove".into(), "--scope".into(), "user".into(), "ludwie".into()]
            } else if http {
                vec![
                    "mcp".into(),
                    "add".into(),
                    "--scope".into(),
                    "user".into(),
                    "--transport".into(),
                    "http".into(),
                    "ludwie".into(),
                    url.clone(),
                ]
            } else {
                vec![
                    "mcp".into(),
                    "add".into(),
                    "--scope".into(),
                    "user".into(),
                    "ludwie".into(),
                    "--".into(),
                    exe.to_string_lossy().into_owned(),
                    "mcp".into(),
                ]
            };
            match claude_command() {
                Some(cmd) => {
                    if !remove {
                        // `mcp add` refuses a name it already has: a ludwie set up before makes way
                        claude(&cmd, &["mcp", "remove", "--scope", "user", "ludwie"])?;
                    }
                    let o = claude(&cmd, &args)?;
                    if !o.status.success() {
                        let why = String::from_utf8_lossy(if o.stderr.is_empty() { &o.stdout } else { &o.stderr });
                        bail!("`claude {}` failed ({}): {}", args.join(" "), o.status, why.trim());
                    }
                    out.push(format!("done: claude {}", args.join(" ")));
                    if !remove {
                        out.push(
                            "Claude Code sessions started from now on have it; restart one that is running.".into(),
                        );
                    }
                }
                None => out.push(format!(
                    "The `claude` command is not on PATH. Run this where it is:\n\n  claude {}",
                    args.join(" ")
                )),
            }
        }
        Client::Print => {
            let me = shown(&exe);
            out.push(format!("Claude Code, in every project:\n  claude mcp add --scope user ludwie -- {me} mcp"));
            out.push(format!("\nCodex:\n  codex mcp add ludwie -- {me} mcp"));
            out.push(format!(
                "\nCursor: open this link, and Cursor asks before it adds ludwie\n  {}",
                cursor_link(&stdio)
            ));
            out.push(format!(
                "\nClaude Desktop (in its Settings: Developer, Edit Config), ~/.cursor/mcp.json, and any other client \
                 that starts a local server:\n{}",
                serde_json::to_string_pretty(&json!({ "mcpServers": { "ludwie": stdio } }))?
            ));
            out.push(format!("\nOver HTTP, while `ludwie studio` or `ludwie serve` runs:\n  {url}"));
            out.push(
                "\nAssistants in the cloud (ChatGPT) need a public HTTPS address: see `ludwie serve --help` (--public, \
                 --token)."
                    .into(),
            );
            out.push(
                "\nThese add the MCP server. `ludwie connect <assistant>` adds the skills too, and `ludwie skills \
                 --out <folder>` writes them anywhere."
                    .into(),
            );
        }
    }
    if with_skills {
        skills(client, remove, &mut out)?;
    }
    if !remove {
        out.extend(older_elsewhere(&exe, &program_dirs()));
    }
    Ok(out)
}

/// connects assistants for the studio window, which runs in this program (`ludwie studio`)
#[cfg(feature = "studio")]
pub struct FromTheStudio {
    /// the port and the version of an older ludwie the studio found on its port, and runs its own engine beside,
    /// until the studio takes its port (`take_over`)
    pub older: std::sync::Mutex<Option<(u16, String)>>,
    /// the studio's own engine, when it serves one, and how it is served, to serve it on that port too
    pub own: Option<(std::sync::Arc<ludwie_server::App>, ludwie_server::Options)>,
    /// the folder the older ludwie's song was saved in, kept until the port is taken: a try that stops short says
    /// where it is, and the next one offers it to open
    pub saved: std::sync::Mutex<Option<PathBuf>>,
}

#[cfg(feature = "studio")]
impl ludwie_ui::Native for FromTheStudio {
    fn assistants(&self) -> Vec<ludwie_ui::Assistant> {
        use ludwie_ui::Connected;
        let me = exe().unwrap_or_default();
        let dirs = program_dirs();
        assistants()
            .into_iter()
            .map(|f| ludwie_ui::Assistant {
                id: f.client.id(),
                name: f.client.name().into(),
                connected: match f.setup {
                    Setup::Missing => Connected::No,
                    Setup::Command(c) if starts(&c, &me, &dirs) => Connected::ThisApp,
                    Setup::Command(c) => Connected::Other(c),
                    Setup::Url(u) => Connected::Http(u),
                },
                found: f.installed,
                command: format!("{} connect {}", shown(&me), f.client.id()),
            })
            .collect()
    }

    fn connect(&self, id: &str) -> Result<Vec<String>, String> {
        let client = <Client as clap::ValueEnum>::from_str(id, true)?;
        connect(client, false, false, ludwie_server::DEFAULT_PORT, true).map_err(|e| format!("{e:#}"))
    }

    fn statistics(&self) -> Option<bool> {
        match crate::telemetry::status() {
            (_, Some(_)) => Some(false),
            (answer, None) => answer,
        }
    }

    fn set_statistics(&self, on: bool) -> Result<(), String> {
        crate::telemetry::set(on).map_err(|e| format!("{e:#}"))
    }

    fn update(&self) -> ludwie_ui::Update {
        use crate::update::Status;
        use ludwie_ui::Update;
        match crate::update::status() {
            Status::Idle | Status::Checking => Update::None,
            Status::Current => Update::Current,
            Status::Downloading { version, progress } => Update::Downloading { version, progress },
            Status::Ready { version, .. } => Update::Ready { version },
            Status::Elsewhere { version, how } => Update::Elsewhere { version, how },
            Status::Failed(e) => Update::Failed(e),
        }
    }

    fn check_for_updates(&self) {
        crate::update::check_now();
    }

    fn install_update(&self) -> Result<String, String> {
        crate::update::apply(true).map_err(|e| format!("{e:#}"))
    }

    fn automatic_updates(&self) -> bool {
        crate::update::automatic()
    }

    fn set_automatic_updates(&self, on: bool) -> Result<(), String> {
        crate::update::set_automatic(on).map_err(|e| format!("{e:#}"))
    }

    fn older_engine(&self) -> Option<(u16, String)> {
        self.older.lock().ok()?.clone()
    }

    fn take_over(&self) -> Result<ludwie_ui::TakenOver, String> {
        let Some((port, _)) = self.older_engine() else {
            return Err("no older ludwie holds the studio's port".into());
        };
        let Some((app, options)) = &self.own else {
            return Err("this studio drives another ludwie beside the older one rather than its own engine: quit \
                        them both, then open the studio again"
                .into());
        };
        let (older, saved) = crate::takeover::save_older(port).map_err(|e| format!("{e:#}"))?;
        let mut kept = self.saved.lock().map_err(|e| e.to_string())?;
        if saved.is_some() {
            *kept = saved;
        }
        let said = crate::takeover::stop_and_serve(port, older.as_deref(), kept.as_deref(), app, options.clone())
            .map_err(|e| match kept.as_ref() {
                Some(dir) => format!("{e:#} (its song is saved in {})", dir.display()),
                None => format!("{e:#}"),
            })?;
        if let Ok(mut older) = self.older.lock() {
            *older = None;
        }
        Ok(ludwie_ui::TakenOver { said, saved: kept.take().map(|p| p.display().to_string()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_assistant_set_up_for_claudius_where_it_is_gone_starts_ludwie() {
        let dir = std::env::temp_dir().join(format!("ludwie-carry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("ludwie");
        // the old app's program, which the update took away (never made here)
        let gone = dir.join("Claudius.app/Contents/MacOS/Claudius").to_string_lossy().into_owned();
        // Claude Desktop's or Cursor's file: the old entry's program is gone, so it becomes ludwie's
        let json = dir.join("claude_desktop_config.json");
        let entry = json!({ "command": &gone, "args": ["mcp"], "env": { "X": "1" } });
        std::fs::write(&json, json!({ "mcpServers": { "claudius": entry, "other": { "command": "x" } } }).to_string())
            .unwrap();
        assert!(carry_json(&json, &exe).unwrap());
        let root: Value = serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
        assert_eq!(root.pointer("/mcpServers/ludwie/command"), Some(&json!(exe.to_string_lossy())));
        assert_eq!(root.pointer("/mcpServers/ludwie/env/X"), Some(&json!("1")));
        assert!(root.pointer("/mcpServers/claudius").is_none() && root.pointer("/mcpServers/other").is_some());
        assert!(json.with_extension("json.bak").exists());
        // once done, nothing more to do
        assert!(!carry_json(&json, &exe).unwrap());
        // a program that is still there, a link kept by the old name, stays as it is
        let kept = dir.join("claudius");
        std::fs::write(&kept, "").unwrap();
        let cursor = dir.join("mcp.json");
        let before = json!({ "mcpServers": { "claudius": { "command": kept.to_string_lossy(), "args": ["mcp"] } } });
        std::fs::write(&cursor, before.to_string()).unwrap();
        assert!(!carry_json(&cursor, &exe).unwrap());
        assert_eq!(std::fs::read_to_string(&cursor).unwrap(), before.to_string());
        // Codex's file, its other settings kept
        let toml = dir.join("config.toml");
        // a literal string, as Windows' backslashes would be escapes in a basic one
        let codex = format!("model = \"gpt\"\n\n[mcp_servers.claudius]\ncommand = '{gone}'\nargs = [\"mcp\"]\n");
        std::fs::write(&toml, codex).unwrap();
        assert!(carry_codex(&toml, &exe).unwrap());
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(text.starts_with("model = \"gpt\"") && !text.contains("claudius"), "{text}");
        assert_eq!(codex_setup(&toml), Setup::Command(exe.to_string_lossy().into_owned()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn codex_edits_keep_the_rest_of_the_file() {
        let dir = std::env::temp_dir().join(format!("ludwie-codex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let before = "# my settings\nmodel = \"gpt\"\n\n[mcp_servers.other]\ncommand = \"x\"\n";
        std::fs::write(&path, before).unwrap();
        edit_codex(&path, Some("/bin/ludwie")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# my settings\nmodel = \"gpt\""), "{text}");
        assert!(text.contains("[mcp_servers.other]") && text.contains("[mcp_servers.ludwie]"), "{text}");
        assert!(text.contains("command = \"/bin/ludwie\"") && text.contains("args = [\"mcp\"]"), "{text}");
        assert!(codex_setup(&path) == Setup::Command("/bin/ludwie".into()) && path.with_extension("toml.bak").exists());
        edit_codex(&path, None).unwrap();
        assert_eq!(codex_setup(&path), Setup::Missing);
        assert!(std::fs::read_to_string(&path).unwrap().contains("[mcp_servers.other]"));
        // a new file gets just the one table
        std::fs::remove_file(&path).unwrap();
        edit_codex(&path, Some("/bin/ludwie")).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().starts_with("[mcp_servers.ludwie]"));
        std::fs::write(&path, "not = = toml").unwrap();
        assert!(edit_codex(&path, None).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not = = toml");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn edits_keep_other_servers_and_back_up() {
        let dir = std::env::temp_dir().join(format!("ludwie-connect-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"theme":"dark","mcpServers":{"other":{"command":"x"}}}"#).unwrap();
        edit_config(&path, Some(json!({"command": "/bin/ludwie", "args": ["mcp"]}))).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"]["ludwie"]["args"][0], "mcp");
        assert_eq!(json_setup(&path), Setup::Command("/bin/ludwie".into()));
        assert!(path.with_extension("json.bak").exists());
        edit_config(&path, None).unwrap();
        assert_eq!(json_setup(&path), Setup::Missing);
        std::fs::write(&path, "{ not json").unwrap();
        assert!(edit_config(&path, None).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn an_older_ludwie_where_a_terminal_looks_is_named_and_this_one_a_newer_one_or_another_program_is_not() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = std::env::temp_dir().join(format!("ludwie-older-{}", std::process::id()));
        let program = |dir: &str, says: &str| {
            let d = root.join(dir);
            std::fs::create_dir_all(&d).unwrap();
            let file = d.join("ludwie");
            std::fs::write(&file, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            d
        };
        let old = program("old", "ludwie 0.2.0");
        let dirs = [
            old.clone(),
            program("new", "ludwie 999.0.0"),
            program("other", "something 0.1.0"),
            program("me", "ludwie 0.1.0"),
            old.clone(),
            root.join("missing"),
        ];
        let me = root.join("me/ludwie").canonicalize().unwrap();
        let said = older_elsewhere(&me, &dirs);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("(0.2.0)") && said[0].contains(&shown(&old.join("ludwie"))), "{said:?}");
        assert_eq!(version_of(&root.join("missing/ludwie")), None);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_url_is_a_setup_too() {
        let dir = std::env::temp_dir().join(format!("ludwie-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = dir.join("mcp.json");
        std::fs::write(&json, r#"{"mcpServers":{"ludwie":{"url":"http://127.0.0.1:7878/mcp"}}}"#).unwrap();
        assert_eq!(json_setup(&json), Setup::Url("http://127.0.0.1:7878/mcp".into()));
        let toml = dir.join("config.toml");
        std::fs::write(&toml, "[mcp_servers.ludwie]\ncommand = \"/opt/ludwie\"\n").unwrap();
        assert_eq!(codex_setup(&toml), Setup::Command("/opt/ludwie".into()));
        assert_eq!(json_setup(&dir.join("missing.json")), Setup::Missing);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_app_that_macos_moves_or_unmounts_is_not_connected() {
        let translocated = Path::new("/private/var/folders/x/AppTranslocation/1234/d/ludwie.app/Contents/MacOS/ludwie");
        assert!(temporary(translocated).is_some());
        assert!(temporary(Path::new("/Volumes/ludwie 0.2.0/ludwie.app/Contents/MacOS/ludwie")).is_some());
        assert!(temporary(Path::new("/Volumes/ludwie 0.3.0/ludwie.app/Contents/MacOS/ludwie")).is_some());
        assert!(temporary(Path::new("/Applications/ludwie.app/Contents/MacOS/ludwie")).is_none());
        assert!(temporary(Path::new("/Volumes/Music drive/ludwie.app/Contents/MacOS/ludwie")).is_none());
    }

    #[test]
    fn claude_is_found_outside_the_path_too() {
        let dir = std::env::temp_dir().join(format!("ludwie-claude-{}", std::process::id()));
        let (empty, bin) = (dir.join("empty"), dir.join("bin"));
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("claude"), "").unwrap();
        assert_eq!(find_in([&empty, &bin], &["claude"]), Some(bin.join("claude")));
        assert_eq!(find_in([&empty], &["claude"]), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn print_shows_each_assistants_own_command() {
        let text = connect(Client::Print, false, false, 7878, false).unwrap().join("\n");
        let me = shown(&exe().unwrap());
        for line in [
            format!("claude mcp add --scope user ludwie -- {me} mcp"),
            format!("codex mcp add ludwie -- {me} mcp"),
            "cursor://anysphere.cursor-deeplink/mcp/install?name=ludwie&config=".into(),
            "\"mcpServers\"".into(),
            "http://127.0.0.1:7878/mcp".into(),
        ] {
            assert!(text.contains(&line), "{line} in:\n{text}");
        }
    }

    #[test]
    fn the_cursor_link_carries_the_entry() {
        use base64::Engine as _;
        let base64 = base64::engine::general_purpose::STANDARD;
        // a command chosen for the + in its entry's base64 (the rename's "~/bin/ludwie>" has none)
        let entry = json!({ "command": "/opt/ludwie>", "args": ["mcp"] });
        assert!(base64.encode(entry.to_string()).contains('+'), "an entry whose base64 has a +");
        let link = cursor_link(&entry);
        assert!(!link.contains('+'), "{link}");
        let config = link.split_once("&config=").unwrap().1.replace("%2B", "+");
        let decoded = base64.decode(config).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&decoded).unwrap(), entry);
    }

    #[test]
    fn a_setup_that_finds_this_ludwie_is_this_app() {
        let dir = std::env::temp_dir().join(format!("ludwie-starts-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(if cfg!(windows) { "ludwie.exe" } else { "ludwie" });
        std::fs::write(&exe, "").unwrap();
        let exe = exe.canonicalize().unwrap();
        let dirs = vec![bin.clone()];
        assert!(starts(&exe.to_string_lossy(), &exe, &dirs), "its path");
        assert!(starts("ludwie", &exe, &dirs), "its name, on PATH");
        assert!(!starts("ludwie", &exe, std::slice::from_ref(&dir)), "its name, elsewhere on PATH");
        assert!(!starts(&dir.join("other/ludwie").to_string_lossy(), &exe, &dirs), "another ludwie");
        assert!(!starts("", &exe, &dirs));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&exe, dir.join("link")).unwrap();
            assert!(starts(&dir.join("link").to_string_lossy(), &exe, &dirs), "a link to it");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_studio_names_assistants_as_the_command_line_does() {
        let ids: Vec<String> = Client::ASSISTANTS.into_iter().map(Client::id).collect();
        assert_eq!(ids, ["claude-desktop", "claude-code", "cursor", "codex"]);
        for c in Client::ASSISTANTS {
            assert_eq!(<Client as clap::ValueEnum>::from_str(&c.id(), true), Ok(c));
        }
    }
}
