# 0031 claudius is now ludwie

Status: accepted

## Context

On 30 November 2026 the product took a new name, ludwie, and a new address, ludwie.com. The name is written in
lowercase everywhere, also at the start of a sentence. The repository could take the new name in one change, but many
things outside it know the app by the old one:

- the apps people installed, and the way each one updates (the Mac app, the AppImage, the install script's folder,
  the Windows installer);
- the folders where they keep their songs, settings, sample packs and models, and their project files (`.claudius`);
- the environment variables in their scripts (`CLAUDIUS_PACKS` and the others);
- the assistants they set up to start the app, and the skills they installed for them;
- the links to the old website, claudius.devlato.com.

A rename that changes only the repository would leave each of these behind: an app that never updates again, songs
and packs that seem gone, assistants that cannot start it.

## Decision

Everything in the repository takes the new name by one rule, applied by a script: `claudius` becomes `ludwie`,
`CLAUDIUS` becomes `LUDWIE`, and a name in code that takes a capital (a type, a variant, an HTTP header) becomes
`Ludwie`. The same script renames the branches that were open at the time. Kept as they were, because other things
know them by these names:

- the app's identifier, `io.github.devlato.claudius`, by which macOS keeps the microphone permission and the app's
  settings, and the Windows installer's upgrade code: with them, the update to ludwie is an update of the same app;
- the repository's address, until the repository moves (GitHub sends the old address on);
- the Workers already deployed (`claudius-site`, `claudius-feedback`, `claudius-telemetry`), which released apps
  call;
- the released sections of the changelog, and the phrases that name claudius as the old name.

What was made before the rename keeps working, and nothing of it is moved:

- **Folders.** A settings or data folder named `claudius` is used when no `ludwie` folder exists
  (`ludwie_packs::app_dir`), and so is the songs folder. A new install makes `ludwie` folders. The studio keeps its
  settings in the file it kept them in before, while ludwie has none of its own.
- **Environment variables.** A `CLAUDIUS_*` variable counts when the `LUDWIE_*` one is not set
  (`ludwie_packs::env_var`).
- **Project files.** ludwie saves `.ludwie` files and opens `.claudius` and `.zip` files. Each system knows both
  types: the Mac app's `Info.plist`, the Linux file type and the Windows installer.
- **Updates.** For three months, until 1 March 2027, each release publishes every file the apps update from by both
  names: `claudius-<version>-<target>.dmg` beside `ludwie-<version>-<target>.dmg`, and the same for the AppImage, the
  installer and the archives. An app of 0.16 or earlier asks for its file by the old name:
  - the Mac app puts the app in the disk image in the place of its own, so ludwie.app takes the place of
    Claudius.app;
  - the AppImage takes the place of the old one, at its path;
  - the install script's folder copies every program in the archive's `bin` and the web studio in
    `share/claudius/web`, then starts `bin/claudius`. So the archives for macOS and Linux have links by the old
    names: `bin/claudius`, `bin/claudius-packs` and `share/claudius`;
  - the Windows installer of ludwie replaces claudius, as an upgrade of the same product, and installs ludwie in a
    folder of its own.

  ludwie's own updater takes a release's files by either name, and an install's folder in either layout.
- **The command.** Where an install made the `claudius` command (the install script's folder, the Linux packages),
  it stays, as a link to `ludwie`. The Linux packages take the place of the claudius packages.
- **Assistants.** An assistant whose entry `claudius` starts a program that is gone (the Mac app's and the Windows
  installer's programs, after the update) is set up again for ludwie, by ludwie's name, with a backup of its file.
  The studio does this when it opens, and `ludwie connect` does it too. An entry whose program is still there stays
  as it is. The skills installed by their old names are installed again by their new names.
- **The website.** The site is at ludwie.com. claudius.devlato.com and www.ludwie.com send each request to the same
  path on ludwie.com, with a permanent redirect, so that old links and shared demo links still arrive.

Rejected: a new identifier for the new name. macOS would then take ludwie for another app, without the microphone
permission and the settings of the old one, and the old app would stay in Applications. Rejected too: moving the
folders to their new names on the first start. A move of several gigabytes of packs can fail halfway, and an older
version opened after it would find nothing.

## Consequences

- The old name stays in a few places in the code (the folders, the variables, the project type, the release files,
  the links), for as long as installs from before the rename exist. Each place says why.
- Each release is larger for three months, because it holds its update files twice.
- On Windows, the update to ludwie does not open the app again by itself. The updater of 0.16 starts
  `claudius-studio.exe` after the installer, and the upgrade removed it. The changelog says to open ludwie from the
  Start menu.
- The web demo's settings in the browser (the look, the phone's MIDI keys) belong to the old address, and the browser
  does not take them to the new one.
- In Claude Code, the plugin by the old name stays installed until the person replaces it with `ludwie@ludwie`.
