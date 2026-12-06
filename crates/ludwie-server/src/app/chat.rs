//! The chat between the person, in the studio, and the assistants connected to ludwie over MCP: what each says, in
//! order, kept beside the person's voice in the settings folder (`chat.jsonl`, a message a line) when the voice is kept,
//! so that it is there after a restart until the person clears it; and who listens for what the person writes now.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ludwie_api::{CHAT_SHOWN, ChatMessage, ChatView};

/// how long an assistant counts as listening after its wait ends: it calls `wait_for_message` again at once
const LINGER: Duration = Duration::from_secs(20);

/// the most a message holds
pub const MOST: usize = 4000;

#[derive(Default)]
pub struct Chat {
    messages: Vec<ChatMessage>,
    file: Option<PathBuf>,
    /// who listens, and until when (ms since 1970)
    listening: Option<(String, u64)>,
    /// the last id a message was given, cleared or not: ids go on from it, so that an assistant waiting after one
    /// hears what is said after a clear
    last_id: u64,
    /// the message an agent is still writing, kept once it is whole
    writing: Option<u64>,
    /// the session of each agent ludwie started for the chat, by the agent's name, kept beside the chat
    /// (`chat-sessions.json`) so that an agent started again after a restart picks up the conversation
    sessions: BTreeMap<String, String>,
}

/// where the agents' sessions are kept, beside the chat's file
fn sessions_file(chat: &Path) -> PathBuf {
    chat.with_file_name("chat-sessions.json")
}

