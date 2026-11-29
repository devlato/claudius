//! The agents ludwie starts itself and talks to in the studio's chat over the Agent Client Protocol: Claude Code,
//! Gemini CLI or Codex, each as its ACP adapter runs it (`ludwie_api::CHAT_AGENTS`, `COMMANDS`), in a session that
//! has ludwie's own MCP tools (`ludwie mcp --url` of this ludwie). What the person writes in the chat is its
//! prompt, and what it answers comes into the chat as it writes it. It may use ludwie's tools, and nothing else: a
//! permission it asks for anything else is refused, and the chat says so.

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    ContentBlock, InitializeRequest, LoadSessionRequest, McpServer, McpServerStdio, NewSessionRequest,
    PermissionOptionKind, PromptRequest, RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionId, SessionNotification, SessionUpdate, TextContent, ToolCallUpdateFields,
    ToolKind,
};
use agent_client_protocol::{AcpAgent, Agent, ConnectTo};
use ludwie_api::{CHAT_AGENTS, Reply};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use super::{App, no, ok};

/// the command that runs each agent over ACP, by its id in `ludwie_api::CHAT_AGENTS`, as the ACP registry
/// (github.com/agentclientprotocol/registry) has it: the package named, so that an older one installed does not answer
pub const COMMANDS: [(&str, &str); 3] = [
    ("claude", "npx -y @agentclientprotocol/claude-agent-acp"),
    ("gemini", "npx -y @google/gemini-cli --acp"),
    ("codex", "npx -y @agentclientprotocol/codex-acp"),
];

/// what an agent's session tells ludwie: what it writes, a piece at a time, that an answer is whole, a line of
/// its own (a tool it uses, a permission refused), and that it is gone (and why, when it failed)
pub trait Chatting: Send + Sync + 'static {
    fn stream(&self, from: &str, text: &str);
    fn done(&self, from: &str);
    fn note(&self, from: &str, text: &str);
    fn gone(&self, from: &str, why: Option<String>);
    /// the session the agent `from` had in this chat, to pick up again (`session/load`)
    fn session_of(&self, from: &str) -> Option<String>;
    /// the session the agent `from` has now, kept for when it starts again
    fn keep_session(&self, from: &str, id: &str);
}

/// an agent running: the person's messages go to it through this, and it stops when this goes, an answer it is in the
/// middle of too
pub struct Running {
    pub name: String,
    prompts: UnboundedSender<String>,
    stop: Option<oneshot::Sender<()>>,
}

impl Running {
    /// sends the person's message as the agent's next prompt; false once it is gone
    pub fn prompt(&self, text: &str) -> bool {
        self.prompts.send(text.to_string()).is_ok()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// The answer to an agent's asking to use a tool: one of ludwie's own is allowed; anything else is refused with the
/// refusal it offers, which lets it go on without the tool (a cancel would end its turn), and the chat says so
/// (`Some`, what it asked for).
fn permission(r: &RequestPermissionRequest) -> (RequestPermissionOutcome, Option<String>) {
    let offered = |kinds: [PermissionOptionKind; 2]| {
        kinds
            .iter()
            .find_map(|kind| r.options.iter().find(|o| o.kind == *kind))
            .map(|o| RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(o.option_id.clone())))
    };
    if ludwie_own(&r.tool_call.fields)
        && let Some(allow) = offered([PermissionOptionKind::AllowOnce, PermissionOptionKind::AllowAlways])
    {
        return (allow, None);
    }
    let refused = offered([PermissionOptionKind::RejectOnce, PermissionOptionKind::RejectAlways]);
    (refused.unwrap_or(RequestPermissionOutcome::Cancelled), Some(r.tool_call.fields.title.clone().unwrap_or_default()))
}

/// Whether a tool an agent asks to use is one of ludwie's own: named for ludwie, as the agent names its MCP tools
/// (`mcp__ludwie__set_mix`), and nothing ludwie's tools are not, whatever the agent calls it ("Edit
/// ludwie.txt"). None of them edits, deletes or moves a file, runs a command, fetches from the web or names a file
/// it works on.
pub fn ludwie_own(t: &ToolCallUpdateFields) -> bool {
    let named = [&t.name, &t.title].into_iter().flatten().any(|n| n.to_lowercase().contains("ludwie"));
    let other = matches!(
        t.kind,
        Some(ToolKind::Edit | ToolKind::Delete | ToolKind::Move | ToolKind::Execute | ToolKind::Fetch)
    );
    named && !other && t.locations.as_ref().is_none_or(Vec::is_empty)
}

/// a tool as the chat names it: ludwie's own by their names (`get_song`, not `mcp__ludwie__get_song`)
fn tool(title: &str) -> &str {
    title.strip_prefix("mcp__ludwie__").unwrap_or(title)
}

/// Starts the agent `name` over `transport` on a thread of its own, its session in `cwd` with ludwie's tools from
/// `mcp` (the command and its arguments; none in a test), telling `chat` what it does.
pub fn start(
    name: String,
    transport: impl ConnectTo<agent_client_protocol::Client> + 'static,
    mcp: Option<(PathBuf, Vec<String>)>,
    cwd: PathBuf,
    chat: Arc<dyn Chatting>,
) -> Running {
    let (tx, rx) = unbounded_channel();
    let (stop, stopped) = oneshot::channel();
    let who = name.clone();
    std::thread::spawn(move || {
        let why = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            // stopped at any point, starting up (npx fetching it, a sign-in, a handshake that hangs) or in the middle
            // of an answer: the session goes, and with this runtime the agent's process group
            Ok(rt) => rt.block_on(async {
                tokio::select! {
                    ran = session(&who, transport, mcp, cwd, chat.clone(), rx) => ran.err().map(|e| e.to_string()),
                    _ = stopped => None,
                }
            }),
            Err(e) => Some(e.to_string()),
        };
        chat.gone(&who, why);
    });
    Running { name, prompts: tx, stop: Some(stop) }
}

