# 0027 Several projects at once

Status: proposed

## Context

[0005](0005-one-session.md) gives a ludwie process one session: one song, its history, its render and its job. Every
client, the studio, a browser, an assistant, works on that song. [0026](0026-projects.md) makes the song a project with
a folder, Save, Save As, recent projects and recovery, and leaves several projects at once to a record of its own,
because it changes 0005. This is that record.

devlato, 24 November 2026: "also we need the apps to have a concept of a project, and potentially multi project work".

What people do with several projects open: they keep a song they finished beside the one they are making, to take its
drum sound, its mix or a section from it; they compare two versions of one song; they work on a remix while the
original is open; and they leave one song rendering while they write another. In a DAW or a document app, each project
is a window (on a Mac, Window lists them and Cmd+` goes from one to the next) or a tab, and one of them is in front.

Today a second song means a second ludwie: the studio can start one on the next port, but the two do not know each
other, nothing copies from one to the other, and an assistant drives only the one on its port, which need not be the
song the person looks at.

## Decision

1. **A process holds a session for each open project.** Each project's session is what 0005 calls a session: its song,
   its undo and redo, its history, its render and live mix, its log, its recovery copy (0026) and at most one running
   job. The process keeps what all projects share: the settings, the libraries, the ears, the genres, the port and its
   token, the phone page and the assistants of the chat. At most eight projects are open at a time; opening a ninth
   asks which one to close.
2. **Each open project has an id and one of them is in front.** An id is short and stays the same while the project is
   open (`p1`, `p2` and so on, never used again in that process). The state says every open project (its id, title,
   folder and whether it has changes not saved) and which one is in front: the one the person worked in last, its
   window or tab focused, or the one just opened.
3. **Every client says which project it means, and the front one is meant when it does not.** The HTTP API takes
   `?project=<id>` on every route, and `/api/state` long polls the project it names; the MCP tools take an optional
   `project`; a command without one acts on the front project. Thus a client of today, which names no project, works
   as it does now, on the song in front, and an assistant keeps working on the song the person sees. New commands open
   a project in a session of its own (`open_project`, which Open and the recent projects use when a song is already
   open), close one (`close_project`, which asks to save first as 0026 does when the app closes) and bring one to the
   front (`front`). `status` lists the open projects.
4. **The app opens a window for each project.** Each window is the whole studio for its project and polls its own
   state. On a Mac the Window menu lists the projects, Cmd+` goes to the next, and closing a window closes its project.
   One project plays at a time: Play in one window pauses the song that plays in another, as one pair of speakers would
   want. The phone page plays along with the front project.
5. **A browser shows one project in each tab.** A web studio with a ludwie behind it opens the front project, or the
   project its address names (`?project=p2`); Open there opens a new tab for the new project. The web demo, which has
   no ludwie behind it, already holds a song for each tab: each tab is a project of its own, and nothing changes
   there.
6. **Parts of one project go into another.** Commands copy a track (its part, its sound, its mix and its effects), a
   section (its bars of every track), the mix (buses, returns and the master) or the settings of a song (tempo, key,
   swing) from one open project into another. The studio offers them as **Copy to** in the right-click menu of a track,
   a section and the mixer, with the other open projects to choose from. A copy is one change in the project it goes
   into, and undo there takes it back. A track copied plays what it played: a take, a sample or a recording comes with
   it, copied into the other project's folder when that project saves.
7. **Renders share the computer.** Each project has its own job, so a render of one does not wait for an edit of
   another. But renders use every core, so at most one render runs at a time, and the front project's render goes
   first. A project that is not in front lets go of its live mix and of the tracks it kept for the next render after
   ten minutes, and renders again when it comes to the front.

The work comes in this order, each its own pull request: the sessions and the project ids in the server, with every
route and tool taking `project` and nothing else changed; `open_project`, `close_project`, `front` and the state's
list; the app's windows; the browser's tabs; and **Copy to**.

Rejected:

- **A process for each project**, as today with a port each. The ears and the libraries would load once a project, and
  the models alone take hundreds of megabytes. An assistant would see one project only, and the studio would need to
  keep a connection to each process and find them on their ports. Nothing could copy from one to another without a
  file between them.
- **One session that opens one project after another**, which is 0026 until this record is built. It is enough to
  work on one song, but not to keep one beside another, to compare two, or to copy from one to the other.
- **Projects in tabs in the app's one window.** A Mac person expects a window for each document, which can go side by
  side or to another screen, and a window holds the whole studio for its song. Tabs remain the browser's way.

## Consequences

- The server's `App` divides into what the process keeps and a session for each project, and every command, job and
  long poll finds its project first. One project open works as one session works now, so nothing changes for a person
  who opens one song at a time.
- Each open project costs memory: its song and its history, and its last render with each track's sound kept for the
  next render. A five-minute render is about 115 MB, and each track keeps up to as much again for the bars it plays.
  The limit of eight projects and the ten-minute rule for the projects not in front keep this bounded.
- An assistant that names no project edits the front one, which can change when the person clicks another window. The
  tools' descriptions and the skills tell assistants to name the project when they work on one that is not in front.
- Undo stays a project's own: Cmd+Z in a window takes back that project's last change, whoever made it. A copy from
  one project to another is undone in the project it went into.
- The HTTP API and the MCP tools gain one optional argument everywhere, which the API guide, the skills and the tools'
  descriptions explain in the same pull request as the server's change.