/// what a cleared chat's file holds: the last id given, which a ludwie before 0.7 passes over as a line it cannot read
#[derive(serde::Serialize, serde::Deserialize)]
struct Cleared {
    cleared: u64,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Chat {
    /// the chat kept in `file`, as any ludwie wrote it: a line that does not read is passed over
    pub fn open(file: Option<PathBuf>) -> Chat {
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let (mut messages, mut last_id) = (Vec::new(), 0);
        for line in text.lines() {
            if let Ok(m) = serde_json::from_str::<ChatMessage>(line) {
                last_id = last_id.max(m.id);
                messages.push(m);
            } else if let Ok(c) = serde_json::from_str::<Cleared>(line) {
                last_id = last_id.max(c.cleared);
            }
        }
        // an answer is kept once it is whole, after what was said while it was written
        messages.sort_by_key(|m| m.id);
        let sessions = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(sessions_file(f)).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Chat { messages, file, last_id, sessions, ..Chat::default() }
    }

    /// the session the agent `name` had in this chat, to pick up again
    pub fn session_of(&self, name: &str) -> Option<String> {
        self.sessions.get(name).cloned()
    }

    /// the session the agent `name` has now, kept for when it starts again
    pub fn keep_session(&mut self, name: &str, id: &str) {
        self.sessions.insert(name.to_string(), id.to_string());
        self.write_sessions();
    }

    fn write_sessions(&self) {
        let Some(f) = &self.file else { return };
        let to = sessions_file(f);
        let written = match self.sessions.is_empty() {
            true => std::fs::remove_file(&to)
                .or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
            false => serde_json::to_string_pretty(&self.sessions)
                .map_err(std::io::Error::other)
                .and_then(|t| std::fs::write(&to, t)),
        };
        if let Err(e) = written {
            tracing::warn!("could not keep the agents' sessions in {}: {e}", to.display());
        }
    }

    /// Adds what `from` (none: the person) says, in answer to `reply_to`, and keeps it; its id, or why it is not said.
    pub fn say(&mut self, from: Option<String>, text: &str, reply_to: Option<u64>) -> Result<u64, String> {
        self.add(from, text, reply_to, false)
    }

    /// adds a line about what the agent `from` does (`ChatMessage::note`), and keeps it
    pub fn note(&mut self, from: &str, text: &str) {
        let _ = self.add(Some(from.to_string()), text, None, true);
    }

    fn add(&mut self, from: Option<String>, text: &str, reply_to: Option<u64>, note: bool) -> Result<u64, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("say something: the message is empty".into());
        }
        if text.chars().count() > MOST {
            return Err(format!("a message holds {MOST} characters at most"));
        }
        if let Some(r) = reply_to.filter(|r| !self.messages.iter().any(|m| m.id == *r)) {
            return Err(format!("there is no message {r} to answer"));
        }
        // what the agent does ends the piece of its answer before it, which goes on after it; what anyone else says
        // leaves the answer being written as it is
        if note {
            self.finish();
        }
        self.last_id += 1;
        let id = self.last_id;
        let m = ChatMessage { id, from, text: text.to_string(), at: now_ms(), reply_to, note };
        self.keep(&m);
        self.messages.push(m);
        Ok(id)
    }

    fn keep(&self, m: &ChatMessage) {
        if let Some(f) = &self.file
            && let Ok(line) = serde_json::to_string(m)
        {
            use std::io::Write;
            let kept = std::fs::OpenOptions::new().create(true).append(true).open(f);
            if let Err(e) = kept.and_then(|mut file| writeln!(file, "{line}")) {
                tracing::warn!("could not keep the chat in {}: {e}", f.display());
            }
        }
    }

    /// What the agent `from` writes, a piece at a time: on to the message it is writing, or a new one that answers
    /// the person's latest. It is kept once it is whole (`finish`).
    pub fn stream(&mut self, from: &str, piece: &str) {
        // on to the message it is writing, wherever it is: the person may have written since
        if let Some(m) = self.messages.iter_mut().rev().find(|m| Some(m.id) == self.writing) {
            let room = MOST.saturating_sub(m.text.chars().count());
            m.text.extend(piece.chars().take(room));
            return;
        }
        self.last_id += 1;
        let id = self.last_id;
        let reply_to = self.messages.iter().rev().find(|m| m.from.is_none()).map(|m| m.id);
        let (from, text, at) = (Some(from.to_string()), piece.chars().take(MOST).collect(), now_ms());
        self.messages.push(ChatMessage { id, from, text, at, reply_to, note: false });
        self.writing = Some(id);
    }

    /// the message an agent was writing is whole, and kept; one it wrote nothing in goes
    pub fn finish(&mut self) {
        let Some(id) = self.writing.take() else { return };
        let Some(i) = self.messages.iter().rposition(|m| m.id == id) else { return };
        let text = self.messages[i].text.trim().to_string();
        if text.is_empty() {
            self.messages.remove(i);
            return;
        }
        self.messages[i].text = text;
        self.keep(&self.messages[i]);
    }

    /// `who` listens for what the person writes, for `for_` and a little after
    pub fn listen(&mut self, who: String, for_: Duration) {
        self.listening = Some((who, now_ms() + (for_ + LINGER).as_millis() as u64));
    }

    /// `who` listens for as long as it runs (an agent ludwie started), until `unhold`
    pub fn hold(&mut self, who: &str) {
        self.listening = Some((who.to_string(), u64::MAX));
    }

    /// `who` listens no more (an agent ludwie started has gone); an assistant listening over MCP stays
    pub fn unhold(&mut self, who: &str) {
        if self.listening.as_ref().is_some_and(|(w, until)| w == who && *until == u64::MAX) {
            self.listening = None;
        }
    }

    /// the chat's history goes, here and in its file, which keeps only the last id given (`Cleared`), so that ids go on
    /// from it after a restart too
    pub fn clear(&mut self) {
        self.messages.clear();
        self.writing = None;
        // the conversation starts again, with the agents too
        self.sessions.clear();
        self.write_sessions();
        if let Some(f) = &self.file
            && let Ok(line) = serde_json::to_string(&Cleared { cleared: self.last_id })
            && let Err(e) = std::fs::write(f, format!("{line}\n"))
        {
            tracing::warn!("could not clear the chat in {}: {e}", f.display());
        }
    }

    /// the latest messages, and who listens now
    pub fn view(&self) -> ChatView {
        let listening = self.listening.as_ref().filter(|(_, until)| *until > now_ms());
        let from = self.messages.len().saturating_sub(CHAT_SHOWN);
        ChatView {
            messages: self.messages[from..].to_vec(),
            listening: listening.map(|(who, _)| who.clone()),
            listening_until: listening.map(|(_, until)| *until).filter(|u| *u != u64::MAX),
            writing: self.writing,
            ..ChatView::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each agent's session is kept beside the chat and read back after a restart, and goes when the chat is cleared.
    #[test]
    fn the_agents_sessions_are_kept_beside_the_chat_until_it_is_cleared() {
        let dir = std::env::temp_dir().join(format!("ludwie-chat-sessions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("chat.jsonl");
        let mut chat = Chat::open(Some(file.clone()));
        assert_eq!(chat.session_of("Claude Code"), None);
        chat.keep_session("Claude Code", "s-1");
        chat.keep_session("Codex", "c-9");
        let again = Chat::open(Some(file.clone()));
        assert_eq!(again.session_of("Claude Code").as_deref(), Some("s-1"), "read back after a restart");
        assert_eq!(again.session_of("Codex").as_deref(), Some("c-9"));
        chat.clear();
        assert_eq!(chat.session_of("Claude Code"), None);
        assert_eq!(Chat::open(Some(file)).session_of("Codex"), None, "cleared in its file too");
        assert!(!dir.join("chat-sessions.json").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn what_is_said_is_kept_in_order_and_there_again_until_it_is_cleared() {
        let file = std::env::temp_dir().join(format!("ludwie-chat-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut chat = Chat::open(Some(file.clone()));
        assert_eq!(chat.say(None, "  make the drop hit harder  ", None), Ok(1));
        assert_eq!(chat.say(Some("Claude Code".into()), "louder kick, a crash on the one", Some(1)), Ok(2));
        assert!(chat.say(None, "   ", None).is_err());
        assert!(chat.say(None, "and?", Some(9)).unwrap_err().contains("no message 9"));
        let again = Chat::open(Some(file.clone())).view();
        let said: Vec<(u64, Option<&str>, &str, Option<u64>)> =
            again.messages.iter().map(|m| (m.id, m.from.as_deref(), m.text.as_str(), m.reply_to)).collect();
        assert_eq!(
            said,
            [
                (1, None, "make the drop hit harder", None),
                (2, Some("Claude Code"), "louder kick, a crash on the one", Some(1))
            ]
        );
        chat.clear();
        let mut again = Chat::open(Some(file.clone()));
        assert!(again.view().messages.is_empty(), "its history goes");
        // ids go on after a clear, after a restart too: an assistant waiting after message 2 hears message 3
        assert_eq!((chat.say(None, "and now?", None), again.say(None, "and now?", None)), (Ok(3), Ok(3)));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn what_the_person_writes_while_an_answer_comes_leaves_the_rest_of_it_in_its_message() {
        let file = std::env::temp_dir().join(format!("ludwie-chat-follow-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut chat = Chat::open(Some(file.clone()));
        chat.say(None, "make the drop hit harder", None).unwrap();
        chat.stream("Claude Code", "A louder kick");
        assert_eq!(chat.say(None, "and the snare?", None), Ok(3));
        chat.stream("Claude Code", ", and a crash on the one.");
        chat.finish();
        for chat in [chat.view(), Chat::open(Some(file.clone())).view()] {
            let said: Vec<(u64, &str, Option<u64>)> =
                chat.messages.iter().map(|m| (m.id, m.text.as_str(), m.reply_to)).collect();
            assert_eq!(
                said,
                [
                    (1, "make the drop hit harder", None),
                    (2, "A louder kick, and a crash on the one.", Some(1)),
                    (3, "and the snare?", None)
                ]
            );
        }
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn an_agents_answer_comes_in_pieces_into_one_message_kept_once_it_is_whole() {
        let file = std::env::temp_dir().join(format!("ludwie-chat-stream-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut chat = Chat::open(Some(file.clone()));
        chat.say(None, "make the drop hit harder", None).unwrap();
        chat.stream("Claude Code", "A louder kick");
        chat.stream("Claude Code", ", and a crash on the one. ");
        assert_eq!(chat.view().messages[1].text, "A louder kick, and a crash on the one. ", "seen as it is written");
        assert_eq!(Chat::open(Some(file.clone())).view().messages.len(), 1, "kept only once it is whole");
        chat.finish();
        let again = Chat::open(Some(file.clone())).view();
        let m = &again.messages[1];
        assert_eq!(
            (m.id, m.from.as_deref(), m.text.as_str(), m.reply_to),
            (2, Some("Claude Code"), "A louder kick, and a crash on the one.", Some(1))
        );
        chat.stream("Claude Code", "  ");
        chat.finish();
        assert_eq!(chat.view().messages.len(), 2, "an answer with nothing in it goes");
        chat.hold("Claude Code");
        let v = chat.view();
        assert_eq!((v.listening.as_deref(), v.listening_until), (Some("Claude Code"), None), "for as long as it runs");
        chat.unhold("Claude Code");
        assert_eq!(chat.view().listening, None);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn an_assistant_listens_for_as_long_as_it_waits_and_a_little_after() {
        let mut chat = Chat::default();
        assert_eq!(chat.view().listening, None);
        chat.listen("Claude Code".into(), Duration::from_secs(50));
        let v = chat.view();
        assert_eq!(v.listening.as_deref(), Some("Claude Code"));
        let left = v.listening_until.unwrap() - now_ms();
        assert!((69_000..=70_000).contains(&left), "{left}");
        chat.listening = Some(("Claude Code".into(), now_ms() - 1));
        assert_eq!(chat.view().listening, None, "gone once its time is up");
    }
}