async fn session(
    name: &str,
    transport: impl ConnectTo<agent_client_protocol::Client>,
    mcp: Option<(PathBuf, Vec<String>)>,
    cwd: PathBuf,
    chat: Arc<dyn Chatting>,
    mut prompts: UnboundedReceiver<String>,
) -> Result<(), agent_client_protocol::Error> {
    let (heard, asked, answered, kept) = (chat.clone(), chat.clone(), chat.clone(), chat);
    let (n1, n2, n3) = (name.to_string(), name.to_string(), name.to_string());
    // while a session it had is loaded, the agent says again what was said in it, which the chat holds already
    let replaying = Arc::new(AtomicBool::new(false));
    let quiet = replaying.clone();
    agent_client_protocol::Client
        .v1()
        .on_receive_notification(
            async move |n: SessionNotification, _cx| {
                if quiet.load(Ordering::Acquire) {
                    return Ok(());
                }
                match n.update {
                    SessionUpdate::AgentMessageChunk(c) => {
                        if let ContentBlock::Text(t) = c.content {
                            heard.stream(&n1, &t.text);
                        }
                    }
                    // ludwie's own tools, as it uses them; another is said when it asks for it and is refused
                    SessionUpdate::ToolCall(t) => {
                        let fields = ToolCallUpdateFields::new()
                            .title(t.title.clone())
                            .name(t.name.clone())
                            .kind(t.kind)
                            .locations(t.locations.clone());
                        if ludwie_own(&fields) {
                            heard.note(&n1, &format!("uses {}", tool(&t.title)));
                        }
                    }
                    _ => {}
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |r: RequestPermissionRequest, responder, _cx| {
                let (outcome, refused) = permission(&r);
                if let Some(title) = refused {
                    asked.note(&n2, &format!("asked to {title}: here it may use ludwie's tools, and nothing else"));
                }
                responder.respond(RequestPermissionResponse::new(outcome))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(transport, async move |conn: ConnectionTo<Agent>| {
            let init = conn.send_request(InitializeRequest::new(ProtocolVersion::V1)).block_task().await?;
            let servers: Vec<McpServer> = mcp
                .map(|(command, args)| vec![McpServer::Stdio(McpServerStdio::new("ludwie", command).args(args))])
                .unwrap_or_default();
            // the conversation it had in this chat, picked up where the agent can (`session/load`); else a new one,
            // kept for the next time it starts
            let mut session = None;
            if init.agent_capabilities.load_session
                && let Some(id) = kept.session_of(&n3)
            {
                replaying.store(true, Ordering::Release);
                let load =
                    LoadSessionRequest::new(SessionId::new(id.clone()), cwd.clone()).mcp_servers(servers.clone());
                let loaded = conn.send_request(load).block_task().await;
                replaying.store(false, Ordering::Release);
                if loaded.is_ok() {
                    kept.note(&n3, "picks up the conversation where it left off");
                    session = Some(SessionId::new(id));
                }
            }
            let session_id = match session {
                Some(id) => id,
                None => {
                    let s = conn.send_request(NewSessionRequest::new(cwd).mcp_servers(servers)).block_task().await?;
                    kept.keep_session(&n3, &s.session_id.0);
                    s.session_id
                }
            };
            while let Some(text) = prompts.recv().await {
                let prompt = PromptRequest::new(session_id.clone(), vec![ContentBlock::Text(TextContent::new(text))]);
                let done = conn.send_request(prompt).block_task().await;
                answered.done(&n3);
                done?;
            }
            Ok(())
        })
        .await
}

/// what an agent ludwie started tells the chat
struct ToChat {
    app: Weak<App>,
    /// which of the agents started it is
    n: u64,
}

impl ToChat {
    /// whether it is still the agent running: one the person stopped, or started another in place of, writes nothing
    /// more but that it is gone
    fn current(&self, s: &super::Session) -> bool {
        s.agent.as_ref().is_some_and(|(n, _)| *n == self.n)
    }
}

impl Chatting for ToChat {
    fn stream(&self, from: &str, text: &str) {
        if let Some(app) = self.app.upgrade() {
            app.update(|s| self.current(s).then(|| s.chat.stream(from, text)));
        }
    }

    fn done(&self, _: &str) {
        if let Some(app) = self.app.upgrade() {
            app.update(|s| self.current(s).then(|| s.chat.finish()));
        }
    }

    fn note(&self, from: &str, text: &str) {
        if let Some(app) = self.app.upgrade() {
            app.update(|s| self.current(s).then(|| s.chat.note(from, text)));
        }
    }

    fn session_of(&self, from: &str) -> Option<String> {
        self.app.upgrade().and_then(|app| app.lock().chat.session_of(from))
    }

    fn keep_session(&self, from: &str, id: &str) {
        if let Some(app) = self.app.upgrade() {
            app.lock().chat.keep_session(from, id);
        }
    }

    fn gone(&self, from: &str, why: Option<String>) {
        let Some(app) = self.app.upgrade() else { return };
        app.update(|s| {
            // gone of itself; one stopped, or replaced, had what it was writing kept as it went
            if self.current(s) {
                s.agent = None;
                s.chat.unhold(from);
                s.chat.finish();
            }
            s.chat.note(from, &why.map_or_else(|| "stopped".to_string(), |e| format!("stopped: {e}")));
        });
    }
}

impl App {
    /// whether this ludwie starts agents for the chat: one others reach, or that serves their files, does not
    pub(crate) fn starts_agents(&self) -> bool {
        !self.shared.load(Ordering::Relaxed) && self.roots.is_none()
    }

    /// others reach this ludwie (`--public`, a token)
    pub fn set_shared(&self, shared: bool) {
        self.shared.store(shared, Ordering::Relaxed);
    }

    /// Starts the agent `id` (of `CHAT_AGENTS`) for the chat, in place of one running: its session is in the songs
    /// folder, with this ludwie's tools.
    pub fn start_agent(self: &Arc<Self>, id: &str) -> Reply {
        let v = self.version();
        if !self.starts_agents() {
            return no("a ludwie others reach starts no agents: start one in the ludwie on your own computer", v);
        }
        let name = CHAT_AGENTS.iter().find(|(i, _)| *i == id).map(|(_, n)| *n);
        let command = COMMANDS.iter().find(|(i, _)| *i == id).map(|(_, c)| *c);
        let (Some(name), Some(command)) = (name, command) else {
            let ids: Vec<&str> = CHAT_AGENTS.iter().map(|(i, _)| *i).collect();
            return no(format!("there is no agent {id:?}: ludwie starts {}", ids.join(", ")), v);
        };
        let transport = match AcpAgent::from_str(command) {
            Ok(t) => t,
            Err(e) => return no(format!("{name} does not start: {e}"), v),
        };
        // its session works in the songs folder, which a ludwie that has saved nothing yet has not made
        if let Err(e) = std::fs::create_dir_all(&self.songs) {
            return no(format!("{name} does not start: no songs folder at {}: {e}", self.songs.display()), v);
        }
        let mcp = std::env::current_exe().ok().map(|exe| (exe, vec!["mcp".into(), "--url".into(), self.base_url()]));
        let v = self.run_agent(name, transport, mcp);
        ok(format!("{name} starts: write to it in the chat"), v)
    }

    /// runs the agent `name` over `transport` for the chat, in place of one running; the state's version after
    fn run_agent(
        self: &Arc<Self>,
        name: &str,
        transport: impl ConnectTo<agent_client_protocol::Client> + 'static,
        mcp: Option<(PathBuf, Vec<String>)>,
    ) -> u64 {
        let n = self.agents.fetch_add(1, Ordering::Relaxed) + 1;
        let chat = Arc::new(ToChat { app: Arc::downgrade(self), n });
        let songs = self.songs.clone();
        // started under the session's lock, so that an agent gone at once finds itself the one running, and goes
        self.update(|s| {
            // what the one it replaces was writing is kept as far as it went
            s.chat.finish();
            s.agent = Some((n, start(name.to_string(), transport, mcp, songs, chat)));
            s.chat.hold(name);
            s.version + 1
        })
    }

    /// stops the agent ludwie started for the chat
    pub fn stop_agent(&self) -> Reply {
        let (gone, v) = self.update(|s| {
            let gone = s.agent.take().map(|(_, a)| a.name.clone());
            if let Some(name) = &gone {
                s.chat.unhold(name);
                s.chat.finish();
            }
            (gone, s.version + 1)
        });
        match gone {
            Some(name) => ok(format!("{name} stops"), v),
            None => no("no agent runs", v),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_client_protocol::Channel;
    use agent_client_protocol::v1::schema::{
        AgentCapabilities, ContentChunk, InitializeResponse, LoadSessionResponse, NewSessionResponse, PromptResponse,
        StopReason,
    };
    use ludwie_api::Command;
    use std::sync::Mutex;
    use std::time::Duration;

    /// what an agent's session told ludwie, in order, and the sessions it kept, by the agent's name
    #[derive(Default)]
    struct Told(Mutex<Vec<String>>, Mutex<std::collections::BTreeMap<String, String>>);

    impl Chatting for Told {
        fn stream(&self, from: &str, text: &str) {
            self.0.lock().unwrap().push(format!("{from} writes {text:?}"));
        }
        fn done(&self, from: &str) {
            self.0.lock().unwrap().push(format!("{from} is done"));
        }
        fn note(&self, from: &str, text: &str) {
            self.0.lock().unwrap().push(format!("{from} {text}"));
        }
        fn gone(&self, from: &str, _: Option<String>) {
            self.0.lock().unwrap().push(format!("{from} is gone"));
        }
        fn session_of(&self, from: &str) -> Option<String> {
            self.1.lock().unwrap().get(from).cloned()
        }
        fn keep_session(&self, from: &str, id: &str) {
            self.1.lock().unwrap().insert(from.to_string(), id.to_string());
        }
    }

    /// an agent that can pick up a session it had: as it loads one, it says again what was said in it; a session it
    /// never had it refuses to load. The sessions asked to load go into `loads`.
    async fn remembering(peer: Channel, loads: Arc<Mutex<Vec<String>>>) -> Result<(), agent_client_protocol::Error> {
        Agent
            .v1()
            .on_receive_request(
                async move |r: InitializeRequest, responder, _cx| {
                    let can = AgentCapabilities::new().load_session(true);
                    responder.respond(InitializeResponse::new(r.protocol_version).agent_capabilities(can))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |_: NewSessionRequest, responder, _cx| {
                    responder.respond(NewSessionResponse::new(SessionId::new("first")))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |r: LoadSessionRequest, responder, cx| {
                    loads.lock().unwrap().push(r.session_id.0.to_string());
                    if &*r.session_id.0 != "first" {
                        return responder.respond_with_error(agent_client_protocol::Error::invalid_params());
                    }
                    let chunk = ContentChunk::new(ContentBlock::Text(TextContent::new("what I said before")));
                    let update = SessionUpdate::AgentMessageChunk(chunk);
                    cx.send_notification(SessionNotification::new(r.session_id.clone(), update))?;
                    responder.respond(LoadSessionResponse::new())
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(peer)
            .await
    }

    /// starts `remembering` for the chat `told`, and waits, two seconds at most, until `ready` holds of it
    fn remember(told: &Arc<Told>, loads: &Arc<Mutex<Vec<String>>>, ready: impl Fn(&Told) -> bool) -> Running {
        let (ours, theirs) = Channel::duplex();
        let loads = loads.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let _ = rt.block_on(remembering(theirs, loads));
        });
        let running = start("Remembering".into(), ours, None, std::env::temp_dir(), told.clone());
        for _ in 0..200 {
            if ready(told) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        running
    }

    /// An agent started again picks up the conversation it had in the chat, and what it says again as it loads it is
    /// not written into the chat a second time; a session it cannot pick up gives way to a new one, kept in its place.
    #[test]
    fn an_agent_started_again_picks_up_its_conversation_and_says_nothing_twice() {
        let told = Arc::new(Told::default());
        let loads = Arc::new(Mutex::new(Vec::new()));
        let has = |id: &'static str| move |t: &Told| t.session_of("Remembering").as_deref() == Some(id);
        drop(remember(&told, &loads, has("first")));
        assert_eq!(told.session_of("Remembering").as_deref(), Some("first"), "its new session is kept");
        assert!(loads.lock().unwrap().is_empty(), "nothing to pick up the first time");
        once(&told, "Remembering is gone");
        let picked = "Remembering picks up the conversation where it left off";
        drop(remember(&told, &loads, |t: &Told| t.0.lock().unwrap().iter().any(|l| l == picked)));
        let said = told.0.lock().unwrap().clone();
        assert!(said.iter().any(|l| l == picked), "{said:?}");
        assert_eq!(*loads.lock().unwrap(), vec!["first".to_string()]);
        assert!(!said.iter().any(|t| t.contains("what I said before")), "said twice: {said:?}");
        told.1.lock().unwrap().insert("Remembering".into(), "lost".into());
        drop(remember(&told, &loads, has("first")));
        assert_eq!(loads.lock().unwrap().last().map(String::as_str), Some("lost"), "it tried the session it had");
        assert_eq!(told.session_of("Remembering").as_deref(), Some("first"), "a new session in its place");
    }

    /// an agent that starts to answer, and takes its time over the rest
    async fn slow(peer: Channel) -> Result<(), agent_client_protocol::Error> {
        Agent
            .v1()
            .on_receive_request(
                async move |r: InitializeRequest, responder, _cx| {
                    responder.respond(InitializeResponse::new(r.protocol_version))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |_: NewSessionRequest, responder, _cx| {
                    responder.respond(NewSessionResponse::new(SessionId::new("s")))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |r: PromptRequest, responder, cx| {
                    let chunk = ContentChunk::new(ContentBlock::Text(TextContent::new("let me think")));
                    let update = SessionUpdate::AgentMessageChunk(chunk);
                    cx.send_notification(SessionNotification::new(r.session_id.clone(), update))?;
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    responder.respond(PromptResponse::new(StopReason::EndTurn))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(peer)
            .await
    }

    /// what `told` holds once it has `seen`, or after two seconds
    fn once(told: &Told, seen: &str) -> Vec<String> {
        for _ in 0..200 {
            if told.0.lock().unwrap().iter().any(|t| t == seen) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        told.0.lock().unwrap().clone()
    }

    #[test]
    fn an_agent_stopped_in_the_middle_of_an_answer_goes_and_writes_no_more() {
        let (ours, theirs) = Channel::duplex();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let _ = rt.block_on(slow(theirs));
        });
        let told = Arc::new(Told::default());
        let running = start("Slow".into(), ours, None, std::env::temp_dir(), told.clone());
        assert!(running.prompt("what next?"));
        once(&told, "Slow writes \"let me think\"");
        drop(running);
        let said = once(&told, "Slow is gone");
        assert!(said.iter().any(|t| t == "Slow is gone"), "it goes at once, not when its answer would end: {said:?}");
        assert!(!said.iter().any(|t| t == "Slow is done"), "{said:?}");
    }

    /// an agent that never gets through its start: a download, a sign-in, a handshake that hangs
    async fn hung(peer: Channel) -> Result<(), agent_client_protocol::Error> {
        Agent
            .v1()
            .on_receive_request(
                async move |r: InitializeRequest, responder, _cx| {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    responder.respond(InitializeResponse::new(r.protocol_version))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(peer)
            .await
    }

    #[test]
    fn an_agent_stopped_as_it_starts_goes_at_once() {
        let (ours, theirs) = Channel::duplex();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let _ = rt.block_on(hung(theirs));
        });
        let told = Arc::new(Told::default());
        let running = start("Hung".into(), ours, None, std::env::temp_dir(), told.clone());
        std::thread::sleep(Duration::from_millis(50));
        drop(running);
        let said = once(&told, "Hung is gone");
        assert!(said.iter().any(|t| t == "Hung is gone"), "{said:?}");
    }

    #[test]
    fn an_agent_that_fails_as_it_starts_is_not_left_listening() {
        let app = app();
        let (ours, theirs) = Channel::duplex();
        drop(theirs);
        app.run_agent("Gone", ours, None);
        let chat = until(&app, |c| c.agent.is_none());
        assert_eq!((chat.agent, chat.listening), (None, None));
        assert!(chat.messages.last().is_some_and(|m| m.note && m.text.starts_with("stopped")), "{:?}", chat.messages);
    }

    #[test]
    fn a_tool_refused_is_refused_as_the_agent_offers_so_that_its_turn_goes_on() {
        use agent_client_protocol::v1::schema::{PermissionOption, ToolCallUpdate};
        let both = || {
            vec![
                PermissionOption::new("yes", "Allow", PermissionOptionKind::AllowOnce),
                PermissionOption::new("no", "Reject", PermissionOptionKind::RejectOnce),
            ]
        };
        let asked = |title: &str, options: Vec<PermissionOption>| {
            let call = ToolCallUpdate::new("t", ToolCallUpdateFields::new().title(title.to_string()));
            RequestPermissionRequest::new(SessionId::new("s"), call, options)
        };
        let chosen = |o: RequestPermissionOutcome| match o {
            RequestPermissionOutcome::Selected(s) => s.option_id.to_string(),
            _ => "cancelled".to_string(),
        };
        let (allowed, refused) = permission(&asked("mcp__ludwie__get_song", both()));
        assert_eq!((chosen(allowed), refused), ("yes".to_string(), None));
        let (outcome, refused) = permission(&asked("Bash: ls", both()));
        assert_eq!((chosen(outcome), refused.as_deref()), ("no".to_string(), Some("Bash: ls")));
        let only = vec![PermissionOption::new("yes", "Allow", PermissionOptionKind::AllowOnce)];
        assert_eq!(chosen(permission(&asked("Bash: ls", only)).0), "cancelled", "none offered to refuse with");
    }

    /// an agent that answers each prompt with what it heard, in two pieces
    async fn echo(peer: Channel) -> Result<(), agent_client_protocol::Error> {
        Agent
            .v1()
            .on_receive_request(
                async move |r: InitializeRequest, responder, _cx| {
                    responder.respond(InitializeResponse::new(r.protocol_version))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |_: NewSessionRequest, responder, _cx| {
                    responder.respond(NewSessionResponse::new(SessionId::new("s")))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |r: PromptRequest, responder, cx| {
                    let said = match r.prompt.first() {
                        Some(ContentBlock::Text(t)) => t.text.clone(),
                        _ => String::new(),
                    };
                    for piece in ["heard: ", said.as_str()] {
                        let chunk = ContentChunk::new(ContentBlock::Text(TextContent::new(piece)));
                        let update = SessionUpdate::AgentMessageChunk(chunk);
                        cx.send_notification(SessionNotification::new(r.session_id.clone(), update))?;
                    }
                    responder.respond(PromptResponse::new(StopReason::EndTurn))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(peer)
            .await
    }

    #[test]
    fn what_the_person_writes_is_the_agents_prompt_and_its_answer_comes_back_in_pieces() {
        let (ours, theirs) = Channel::duplex();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let _ = rt.block_on(echo(theirs));
        });
        let told = Arc::new(Told::default());
        let running = start("Echo".into(), ours, None, std::env::temp_dir(), told.clone());
        assert!(running.prompt("make the drop hit harder"));
        for _ in 0..200 {
            if told.0.lock().unwrap().iter().any(|t| t == "Echo is done") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let said = told.0.lock().unwrap().clone();
        assert_eq!(
            said,
            ["Echo writes \"heard: \"", "Echo writes \"make the drop hit harder\"", "Echo is done"],
            "{said:?}"
        );
        drop(running);
        for _ in 0..200 {
            if told.0.lock().unwrap().iter().any(|t| t == "Echo is gone") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(told.0.lock().unwrap().iter().any(|t| t == "Echo is gone"), "it goes when the studio lets it go");
    }

    fn app() -> Arc<App> {
        let s = crate::app::Settings { library: false, ears: false, auto_render: false, ..Default::default() };
        App::new(s)
    }

    /// waits for the chat to hold what `seen` looks for
    fn until(app: &App, seen: impl Fn(&ludwie_api::ChatView) -> bool) -> ludwie_api::ChatView {
        for _ in 0..300 {
            let chat = app.state().chat;
            if seen(&chat) {
                return chat;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        app.state().chat
    }

    #[test]
    fn the_studios_chat_talks_to_the_agent_ludwie_started_and_stops_it() {
        let app = app();
        let (ours, theirs) = Channel::duplex();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let _ = rt.block_on(echo(theirs));
        });
        app.run_agent("Echo", ours, None);
        let chat = app.state().chat;
        assert_eq!((chat.agent.as_deref(), chat.listening.as_deref()), (Some("Echo"), Some("Echo")));
        assert!(chat.starts_agents, "a ludwie of the person's own starts agents");
        assert!(app.command(Command::ChatSay { text: "make the drop hit harder".into() }).ok);
        let chat = until(&app, |c| c.messages.get(1).is_some_and(|m| m.text == "heard: make the drop hit harder"));
        let said: Vec<(Option<&str>, &str, Option<u64>)> =
            chat.messages.iter().map(|m| (m.from.as_deref(), m.text.as_str(), m.reply_to)).collect();
        assert_eq!(
            said,
            [(None, "make the drop hit harder", None), (Some("Echo"), "heard: make the drop hit harder", Some(1))]
        );
        assert!(app.stop_agent().ok);
        let chat = until(&app, |c| c.messages.len() == 3);
        assert_eq!((chat.agent, chat.listening), (None, None));
        assert_eq!((chat.messages[2].text.as_str(), chat.messages[2].note), ("stopped", true));
        assert!(!app.stop_agent().ok, "none runs now");
    }

    #[test]
    fn a_ludwie_others_reach_starts_no_agents() {
        let app = app();
        app.set_shared(true);
        let r = app.start_agent("claude");
        assert!(!r.ok && r.message.contains("starts no agents"), "{}", r.message);
        assert!(!app.state().chat.starts_agents);
        app.set_shared(false);
        let r = app.start_agent("eliza");
        assert!(!r.ok && r.message.contains("claude, gemini, codex"), "{}", r.message);
        assert_eq!(app.state().chat.agent, None);
    }

    #[test]
    fn an_agent_may_use_ludwies_tools_and_nothing_else() {
        use agent_client_protocol::v1::schema::ToolCallLocation;
        let asked = |title: &str| ToolCallUpdateFields::new().title(title.to_string());
        assert!(ludwie_own(&asked("mcp__ludwie__set_mix")) && ludwie_own(&asked("ludwie: listen")));
        assert!(ludwie_own(&ToolCallUpdateFields::new().name("mcp__ludwie__get_song".to_string())));
        assert!(!ludwie_own(&asked("Bash: rm -rf ~")) && !ludwie_own(&asked("Edit song.rhai")));
        assert!(!ludwie_own(&asked("Edit ludwie.txt").kind(ToolKind::Edit)), "a file's edit, whatever its name");
        assert!(!ludwie_own(&asked("ludwie: run").kind(ToolKind::Execute)));
        let file = asked("Read the ludwie notes").locations(vec![ToolCallLocation::new("/Users/me/notes.txt")]);
        assert!(!ludwie_own(&file), "one that names a file it works on");
        assert_eq!((tool("mcp__ludwie__get_song"), tool("ToolSearch")), ("get_song", "ToolSearch"));
    }
}
