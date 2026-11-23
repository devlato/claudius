# 0026 Projects

Status: proposed

## Context

A song lives in a folder of the songs folder (`~/Music/ludwie`) once it is saved: its score (`blueprint.json`,
`song.rhai`), its history, its audio and the recordings it plays. A `.ludwie` file is the same song packed into one
file, to share it or to open it on another computer (**Export → Project file**, and Open). The studio has no word for
either. Its window is called ludwie whatever is open; nothing says that a song has changes that are not saved; Save
in Cmd+K opens Download; nothing lists the songs worked on before, except a file dialog; and a song that was never
saved is lost when the app quits or crashes. A process also holds one song ([0005](0005-one-session.md)), so two songs
at once means two ludwie processes on two ports.

devlato, 24 November 2026: "also we need the apps to have a concept of a project, and potentially multi project
work".

What people expect of a project comes from the DAWs and document apps they use: a song is a project with a name, which
is saved where they choose and opened again from a list of recent ones, the window says which one is open and when it
has unsaved changes, Cmd+S saves it, work is not lost to a crash, and on a Mac each project can have its window.

## Decision

1. **A project is a song's folder.** The folder the songs folder already keeps is the project: ludwie saves into it
   and opens from it. A `.ludwie` file stays what it is, the project packed for travel. Opening one unpacks it into a
   new project folder named after its song (`Glass Garden`, then `Glass Garden 2`), so that saving never repacks a
   large file and the person's file is never written over. **Export → Project file** packs the project whenever one is
   wanted.
2. **The studio shows which project is open.** The window's title is the song's title, with a dot before it while there
   are changes not saved (`• Glass Garden — ludwie`), so that a title cut short in the Dock or the Window menu still
   shows the dot; the top bar shows the dot after the song's title. The web studio's tab says the same. A Mac window
   can also mark itself as edited, which puts the dot in its close button, but that needs the native window, which the
   studio does not reach (its crate has no unsafe code): until it does, the title's dot says it.
3. **Save and Save As.** Save (Cmd+S, Ctrl+S elsewhere, and Cmd+K) saves the project into its folder; a song never
   saved goes into a new folder of the songs folder named after it, and the toast says where. Save As (Cmd+Shift+S)
   saves a copy under the name and in the place chosen (a folder anywhere the person may write), which is the open
   project from then on. Download keeps its name and does what it does now: a file of the song's audio. Saving writes
   the score at once and the audio after the render, as save does now.
4. **Recent projects.** The first screen lists the projects most recently saved or opened, newest first, each with its
   title, genre and length; **Open** lists the last ten. A project whose folder holds no song any more drops off the
   list. The list is `.recent.json` in the songs folder, folder paths and when each was worked on, read as a settings
   file is ([0016](0016-settings-any-later-ludwie-reads.md)): in the songs folder rather than the settings folder, so
   that each songs folder (and each test's) has its own.
5. **Nothing lost to a crash.** While a song has changes that its folder does not have, ludwie copies it every two
   minutes into a recovery folder (`.recovery` in the songs folder, a folder for each session), never over the project:
   in the songs folder for the reason the recent list is there. Each session locks its copy's folder while it runs, so
   a copy that no session holds was left by a session that ended without saving. Saving the project, or closing it
   without its changes, removes the copy. At start, the newest copy that a crash left is offered once: "Recover “Glass
   Garden”?", which opens it as the project with its changes not saved, or throws it away.
6. **Several projects at once, later.** A process will hold a session per open project, each as 0005 describes one now
   (its song, history, render, log and one job), and the clients say which project they act on: the app opens a window
   per project, the web studio a tab (`?project=`), the HTTP API and the MCP tools take the project, defaulting to the
   one in front, so that an assistant keeps working on the song the person sees. This changes 0005, and
   [0027](0027-several-projects-at-once.md) records how.

Items 1 to 5 are built first, each its own pull request: the title and the dot, Save and Save As, the recent projects,
then recovery. Item 6 comes after them.

Rejected: a project as a single packed file saved in place, as some DAWs keep theirs. A song's recordings can be
hundreds of megabytes, which every Cmd+S would repack, and a crash during a repack would damage the only copy. A
project as a package (a folder the Finder shows as one file): it would hide the folder from people on a Mac who look in
it for their takes and stems, and it works only on a Mac. Autosave into the project itself: an experiment undone by
quitting would be saved over the work it changed.

## Consequences

- A person sees which song is open and whether it is safe to close it, and gets back to a song from the first screen
  rather than a file dialog.
- The songs folder stays the place songs are kept, and the files in it stay as they are: a project made by an earlier
  ludwie opens as one, and every later ludwie reads these folders (0016).
- A `.ludwie` file opened twice makes two projects. That is the price of never writing over the file.
- Recovery writes the song every two minutes while it has changes: the score is small, the takes are written once.
- Until item 6, one process still holds one song. Opening a project or starting a new song puts the open one in the
  history, where undo brings it back, so the studio asks to save changes only when the app closes.
