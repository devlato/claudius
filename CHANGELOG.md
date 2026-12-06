# Changelog

All notable changes to ludwie are listed here. The format follows [Keep a Changelog](https://keepachangelog.com),
and ludwie uses [semantic versioning](https://semver.org): until 1.0, a minor version may change the script
language or the API, and the changelog says how.

## [Unreleased]

## [0.18.1] - 2026-12-05

### Changed

- server: A save's song.mp3 is the studio's copy of the render, not encoded a second time ([#564](https://github.com/devlato/claudius/pull/564))

### Documentation

- The tagline, short and long descriptions on the site, the README, the docs and the Claude extension ([#561](https://github.com/devlato/claudius/pull/561))

## [0.18.0] - 2026-12-04

### Added

- site: Llms.txt tells assistants what ludwie is and where its docs are ([#513](https://github.com/devlato/claudius/pull/513))
- site: Each deploy tells search engines through IndexNow which pages the site has ([#515](https://github.com/devlato/claudius/pull/515))
- intent: Needle reads requests and questions with v17f's adapters ([#517](https://github.com/devlato/claudius/pull/517))
- studio: A song remade from a recording names the recording in its title ([#520](https://github.com/devlato/claudius/pull/520))
- radio: Skip shows the next-track mark and a speaker mutes the station ([#522](https://github.com/devlato/claudius/pull/522))
- studio: The window says when the song has changes not saved, and Save As keeps the project where you choose ([#525](https://github.com/devlato/claudius/pull/525))
- studio: The first screen and Open list the projects worked on most recently ([#526](https://github.com/devlato/claudius/pull/526))
- studio: A song with changes not saved is copied every two minutes, and a copy a crash left is offered once ([#527](https://github.com/devlato/claudius/pull/527))
- studio: Closing the app with changes not saved asks whether to save them first ([#528](https://github.com/devlato/claudius/pull/528))
- stems: The vocals come apart cleaner, by Spleeter's own multichannel Wiener filter on both channels ([#532](https://github.com/devlato/claudius/pull/532))
- sampler: A span of a recording dragged across its waveform, or given by start and end, is sampled there and nowhere else, whichever way it goes in ([#536](https://github.com/devlato/claudius/pull/536))
- genres: Hip hop is built on samples by default, as its producers build it ([#542](https://github.com/devlato/claudius/pull/542))
- fx: A guitar amp, and a 4x12 cabinet measured from real recordings ([#544](https://github.com/devlato/claudius/pull/544))
- packs: An electric guitar recorded direct, for the guitar amp and its cabinet to play ([#547](https://github.com/devlato/claudius/pull/547))
- brand: The new logo, a lowercase l shaped like a play button, replaces the C ([#549](https://github.com/devlato/claudius/pull/549))

### Fixed

- packages: The release's downloads retry on every error ([#511](https://github.com/devlato/claudius/pull/511))
- site: The home page says only ludwie, and free ([#510](https://github.com/devlato/claudius/pull/510))
- radio: Two songs the listener can see never share a title ([#514](https://github.com/devlato/claudius/pull/514))
- site: Robots.txt keeps training crawlers out and lets search and assistants in ([#516](https://github.com/devlato/claudius/pull/516))
- site: The docs, the studio demo and the radio let in Cloudflare's Web Analytics too, so that every page is counted ([#518](https://github.com/devlato/claudius/pull/518))
- critic: A quick fix that cannot be made says why in plain words ([#519](https://github.com/devlato/claudius/pull/519))
- studio: In the web demo, Rebuild says what a rebuild can do in a browser ([#523](https://github.com/devlato/claudius/pull/523))
- sampler: Asking for other phrases gives phrases no offer held, for as long as there are any good enough ([#533](https://github.com/devlato/claudius/pull/533))
- studio: A dialog never grows taller than its window: what does not fit scrolls inside it, its head and buttons in reach ([#534](https://github.com/devlato/claudius/pull/534))
- radio: A station's songs take tempos of their genres' ranges: the first is drawn from its range, and after three blends at one tempo the set moves on ([#535](https://github.com/devlato/claudius/pull/535))
- studio: The Record a take card says the take records from the section's first downbeat after the count-in, and an assistant's card keeps its Connect controls at its right ([#537](https://github.com/devlato/claudius/pull/537))
- studio: A mixer strip's level fits beside its mute and solo, and a strip silenced by another's solo keeps its height, the word for it in place of its level ([#538](https://github.com/devlato/claudius/pull/538))
- studio: A floating window never grows taller than the studio's window: what does not fit scrolls inside it, its buttons in reach ([#539](https://github.com/devlato/claudius/pull/539))
- studio: A notice tells apart a render that follows an edit, and a failure that repeats the one before ([#546](https://github.com/devlato/claudius/pull/546))
- scratch: A scratch sounds as a turntable plays a record: the needle follows its speed, a pressing finger judders and scrapes, a fast record mistracks ([#548](https://github.com/devlato/claudius/pull/548))
- phone: A finger pressing or lifting during a slow scratch glides its press in, so the record makes no thump ([#554](https://github.com/devlato/claudius/pull/554))
- fx: A full-scale tone where the guitar amp pushes, 800 Hz, stays at full scale on both halves of its wave ([#550](https://github.com/devlato/claudius/pull/550))
- studio: The demo's log holds its own lines and the engine's in the order they came, and counts them all ([#551](https://github.com/devlato/claudius/pull/551))
- packs: Emilyguitar's size is the 121 MB it downloads, not the 49 MB it keeps ([#552](https://github.com/devlato/claudius/pull/552))

### Documentation

- design: 0026 Projects, proposed: a project is a song's folder, saved, listed and recovered ([#524](https://github.com/devlato/claudius/pull/524))
- design: 0027 Several projects at once, proposed: a session for each open project, a window each, and clients that name the project they mean ([#529](https://github.com/devlato/claudius/pull/529))
- design: 0028 The smart flip, proposed: a remake that keeps the sections that stand for the song, flips the rest and adds the genre's own ([#530](https://github.com/devlato/claudius/pull/530))
- skills: --genre names the song's own genre, whose tempo range its beats are heard in, as the CLI does ([#531](https://github.com/devlato/claudius/pull/531))
- agents: Keep the docs in step, public and private, and record each decision when it is made ([#553](https://github.com/devlato/claudius/pull/553))
- design: 0031 says what earlier versions made keeps working, without telling the change of name ([#557](https://github.com/devlato/claudius/pull/557))

## [0.17.0] - 2026-12-01

### Highlights

- **The app is called ludwie now.** The app, its command, its files and its website (https://ludwie.com) take the
  name. Everything made before still works, as design 0031 describes.

### Upgrading

- The app updates itself to ludwie as to any other version. On a Mac, ludwie.app takes the place of the old app in
  Applications. On Windows, the installer puts ludwie in a folder of its own and adds it to the Start menu; open
  ludwie from the Start menu after the update, because the update does not open it again by itself.
- Songs, projects, settings, sample packs and models stay where they are, and ludwie reads them there. Projects are
  saved as `.ludwie` files now, and project files saved before still open.
- The command an earlier install made still runs ludwie (in the install script's folder and the Linux packages), so
  an assistant set up with it keeps working. An assistant set up with the Mac app or the Windows installer is set up
  again for ludwie when the studio first opens, and so are the skills, which are called `ludwie-songs`,
  `ludwie-remix` and `ludwie-setup` now. `ludwie connect` does the same at any time.
- Environment variables are `LUDWIE_*` now (`LUDWIE_PACKS`, `LUDWIE_HOME` and the others); the earlier ones still
  work when the new one is not set.
- In Claude Code, the plugin is `ludwie@ludwie`: remove the earlier plugin and install it with
  `claude plugin install ludwie@ludwie`.
- For three months, each release also publishes its files under their earlier names, so that apps installed before
  the new name find their update.
- The server's metrics are named `ludwie_*` (`ludwie_uptime_seconds` and the others), and a browser signed in to a
  `ludwie serve --public` signs in once more.
- Themes keep working: theme files made before open as before.

### Added

- radio: List the recordings a song samples, each with a button that plays the original ([#498](https://github.com/devlato/claudius/pull/498))
- studio: The signal flow as a diagram of the mix: tracks into their buses, the buses into the master, the master into the finished song ([#501](https://github.com/devlato/claudius/pull/501))
- engine: Signalsmith Stretch in Rust, so the browser stretches recordings and moves them into a key as the app does ([#503](https://github.com/devlato/claudius/pull/503))
- studio: Feedback in the bottom bar, beside the ? menu, one click away ([#505](https://github.com/devlato/claudius/pull/505))
- site: The site moves to ludwie.com and is named ludwie, with Cloudflare's cookieless analytics ([#506](https://github.com/devlato/claudius/pull/506))
- **Breaking:** The app is called ludwie now ([#507](https://github.com/devlato/claudius/pull/507))

### Fixed

- studio: The switchers between the views and the arrangement's tools look like controls and stay in one place ([#500](https://github.com/devlato/claudius/pull/500))
- studio: The song playing pauses when a long job starts: a new song, a remake or a flip, another genre, a recording sampled in ([#502](https://github.com/devlato/claudius/pull/502))
- studio: The app saves an export or a track's stem where you choose, rather than opening its address in a browser ([#504](https://github.com/devlato/claudius/pull/504))

## [0.16.0] - 2026-11-29

### Added

- ui: The radio is called Infinite Radio, in the app and on the site ([#429](https://github.com/devlato/claudius/pull/429))
- radio: Infinite Radio samples as each genre does, in the app: recordings gathered before a song, credited on air and beside a saved song, opened in the studio as heard ([#430](https://github.com/devlato/claudius/pull/430))
- radio: Infinite Radio samples on the site too: recordings found through the site's search, chosen and cut by the engine, credited on air, handed to the studio ([#433](https://github.com/devlato/claudius/pull/433))
- compose: A new song's name fits its genre: each family's own words and ways of naming songs ([#435](https://github.com/devlato/claudius/pull/435))
- sampler: Its vocals: a recording's whole voice sung through the song open, the song's sections following the recording's ([#437](https://github.com/devlato/claudius/pull/437))
- radio: Not every song samples, a station of two genres or more fuses two of them now and then, and a skip mixes the next song in ([#439](https://github.com/devlato/claudius/pull/439))
- studio: Send feedback, in the studio, the web demo, Cmd+K, the site and for assistants ([#441](https://github.com/devlato/claudius/pull/441))
- radio: Songs blend as a DJ mixes them on a three-band mixer, club songs over their whole beat-only intro, and a record stops only after hip hop and R&B ([#442](https://github.com/devlato/claudius/pull/442))
- studio: + Track's Sampled tab finds a break, a phrase, a texture, a voice or a stab for the song's genre in the free libraries, and holds the first find to sample ([#443](https://github.com/devlato/claudius/pull/443))
- genres: Any number of genres fuse into one, in a new song, a remake of a recording and Change the genre ([#444](https://github.com/devlato/claudius/pull/444))
- studio: + Track opens Add a track, a window with a card for each kind of track, as Add a recording is ([#445](https://github.com/devlato/claudius/pull/445))
- site: Infinite Radio's page is a player: a round play button beside the song on air, its progress, what comes next and the controls in one card ([#447](https://github.com/devlato/claudius/pull/447))
- studio: Record a take, Play from a phone, Publish, Connect an assistant and the command palette in the windows' new look ([#452](https://github.com/devlato/claudius/pull/452))
- studio: The mixer's strips give their faders the room: each track's icon by its name, and mute, solo and its level in one row under the fader ([#453](https://github.com/devlato/claudius/pull/453))
- studio: Infinite Radio's window is a player, as the site's page: a round play button beside the song on air, its progress and what comes next in one card ([#455](https://github.com/devlato/claudius/pull/455))
- studio: Infinite Radio in plain sight: a radio button on the top bar, and Listen to Infinite Radio before a song is open ([#465](https://github.com/devlato/claudius/pull/465))
- studio: Keys for the common actions: add a recording or a track, the phone, the chat, the radio, render, stop ([#467](https://github.com/devlato/claudius/pull/467))
- radio: The browser's songs draw on more instruments, fetched in the background after the first song ([#470](https://github.com/devlato/claudius/pull/470))
- studio: A project file keeps what Publish was given, the details and the cover, and opening it brings them back ([#479](https://github.com/devlato/claudius/pull/479))
- studio: The app saves a song as a project file too, and an assistant and the command line write one with export ([#480](https://github.com/devlato/claudius/pull/480))
- linux: A file manager shows a project file by the cover it carries ([#482](https://github.com/devlato/claudius/pull/482))
- macos: A project the app saves shows the cover it carries as its icon in the Finder ([#483](https://github.com/devlato/claudius/pull/483))

### Fixed

- genres: A song never draws General MIDI's programs (FreePats' synth strings, brass, basses, leads and pads) ([#427](https://github.com/devlato/claudius/pull/427))
- studio: On a Mac the window's own buttons sit on the top bar's line, not above it ([#431](https://github.com/devlato/claudius/pull/431))
- setup: Claudius setup installs only the packs it asks about, and says a small update's size in MB ([#432](https://github.com/devlato/claudius/pull/432))
- palette: Cmd+K offers and finds only what works now, so before a song is open nothing that needs one ([#434](https://github.com/devlato/claudius/pull/434))
- ui: The desktop app's notifications say what is ready and what came of it in plain words, never the log's line ([#436](https://github.com/devlato/claudius/pull/436))
- ui: Choosing a recording's phrases or pieces is a step of the Add a recording window, not a window over it ([#438](https://github.com/devlato/claudius/pull/438))
- config: A Linux computer whose user folders were never set up saves songs in ~/Music/claudius ([#440](https://github.com/devlato/claudius/pull/440))
- radio: A blend hands the beat over on a downbeat when the outgoing song's outro or the next one's intro has none ([#446](https://github.com/devlato/claudius/pull/446))
- studio: The phone's turntable and the recorder keep up on a slow computer, which the studio's browser tests now check in CI ([#416](https://github.com/devlato/claudius/pull/416))
- radio: A skip lands on the next song's beat: an intro without drums plays its last two bars under the mix ([#448](https://github.com/devlato/claudius/pull/448))
- studio: The Add a recording window's phrase boxes, and what a click plays, are each phrase as the sampler cuts it ([#450](https://github.com/devlato/claudius/pull/450))
- ui: In a browser the Add a recording window says that its sung phrases are rough, found in the whole mix ([#451](https://github.com/devlato/claudius/pull/451))
- studio: On a Mac only the studio's windows have their buttons moved onto the top bar, not the Open and Save panels ([#457](https://github.com/devlato/claudius/pull/457))
- site: Infinite Radio credits every recording a song plays, after a skip too, and the studio link carries them all ([#458](https://github.com/devlato/claudius/pull/458))
- studio: Cmd+K offers Cancel only for a job the toolbar's Cancel stops ([#459](https://github.com/devlato/claudius/pull/459))
- studio: A long job's notice waits for the job to end, and says a failure as one ([#460](https://github.com/devlato/claudius/pull/460))
- sampler: Its vocals takes a file chosen in the studio, and the song's own takes play on from its first section ([#461](https://github.com/devlato/claudius/pull/461))
- studio: Add a recording draws one window a frame as its phrases are chosen, and its picker's playback is drawn as it goes ([#462](https://github.com/devlato/claudius/pull/462))
- radio: A fused song counts as each of its genres played, so neither follows it while another can ([#463](https://github.com/devlato/claudius/pull/463))
- studio: Restart to update puts the new Claudius in place in the background, the window answering meanwhile ([#464](https://github.com/devlato/claudius/pull/464))
- studio: The genre search forgives a typo, a word found as typed first ([#466](https://github.com/devlato/claudius/pull/466))
- site: Infinite Radio's page redrawn as a player: drawn icons, a pointer on every control, genre chips that keep their shape ([#468](https://github.com/devlato/claudius/pull/468))
- studio: A held MIDI note keeps its length on a busy page, and the microphone test waits for the microphone to open ([#469](https://github.com/devlato/claudius/pull/469))
- site: The samples Worker searches Openverse as the site's registered application, so the radio samples again ([#471](https://github.com/devlato/claudius/pull/471))
- studio: A window keeps its height while a search changes its list ([#472](https://github.com/devlato/claudius/pull/472))
- studio: A project the app saves on a Mac shows as its name in the Finder, its .claudius hidden ([#473](https://github.com/devlato/claudius/pull/473))
- feedback: A message is counted in characters as the studio counts them, and Send feedback says your system goes with it ([#475](https://github.com/devlato/claudius/pull/475))
- palette: Cmd+K reads a genre typed with a slip as the genre, and a short word with two letters swapped as the word ([#477](https://github.com/devlato/claudius/pull/477))
- studio: A Sampled track's search takes up its first find only until the person searches, brings a recording or closes the window ([#478](https://github.com/devlato/claudius/pull/478))
- studio: A genre chosen to lead a new song leaves the genres fused with it, and the one it replaced does not come back ([#481](https://github.com/devlato/claudius/pull/481))
- studio: The Add a track window holds the studio's keys, as New song and Change the genre do ([#485](https://github.com/devlato/claudius/pull/485))
- studio: The dock grows to fit a whole mixer strip when the Mixer tab is chosen ([#486](https://github.com/devlato/claudius/pull/486))
- radio: An echo or a record stop cuts a song where its hook ends, not eight bars into it ([#487](https://github.com/devlato/claudius/pull/487))
- phone: On a slow page the turntable flings the record only when the finger lifts moving, and a new scratch starts in time ([#488](https://github.com/devlato/claudius/pull/488))
- deps: The security scan passes again: cookie 0.18.3, and heapless's nine unsound notices marked as not reaching claudius ([#489](https://github.com/devlato/claudius/pull/489))
- studio: The demo's engine describes an opened project's cover as the project opens, not after the song renders ([#492](https://github.com/devlato/claudius/pull/492))
- studio: A MIDI take in the browser ends at Stop, and a key let go just before Stop keeps its length ([#493](https://github.com/devlato/claudius/pull/493))
- studio: The dock fits a whole mixer strip, its mute, solo and level too ([#494](https://github.com/devlato/claudius/pull/494))
- studio: A scripted plan's Analyze and Remake wait for the file chosen, which a slow computer hands over seconds after its dialog opens ([#496](https://github.com/devlato/claudius/pull/496))

### Documentation

- site: Claudius is a music producer that listens to its own songs, not only a beatmaker ([#497](https://github.com/devlato/claudius/pull/497))

## [0.15.0] - 2026-11-22

### Added

- genres: A drum lane can drift from bar to bar as a drummer's does, and play its ghost notes on the steps a style names; neither by default ([#408](https://github.com/devlato/claudius/pull/408))
- genres: House as it is made now: a DJ intro, an element every eight bars, its own hats and claps, swing, and chords on piano and organ ([#409](https://github.com/devlato/claudius/pull/409))
- audio: Claudius reads Opus recordings itself, in Ogg, WebM or MP4, so every format it exports opens as a source ([#410](https://github.com/devlato/claudius/pull/410))
- genres: Hip hop's drums are played on drum machines, the TR-808 and uzu's kit, in place of synthesized drums ([#411](https://github.com/devlato/claudius/pull/411))
- genres: Techno with its rumble under the kick, and its builds swept by filters rather than snare rolls ([#412](https://github.com/devlato/claudius/pull/412))
- mix: An effect can be switched off in its chain, kept in its place with all its settings and not heard ([#414](https://github.com/devlato/claudius/pull/414))
- ui: The signal flow as the song's lanes: each track through its effects as blocks that show what they do, zoomed and panned, everything edited where it is ([#415](https://github.com/devlato/claudius/pull/415))
- genres: R&B as a band plays it now: 84 to 108 BPM, a live kit beside the 808, a finger bass on neo-soul and funk lines ([#420](https://github.com/devlato/claudius/pull/420))

### Fixed

- remix: In the web studio, a sung hook a little outside a genre's tempo plays at its own speed, which a sampler meets, not at the range's edge ([#417](https://github.com/devlato/claudius/pull/417))
- analysis: A recording heard whole keeps its bars on the beat through a band's riffs and drift, and starts them on its downbeat more often ([#418](https://github.com/devlato/claudius/pull/418))
- genres: The genre benchmark's beats are heard with the stems' model downloaded when missing, and the beat's change says it needs eight pairs at both lags ([#419](https://github.com/devlato/claudius/pull/419))
- packs: A pack installed before claudius gained instruments in it says what it lacks, and downloading fetches only those ([#422](https://github.com/devlato/claudius/pull/422))
- genres: A slow jam is 90s R&B, now that R&B is played mid-tempo by a band ([#423](https://github.com/devlato/claudius/pull/423))

### Documentation

- site: The landing page leads with what claudius does that no DAW does ([#425](https://github.com/devlato/claudius/pull/425))

## [0.14.0] - 2026-11-21

A song saved from the demo is a project file of its own, `Song.claudius`, in place of a `.zip`: Safari unpacked the zip
it downloaded into a folder, which **Open** could not take. claudius opens a `.claudius` file wherever it opened a
project (Open, the MCP tool `open`, the command `load`), and still opens the `.zip` projects earlier demos saved.

Double-clicked, a `.claudius` file opens in the Claudius app: on a Mac (the Finder, the Dock, Open With), on Windows,
and on Linux from the .deb or .rpm. `claudius studio FILE` opens a song in the studio as it starts.

### Added

- mcp: Arrange makes a change asked for in the person's words, as the palette reads it, as one change ([#347](https://github.com/devlato/claudius/pull/347))
- songs: A bridge, a section of its own kind: under its neighbours, on the drums that keep time, on chords of its own that lead into the next section ([#350](https://github.com/devlato/claudius/pull/350))
- songs: Build-ups stack their styles, take the bars asked at a section's end, and gaps last the beats asked ([#351](https://github.com/devlato/claudius/pull/351))
- studio: A song renamed takes its folder and its history along ([#352](https://github.com/devlato/claudius/pull/352))
- studio: New song from the microphone: up to a minute recorded, then made a song of as a recording chosen is ([#353](https://github.com/devlato/claudius/pull/353))
- ui: Themes: a look of your own or a community's, as a file of the colours it changes, added from Look and kept ([#355](https://github.com/devlato/claudius/pull/355))
- ui: The arrangement, the signal flow and the script are the song's three views, switched over it, and Paint is a tool of the arrangement ([#360](https://github.com/devlato/claudius/pull/360))
- ui: The signal flow as a board to work on: every track a row with its level, pan, mute, solo, meter and effects, wired into its bus, its sends and the master ([#362](https://github.com/devlato/claudius/pull/362))
- ui: The pointer says what a press does: the hand, the grab, a knob's arrows, a tool's crosshair, and the sign of a button that is off ([#363](https://github.com/devlato/claudius/pull/363))
- studio: A song saved from the demo is a project file of its own, Song.claudius, which a browser keeps whole and every claudius opens ([#364](https://github.com/devlato/claudius/pull/364))
- ui: The signal flow board changes a track's sends and the returns' settings where they are ([#366](https://github.com/devlato/claudius/pull/366))
- studio: A .claudius project double-clicked opens in the Claudius app, on a Mac, on Windows and on Linux ([#370](https://github.com/devlato/claudius/pull/370))
- compose: Every song of a genre more its own: other grooves, more ways to write each part, more kits and sounds, each song's drums glued its own way ([#399](https://github.com/devlato/claudius/pull/399))

### Fixed

- studio: A section added is set as the song's own of its kind, else as the genre writes it, or like a section named ([#344](https://github.com/devlato/claudius/pull/344))
- critic: A window Audiobox Aesthetics rates as not a number is left out, so no song gets a total that is not one ([#354](https://github.com/devlato/claudius/pull/354))
- packs: A pack's zip is extracted in Rust, so a computer without unzip installs every pack ([#357](https://github.com/devlato/claudius/pull/357))
- studio: Cancel, or closing the New song window, stops the remake it started, and the song stays as it was ([#361](https://github.com/devlato/claudius/pull/361))
- audio: A cache's first read keeps the file it reads, and a trim takes out first the files larger than the cache keeps now ([#367](https://github.com/devlato/claudius/pull/367))
- ui: A dock shorter than a mixer strip scrolls up and down, the tracks' strips and the master's together ([#369](https://github.com/devlato/claudius/pull/369))
- studio: In the page, a play pressed while the first render is on its way holds across the next, and a song played to its end stays there when its next render arrives ([#373](https://github.com/devlato/claudius/pull/373))
- studio: In the demo, a change that renders at once takes the place of a mix change's wait rather than waiting it out ([#374](https://github.com/devlato/claudius/pull/374))
- ui: A window made smaller shrinks the dock before the arrangement, which keeps the room its rows take ([#375](https://github.com/devlato/claudius/pull/375))
- history: A section renamed together with one added at the end or the last taken out is not said to put the sections in another order ([#378](https://github.com/devlato/claudius/pull/378))
- mcp: Trim_take says its seconds are the recording's own, which a take stretched to the song's tempo plays faster or slower than ([#379](https://github.com/devlato/claudius/pull/379))
- mcp: Status gives the answer of each call whose work went on past it, a song made so in plain words ([#380](https://github.com/devlato/claudius/pull/380))
- site: A skip while the next song mixes in goes to the one after it, Tune in starts after a failed list of genres, and the demo opens a fusion typed into its address ([#382](https://github.com/devlato/claudius/pull/382))
- ui: The radio in the app lets go of the songs it has played, which a change kept for as long as the station played ([#383](https://github.com/devlato/claudius/pull/383))
- studio: A section added to a fusion is set as the fusion writes it, with the drums its second genre plays ([#385](https://github.com/devlato/claudius/pull/385))
- mcp: Arrange makes a reading as the palette does: its edits as one change, and undo, redo and going back as steps of their own ([#386](https://github.com/devlato/claudius/pull/386))
- genres: The variety example takes genres alone, with no count before them, and counts a transition turned off as none ([#387](https://github.com/devlato/claudius/pull/387))
- ui: The studio shows a section's build-up and gap as the song plays them: its switches set before the lengths that turn them on, and a gap as long as the whole section ([#388](https://github.com/devlato/claudius/pull/388))
- studio: A song renamed while a save renders stays one project, exports into the folder it lives in, and a rename or split the session refuses is put back in the studio ([#389](https://github.com/devlato/claudius/pull/389))
- phone: A scratch follows the finger as smoothly as it moves, a record pulled back past its start is silent, and a take keeps every stroke and cut as it was played ([#390](https://github.com/devlato/claudius/pull/390))
- ui: New song's recording from the microphone ends when its tab is left and goes when the dialog closes, and waits for a browser's Allow as the palette does ([#391](https://github.com/devlato/claudius/pull/391))
- site: The web demo plays the drum machines its genres ask for that the site may pass on (uzu's kit, FreePats' synthesizer percussion) instead of synthesized stand-ins ([#392](https://github.com/devlato/claudius/pull/392))
- ui: Themes whose names make one file name are kept apart, a theme named in symbols alone is kept too, and a theme kept again is written whole before its old file goes ([#393](https://github.com/devlato/claudius/pull/393))
- ui: An editor the inspector opens shows in the arrangement's dock, and the view the main area shows is kept between runs ([#394](https://github.com/devlato/claudius/pull/394))
- studio: Closing New song stops its remake by the remake's ticket, wherever the remake is: under way, its file still on its way, or not sent yet ([#395](https://github.com/devlato/claudius/pull/395))
- ui: The board's master loudness keeps the value dragged to, a return no track sends to opens in the inspector, and a track's meter is silent where it does not sound ([#396](https://github.com/devlato/claudius/pull/396))
- ui: The studio's buttons and faders that are off show the sign that they cannot be pressed, and a section shows the grab from the frame its drag starts ([#397](https://github.com/devlato/claudius/pull/397))
- analysis: A whole mix's tempo heard at the octave people tap, not at twice or half of it ([#398](https://github.com/devlato/claudius/pull/398))
- critic: The critic hears a recording clipped or cut to silence over and over, and stops praising it ([#400](https://github.com/devlato/claudius/pull/400))
- remake: A trip hop flip plays a sung hook at its own speed in half time, not stretched by a quarter, on trip hop's drums ([#402](https://github.com/devlato/claudius/pull/402))

### Documentation

- site: The landing page says what claudius is now, with a sitemap and structured data for search ([#365](https://github.com/devlato/claudius/pull/365))
- design: 0017 says the licence of HTDemucs's weights is not clear, as its author now writes, and that none go in until it is ([#368](https://github.com/devlato/claudius/pull/368))

## [0.13.0] - 2026-11-19

`analyze` hears a song's own sections: each found to the bar and at any length (a verse of 17 bars stays 17), named
for what it is (intro, verse, pre-chorus, chorus, bridge, instrumental, outro; intro, build, drop, break and outro in a
track no one sings in), with the letter of the music it plays, where it builds into the next, and the phrases sung, to
the beat. A remake's hook comes from the choruses, and a rework's and a rebuild's sections are named for what they are
(`verse2`, `pre_chorus`, `chorus3`), and a flip's build plays the recording's own build up to where its chorus
starts, so its drop lands where the recording's does. What read `analyze`'s section lines (`bar   8 +16  groove  energy 0.94  kick
bass hats`) reads `bars 9-24  drop (B)  energy 0.94, kick bass hats` now, its bars counted from 1, and its JSON has
each section's `label`, `group`, `build_bars`, `cut` and `sung`, each bar's start (`bar_starts`) and the `phrases`
sung.

A save writes each track's stem only when asked for (`save` with `stems: true` over the MCP and the API; Export, Each
track on its own, in the studio): a song's stems take a gigabyte or more, and every save wrote them twice, into the
song's folder and the render cache. A save the disk has no room for is refused before it writes the audio, saying what
it takes and what is free, and no file is left half-written. What wants a song folder's `stems/` asks for them now.

With the ears, a guitar riff or a synth line that separating a recording left in its vocals is no longer heard as
singing: a small tagger, CED-Tiny (6.7 MB, which `claudius setup` downloads), hears whether a voice is what sings
there. On 78 songs with timed lyrics, a voice is heard in 9.6% of the time far from any sung line, against 14.7%, and
in as much of the singing as before (88.4% of it, against 88.6%). It adds 1.5 to 3.5 seconds to a song's analysis on
an M1 Max, once: what it heard is kept with the recording.

### Added

- studio: The search fields find genres and sounds by meaning too, as the palette does ([#292](https://github.com/devlato/claudius/pull/292))
- analysis: A song's own sections: where each starts, which repeat, what each is, where a build resolves, and the phrases sung ([#293](https://github.com/devlato/claudius/pull/293))
- remake: A flip's build plays the recording's own build up to where its chorus starts, so its drop lands where the recording's does ([#295](https://github.com/devlato/claudius/pull/295))
- ui: A light look with real contrast: the music on white, clean colours, a grid that shows and a pale LCD ([#297](https://github.com/devlato/claudius/pull/297))
- studio: On a Mac the top bar is the window's title bar, with the window's buttons in it ([#298](https://github.com/devlato/claudius/pull/298))
- ui: A small design system: one primary button, a window's foot, a segmented control and an option card ([#299](https://github.com/devlato/claudius/pull/299))
- sections: Set_section's source sets where a section starts in the takes, to the beat ([#301](https://github.com/devlato/claudius/pull/301))
- takes: Take:&lt;name&gt; names a recording the open song keeps wherever a command takes a recording's path ([#303](https://github.com/devlato/claudius/pull/303))
- sections: Split_section cuts a section in two that play on as it played ([#304](https://github.com/devlato/claudius/pull/304))
- studio: The live mix, first by windows: a fader moved while the song plays is heard in a moment ([#305](https://github.com/devlato/claudius/pull/305))
- ui: Every dialog opens as a window does: a title band with its close button, and the design system's foot ([#314](https://github.com/devlato/claudius/pull/314))
- ui: A choice of one of a few is a segmented control: a section's length and drum pattern, and the drums' variant ([#315](https://github.com/devlato/claudius/pull/315))
- takes: Stems:&lt;part&gt; names a part of the recording claudius heard last wherever a command takes a recording ([#318](https://github.com/devlato/claudius/pull/318))
- studio: The web studio hears the live mix: its player on Web Audio blends each window into the song as it plays ([#320](https://github.com/devlato/claudius/pull/320))
- ui: Play from a phone ends in a window's foot: Done leaves the page served, beside Stop serving the page ([#324](https://github.com/devlato/claudius/pull/324))
- studio: The demo hears the live mix: its engine makes windows of a change to the mix while the song plays, and renders it once the song stops ([#339](https://github.com/devlato/claudius/pull/339))
- site: The radio keeps to the genres chosen, skips on the beat, hands the song on air over as an MP3 and opens it in the studio ([#342](https://github.com/devlato/claudius/pull/342))
- ui: The radio in the app: a station with an engine of its own, each change rendered as audio, skip, save and open in the studio ([#343](https://github.com/devlato/claudius/pull/343))

### Fixed

- takes: Each section keeps its own stretch of a take, so a section added, removed or moved leaves the others playing what they played ([#296](https://github.com/devlato/claudius/pull/296))
- save: A song is saved without each track's stem unless asked for, and a save the disk has no room for is refused ([#300](https://github.com/devlato/claudius/pull/300))
- analysis: A recording's sections are the same the first time it is heard and every time after ([#306](https://github.com/devlato/claudius/pull/306))
- analysis: A riff or a synth line left in the separated vocals is no longer heard as singing ([#307](https://github.com/devlato/claudius/pull/307))
- quick_fix: A take put to the song's tempo keeps its length, and each section the moment of it that it played ([#311](https://github.com/devlato/claudius/pull/311))
- studio: Duplicate is one change, which one undo takes back whole ([#313](https://github.com/devlato/claudius/pull/313))
- audio: The decoded and stretched caches stop filling the disk: short sounds only, under a cap, the least used going first ([#316](https://github.com/devlato/claudius/pull/316))
- studio: A section split in the studio starts its second half's takes where the section had reached them, in bars ([#317](https://github.com/devlato/claudius/pull/317))
- studio: The live mix comes back after a switch of connection and after a window that failed to come ([#319](https://github.com/devlato/claudius/pull/319))
- analysis: The voice tagger is loaded once the ears allow its download, not kept absent for the session ([#321](https://github.com/devlato/claudius/pull/321))
- xtask: Bench compare fails a comparison of nothing, takes a score's direction from its ranks, and reads its paths from the repository's root ([#325](https://github.com/devlato/claudius/pull/325))
- critic: Bench compare compares each metric on the items that measure it, and a stopped critic run resumes with each item once ([#327](https://github.com/devlato/claudius/pull/327))
- ui: The Change the genre window closes from its title band's close button ([#328](https://github.com/devlato/claudius/pull/328))
- studio: The app's open and save dialogs open as sheets beside its frame, so resizing one no longer crashes it ([#329](https://github.com/devlato/claudius/pull/329))
- ui: A section whose drum pattern no lane writes still shows it as chosen ([#330](https://github.com/devlato/claudius/pull/330))
- audio: Each cache is trimmed on its first use in a process, and a long recording decoded before is dropped when read ([#332](https://github.com/devlato/claudius/pull/332))
- ui: A mixer strip stands whole in the dock, its fader the height left over, and the master strip stays at the right ([#333](https://github.com/devlato/claudius/pull/333))
- ui: The Notes tab has the page's margins, and its part, progression and grid are segmented controls ([#334](https://github.com/devlato/claudius/pull/334))
- ui: The Signal flow tab's bar keeps the page's margin in the dock, as every tab does ([#335](https://github.com/devlato/claudius/pull/335))
- ui: In small windows the arrangement's tracks stay above the master's band, and the top bar fits a browser window down to 780 points ([#337](https://github.com/devlato/claudius/pull/337))
- studio: The page keeps a play or pause pressed while a render is on its way, and plays a change's live-mix windows through without a dip ([#338](https://github.com/devlato/claudius/pull/338))
- history: A section given another name is said to be renamed, not taken out with another added ([#340](https://github.com/devlato/claudius/pull/340))
- mcp: A call whose work outlasts 45 s says it is still going, and status gives its answer once it is done ([#341](https://github.com/devlato/claudius/pull/341))

### Documentation

- contributing: Every change to the critic, the analysis or a model is an experiment on real music against the last accepted change, and xtask bench compare judges it ([#308](https://github.com/devlato/claudius/pull/308))
- site: The landing page's pictures of the studio show it as it looks now ([#336](https://github.com/devlato/claudius/pull/336))

## [0.12.1] - 2026-11-17

### Fixed

- palette: The English word list reads on Windows too, whose checkout ends its lines with a carriage return ([#287](https://github.com/devlato/claudius/pull/287))

## [0.12.0] - 2026-11-15

A remake's flip is built on the pieces the Sample window would offer first: the loop of the hook that comes back most,
loops most cleanly and plays most alone, another passage unlike it, and the drums where they play alone. Made again,
it draws them anew among the good ones. `sample_song` samples a recording's phrases as the window offers them, sung
whole, so a held note is never cut: a phrase longer than the bars asked for is refused with how many it takes, rather
than cut on a bar line. With `kinds`, it samples a recording's best drum break, bass line, loop or stab in one go.

### Added

- sampler: A remake's flip and sample_song choose pieces as the Sample window does, and sample_song takes kinds ([#283](https://github.com/devlato/claudius/pull/283))
- palette: Cmd+K answers questions about the song, from the song as it is ([#284](https://github.com/devlato/claudius/pull/284))
- palette: A word typed with a slip is read as the word meant, and the palette says so ([#285](https://github.com/devlato/claudius/pull/285))

### Documentation

- design: 0018 processors and 0019 libraries of sounds and effects ([#42](https://github.com/devlato/claudius/pull/42))

## [0.11.0] - 2026-11-14

**Add a recording** shows what claudius hears in a recording before it asks anything: its length, tempo and key,
whether a voice sings in it, and its sections over its waveform with each phrase its voice sings marked, to click and
hear. The ways it goes in are cards (whole, its sung phrases, a passage, chops, a stab), and where it plays and how
often its phrases come round are plain choices. The phrases to pick come numbered as they are in the recording.

Sampling a recording offers what producers take from records, not only its voice. **Pieces of it** offers loops of
its hook and of another passage, its drum breaks, its bass lines and stabs of its chords, each scored as its kind and
saying why. They come as a varied choice: two different grooves, say, rather than two cuts of one. Each goes in whole
or **on pads**: chopped at its hits onto drum lanes that play it as it was, to play otherwise in the Drums tab or from
a phone. Assistants have the same in `sample_pieces` (`kinds`) and `keep_pieces` (`chopped`).

### Added

- studio: Add a recording shows what claudius hears in a recording first, and offers its ways as cards ([#265](https://github.com/devlato/claudius/pull/265))
- studio: The web studio's page draws the studio's outline and how much of it has arrived while it loads ([#272](https://github.com/devlato/claudius/pull/272))
- sampler: Offer a recording's drum breaks, bass lines and loops beside its sung phrases, each scored as its kind ([#274](https://github.com/devlato/claudius/pull/274))
- studio: Hovering a track's name says what the critic says of it, and a dot says there is something ([#270](https://github.com/devlato/claudius/pull/270))
- studio: Pieces of it offers a recording's drum breaks, bass lines and loops in the Sample window, each saying what it is ([#275](https://github.com/devlato/claudius/pull/275))
- sampler: A varied offer of every kind of piece, more of the kinds producers and the song's genre sample, and another take of other pieces ([#276](https://github.com/devlato/claudius/pull/276))
- studio: An older claudius on the studio's port can be stopped, its song saved to open here, and its port taken ([#277](https://github.com/devlato/claudius/pull/277))
- mcp: A version tool says which claudius an assistant drives and whether a studio follows it ([#278](https://github.com/devlato/claudius/pull/278))
- sampler: Pieces kept chopped onto pads at their onsets, and stabs of a recording's instruments ([#280](https://github.com/devlato/claudius/pull/280))

### Fixed

- app: MacOS asks before claudius opens Downloads, Desktop or Documents, and a file it cannot open says how to set it right ([#279](https://github.com/devlato/claudius/pull/279))

### Documentation

- The Mac app is notarized, so the site and the guides no longer send people to Open Anyway ([#266](https://github.com/devlato/claudius/pull/266))
- Credit the libraries, models, ports, fonts, sounds and papers claudius is built on ([#262](https://github.com/devlato/claudius/pull/262))

## [0.10.0] - 2026-11-13

A song can change its genre: click the genre under its title (or **Variations**, **Change the genre…**), choose
another or two fused, and the same song plays in it. Its form, chords and key, its lead's melody, its recordings and
the notes written on it stay; the genre's drums, bass, parts, sounds and mix play it. Undo brings it back. Assistants
have `change_genre`, and the command line `claudius change-genre`.

If you installed claudius with the install script before and use the app now, the copy in `~/.local/bin` may be the
one your assistant starts, and an assistant connected to it knows only what that version could do. The studio now says
so in a banner and runs beside it: connect the assistant again (**?**, **Connect an assistant**), remove the old copy or
update it, and restart the assistant.

### Added

- sampler: Say how often a sampled phrase comes round, or let the song's genre and sections decide ([#257](https://github.com/devlato/claudius/pull/257))
- mcp: Assistants without the skills read them with guide, and the instructions map what claudius does ([#264](https://github.com/devlato/claudius/pull/264))
- song: Change a song's genre, keeping its form, chords, melody and recordings ([#271](https://github.com/devlato/claudius/pull/271))

### Fixed

- assistants: The studio and assistants no longer drive an older claudius left on the port ([#263](https://github.com/devlato/claudius/pull/263))
- studio: Every control the keyboard reaches has the focus ring, egui's own and every area that takes a click ([#267](https://github.com/devlato/claudius/pull/267))
- analysis: A recording that changes little is heard as sections of 32 bars at most, and none a drop unless it is louder ([#269](https://github.com/devlato/claudius/pull/269))
- studio: The inspector's fields are as tall as what they hold, so a row that wraps no longer runs into the next ([#268](https://github.com/devlato/claudius/pull/268))

## [0.9.0] - 2026-11-13

### Added

- studio: Wear the dark look until you choose another, with its switch beside the score ([#259](https://github.com/devlato/claudius/pull/259))

## [0.8.0] - 2026-11-13

### Added

- sampler: A recording's pieces are its phrases sung whole, never cut inside a word ([#255](https://github.com/devlato/claudius/pull/255))
- remix: A flip made again draws its hook, its other passage and its drums anew among the good ones ([#256](https://github.com/devlato/claudius/pull/256))

### Documentation

- design: 0017 separates with HTDemucs, whose models are MIT; the community RoFormers have no licence ([#254](https://github.com/devlato/claudius/pull/254))

## [0.7.0] - 2026-11-12

What claudius hears in a recording is a window to use rather than a block of text. **See what is in it, as it plays**
(it was **Only say what claudius hears**) shows its tempo, key, feel and loudness; its form, with the chord of each bar
under it and the playhead going through both as it plays; its beat as a step grid; and its bass. Its voice, drums, bass
and the rest play alone, as claudius took them apart, so you hear what it heard in each. **Make a song like it** makes
a new song in any genre on its tempo, key, chords, form and swing, and **Its tempo** and **Its key and chords** give
them to the open song. Assistants get the same with the new `song_like` tool, after `analyze`. `POST /api/analyze`
answers with what was heard as data (`heard`) beside the words, and `GET /api/listened/{id}/{track}` plays the
recording and its parts until claudius analyzes another.

A flip (**Flip it into a song**, `remake` with `flip: true`) keeps much more of the recording. It played its hook and
one other passage, four bars each, round and round, and its voice in a phrase or two of a bar or two. Now each section
plays as many of the recording's bars on end as it has itself (up to 32), of its kind, from where the recording has
the most no section played before, each on its own bars' chords, and its voice sings on in them, never sped up out of
its key. Flipped into deep house, the cookbook's house song plays all 64 of its bars somewhere, where it played 8. The
history says which section plays which bars.

The studio can be worked from the keyboard alone, and with a screen reader. **?** lists every key. New are N (a new
song), R (record a take), 1 to 9 (the tabs), Cmd+O and Cmd+S (open, save) and Cmd+P (the palette, beside Cmd+K).
Tab moves through the controls with an orange ring on the one that has the keyboard, which Space or Enter presses
and whose knob or fader the arrows move; Escape lets go of it, then closes the window opened last. A key now does
exactly what its action in the palette does. The app's window speaks to the system's screen reader (VoiceOver,
Narrator, Orca), each control saying what it is, its name and its state; in a browser, **?** > **Speak what has the
keyboard** has the page say aloud the control Tab moves to.

The app is at home on your computer. Its window's title is the song's. The keyboard's media keys and the system's Now
Playing (Control Center, the Windows media overlay, MPRIS on Linux) play, pause and stop the song, move through its
sections and seek in it, showing its title, genre and length. When Improve, a remake or listening to a recording
finishes while another window is in front, a notification says so and the Dock or the taskbar asks for your
attention; so does an assistant that asks for a take.

You can talk to your assistant from the studio. An assistant connected over MCP listens with the new
`wait_for_message` tool and answers with `send_message`; while it listens, the status bar says so and the **Chat**
window takes what you write, and its answers come in there, each saying which message it answers (with a
notification when the app is in the background). The chat is kept between runs until you clear it. The commands are
`chat_say`, `chat_answer`, `chat_listen` and `clear_chat`, and the state's `chat`.

Or have claudius start an agent for the chat itself: the **Chat** window offers Claude Code, Gemini CLI and Codex,
which claudius runs on your computer and talks to over the Agent Client Protocol, with its own tools and nothing else.
What you write is its prompt, and its answer comes in as it writes it (`POST /api/chat/agent`).

### Added

- studio: See and hear what claudius hears in a recording, and make a song like it ([#244](https://github.com/devlato/claudius/pull/244))
- remix: A flip goes on through the recording, its voice singing in it, rather than round two short pieces ([#245](https://github.com/devlato/claudius/pull/245))
- studio: Work the studio from the keyboard alone, and with a screen reader ([#246](https://github.com/devlato/claudius/pull/246))
- studio: The app's window with the system: its title, the media keys, Now Playing and notifications ([#247](https://github.com/devlato/claudius/pull/247))
- studio: Talk to your assistant from the studio, as it listens over MCP ([#248](https://github.com/devlato/claudius/pull/248))
- studio: Have claudius start Claude Code, Gemini CLI or Codex for the chat, over ACP ([#251](https://github.com/devlato/claudius/pull/251))

### Documentation

- design: 0017 a rebuild that sounds like the recording ([#252](https://github.com/devlato/claudius/pull/252))

## [0.6.0] - 2026-11-11

The examples' studies of famous records are gone. They were named after the records but played melodies of their
own, so they didn't sound like the songs they were named for, and a record's melodies belong to its writers. In their
place are seven famous pieces in the public domain, each played as it was written and named for itself, in the styles
the studies were in:

- Bach's Toccata and Fugue in D minor as rap rock;
- Mozart's Rondo alla Turca as club rap;
- the Moonlight Sonata as dark, minimal hip hop;
- Für Elise as minimal electropop;
- Eine kleine Nachtmusik as synth-pop;
- Grieg's Morning Mood as slow-building electronic pop;
- the Habanera from Carmen as synth-funk rap.

`in_the_end_study`, `in_da_club_study`, `yonkers_study`, `bad_guy_study`, `anti_hero_study`, `chihiro_study` and
`big_poe_study` no longer open. Their replacements are `toccata_and_fugue`, `rondo_alla_turca`, `moonlight_sonata`,
`fur_elise`, `eine_kleine_nachtmusik`, `morning_mood` and `habanera`.

The command palette (Cmd+K) finds actions by what your words mean as well as by their names: "make it sound better"
finds Improve the song, "sing over it" Record a take, "go back" Undo. A small model finds them on your computer, on
any processor and without a graphics card: Model2Vec's potion-base-8M, 8 MB, which claudius downloads from Hugging
Face the first time you type in the palette (the web demo fetches it from the site). Until then, names find
everything. The palette now does more as well: Try variations, Improve the song, Fix what the critic found, Stop what
claudius is doing, Render the tracks, Download the sample packs, Release the song, Connect an assistant and the
Script reference. `GET /api/find?q=` answers with what the palette finds.

A song keeps its history: every change made to it, as a log that only grows, saved with the song (`history.jsonl`).
Opening the folder again brings undo and redo back as they were. Each change says what it did in words ("added the
whistle track (lead), playing the synth whistle"). The new `go_back` command takes the song back to before any change
undo can still reach, undoing it and everything since in one step, and redo brings them back one at a time.
Assistants get the `history` and `go_back` tools for "go back to before we added the whistles". The state lists the
last 200 changes (`history`).

The palette finds what you did, too: "go back to before we added the whistles" offers to take the song back to before
the change that added them, found by what each change did, by name and by meaning, on your computer. Each change is
described in the words people use for it ("faster", "louder", "transposed", "a middle eight").

The palette does what you ask of the song in plain words: "more reverb on the snare", "lets increase overload for
guitar track to 95%", "swap all toms for snares", "cut the guitar from 1:02", "undo the last 5 changes", "mute
everything except the vocals". It shows a button for each reading of your words, saying what it changes from what to
what ("Increase guitar's drive from 20% to 95%"), and nothing changes until you pick one. Undo takes it back in one
step. It reads requests on your computer in a fraction of a millisecond, by their words and by the examples nearest
them in meaning, and it is measured on 330 example requests, phrased in many ways. The new `together` command makes
several edits one change, and `GET /api/find` answers with what the words ask (`proposed`).

Requests the palette cannot make out go to a second small model on your computer: Cactus's Needle 3, which claudius
teaches to read its requests, in Rust (`claudius-tune`), with no Python anywhere. While it reads, about half a second,
the palette says Reading your words…, and what it reads is a button like the others, which says it is the model's
reading when you point at it. When it cannot tell what you ask, it offers nothing. So far it reads a few of the
requests the palette misses ("bring the choir in again"); teaching it on more of the ways people ask comes next. It is
35 MB, downloaded from Hugging Face the first time it is needed, and reads in the app, not yet in the web demo.
`GET /api/find` says when it is still reading (`reading`), and which proposals it read (`by_model`).

You can say what you want to the palette: click the microphone at the end of its field, say "mute the drums" or
"undo the last two changes", and pause. Your words go into the field, read as if you had typed them, and nothing
changes until you pick a button. claudius hears English on your computer with Cactus's Whistle, ported to Rust (17
MB, downloaded the first time you speak), and keeps nothing of what you say. A word heard near one claudius knows is
taken as it ("undu" as undo, "the base" as the bass). The palette also reads times and numbers as they are said, typed
or spoken: "cut the guitar from one minute two seconds", "set the tempo to ninety five". `POST /api/hear` hears a WAV
file of what was said. The microphone is in the app and in the web studio a claudius serves, not in the demo on the
website.

[claudius radio](https://claudius.devlato.com/radio/): a station of songs claudius writes as it plays them, one genre
after another, each mixed into the next as a DJ would. Three songs in four mix in beat for beat, written at exactly the
playing song's tempo (or twice or half of it) and in a key of its notes, coming in on a bar line of its outro with their
bass swapped halfway; a song in another tempo comes in after an echo out or a record stop. It all runs in the page, on
the studio demo's engine.

The studio has a light look as well as its dark one, and follows your computer's appearance unless you pick one:
**?** > **Look** (Dark, Light, As the system is), or "light mode" in the command palette. Text reads at 4.5:1 or more
on every panel of both looks, and so does a label on a filled button or a lit cell (white on the light look's orange);
the dark look's faintest text is a little brighter for it, where it stood on a raised panel.

What you set survives any update, from any version: the studio's settings, the voice a pitch check heard, the answer
about usage statistics and whether to update by itself. Each settings file now says which version of it claudius
wrote, and is read a setting at a time, so one a later claudius changed costs only itself, and one an earlier claudius
does not know is kept when it writes the file. The studio's settings move from RON under eframe's key to JSON under
`settings`; the old ones are read the first time and kept as JSON from then on.

Evolution and the studio's Variations now revise a song's form as a producer would: a verse and hook or a drop played
again, a section left out, a bridge or a lift, a shorter intro or outro, two sections that sound as one set apart, a
build-up of another style or strength. The critic judges the whole song's form, even where evolution renders only a
preview of it, against its genre's own forms and on what listeners have been found to hear of a form: how long it
runs, how soon it gets going, whether its sections can be told apart, and whether its hook comes back. The order of
its sections, which listeners hardly hear, is left alone. Its form issues have targets of their own (`form:short`,
`form:long`, `form:intro`, `form:same`, `form:section`, `form:peaks-` and `form:peaks+`), where a song's length had
`form`; the arc and a section out of its 4-bar phrases keep `form`.

They revise its instruments too: a part its genre writes that the song left out, or a layer a more layered song of its
genre plays (a pad, a counter-melody, an arpeggio, a double, a clap, a shaker, a percussion line), or one that only
colours the song taken out; a stacked sound's layers rebalanced; a drum step programmed as a drum machine's trig (by
chance, rolled where the genre rolls its hats, flammed, laid back, tuned); an effect's setting moved, an insert
effect added or taken off as the track's role takes one, and an equalizer move on the band the critic finds too loud
or too quiet; and a sampled break or phrase re-chopped, in the genres that chop them.

The critic hears how much listeners would enjoy a song and how well it is produced, as Meta's Audiobox Aesthetics
rates them: a model trained on what listeners said of recordings, whose ratings of natural music follow theirs closely
(0.89 for production quality, 0.75 for enjoyment). It is a new part of the score, `aesthetics`, worth as much as the
genre's; a genre whose sound is a dusty or distorted recording is held to its enjoyment alone, and the model's two other
readings are reported, not scored. The ears download its model (133 MB) with their first verdict, or with
`claudius setup`, and score without it until then.

Three rock genres, played on a distorted guitar. `alt_rock` is alternative rock and grunge, loud, quiet, loud: a clean
guitar picking its chords in the verses, two distorted guitars hard left and right in the choruses, a solo in the
last. `pop_punk` drives power chords in eighths over a punk beat, with the skate beat in the last chorus and a guitar
hook. `nu_metal` is rap metal: low power chords chugged off a hip hop groove, a bass locked to the kick, an eerie clean
guitar in the verses and a half-time breakdown. Two comping idioms play their guitars: `palm`, the power chord
palm-muted in eighths, and `chug`, the root palm-muted in sixteenths with the whole chord hit off the beat. The
guitars are FreePats' distorted electric guitar, a new instrument of the `freepats` pack (`freepats:dist_guitar`, CC0),
which grows to 225 MB installed: run `claudius-packs install freepats` again to add it to a pack installed before; the
web demo plays it too. No other genre draws it unless it names it. The critic no longer holds a part of power chords alone to voice leading: a
guitarist moves a power chord as one shape. "rock" and "alternative rock" now find `alt_rock`, where they found
`art_rock`.

Basses go deeper and are no longer the loudest thing in a song. A synth bass with nothing under its note gets a sine sub
under it in the sub octave, below 90 Hz (a rack layer's new `fold: [28, 40]` keeps it there), so it is felt on a
subwoofer and heard on a phone. The mix holds its low end to its genre's: where the bass and the kick together would
fill more of the sub or the low band than the genre's masters do, the louder of the two in that band comes down
(`low_end_db` in the report), so the bass no longer buries a song's sampled phrase or its chords. Trap, the drills,
phonk, rage, hip hop and the genres near them lift their bass 1.5 to 2 dB less than they did. And a song's first verse
or hook no longer drops its bass to thin itself out; it leaves out another part.

A recording's tempo is heard better. Where the tracker took the tempo its onsets repeated at most, near 120 BPM, it
now also asks how well each tempo's grid lies on the onsets, so a syncopated kick or a dotted rhythm no longer makes it
hear a song a third or a quarter off its tempo (a hip hop song at 85 heard at 141, drum and bass at 117), and whether
the kit plays a backbeat at it, so a slow song is less often heard at twice its tempo; it hears from 55 to 200 BPM,
where it heard from 70 to 180. On claudius's own songs the whole mix is heard at its tempo 65 times in 82 where it was
47. A rework halves the recording's tempo when that is nearer the genre's (one bar of the song to two of the
recording's, where the recording holds its chords two bars), as it doubled it: a 170 BPM song reworked as hip hop
plays at 85, no longer at drum and bass's speed.

A remake hears that a recording is louder in some places than in others. A flip's pieces, cut from all over it, are each
brought to its hook's level, so a piece of a quiet verse no longer drops away beside one of the chorus; and a rework
brings the recording's sections halfway to one level, so a quiet verse is not lost under the genre's drums, which keep
one level all through.

The web studio demo plays real instruments: a song there draws on web editions of the sample packs, as the app draws on
the packs (the Salamander piano, a Wurlitzer, strings, brass, flute, harp, mallets and sax from VSCO 2 and VCSL,
guitars, basses, a choir, an acoustic kit, the TR-808 and TR-707; some 70 instruments in 24 MB, each song fetching its
own), where every part played on a synth. A song asks for a Rhodes most of all, and no Rhodes recording may be passed
on freely, so the Wurlitzer plays it there. `claudius-packs web` makes such editions of any installed instrument.

### Added

- evolve: Revise sections and length, judged on the whole song's form ([#218](https://github.com/devlato/claudius/pull/218))
- evolve: Change instruments, drum trigs, effects and sample chops ([#219](https://github.com/devlato/claudius/pull/219))
- ears: Rate how much listeners would enjoy a song and how well it is produced ([#220](https://github.com/devlato/claudius/pull/220))
- web: The studio demo plays real sampled instruments ([#224](https://github.com/devlato/claudius/pull/224))
- genres: Alternative rock, pop punk and nu metal, on a distorted guitar ([#227](https://github.com/devlato/claudius/pull/227))
- site: A radio of songs written as they play, mixed like a DJ set ([#225](https://github.com/devlato/claudius/pull/225))
- studio: Find the palette's actions by what the words mean, on the device ([#230](https://github.com/devlato/claudius/pull/230))
- session: A song keeps its history, a log that only grows, and goes back to before any change ([#232](https://github.com/devlato/claudius/pull/232))
- studio: The palette finds what was done to the song and goes back to before it ([#233](https://github.com/devlato/claudius/pull/233))
- **Breaking:** examples: Famous public-domain pieces played as written, in place of the studies named after copyrighted records ([#234](https://github.com/devlato/claudius/pull/234))
- studio: The palette does what you ask of the song in plain words, once you confirm it ([#235](https://github.com/devlato/claudius/pull/235))
- palette: Read the requests the rules miss with Needle 3, taught in Rust ([#238](https://github.com/devlato/claudius/pull/238))
- settings: Settings any later claudius reads, a field at a time ([#241](https://github.com/devlato/claudius/pull/241))
- palette: Say what to do, heard on the device by Whistle in Rust ([#239](https://github.com/devlato/claudius/pull/239))
- studio: A light look, and the system's, beside the dark one ([#242](https://github.com/devlato/claudius/pull/242))

### Fixed

- mix: Basses go deeper and no louder than their genre's low end ([#221](https://github.com/devlato/claudius/pull/221))
- drums: A song's added percussion line plays a conga, not a cowbell ([#222](https://github.com/devlato/claudius/pull/222))
- analysis: A recording's tempo is heard better, and a rework can play it in half time ([#223](https://github.com/devlato/claudius/pull/223))
- remix: A flip's pieces and a rework's sections play at one loudness ([#226](https://github.com/devlato/claudius/pull/226))
- studio: The web studio may use the microphone, and the app says how to allow one that hears nothing ([#228](https://github.com/devlato/claudius/pull/228))
- critic: A song buried in noise no longer scores high, with the listening models or without them ([#229](https://github.com/devlato/claudius/pull/229))

## [0.5.0] - 2026-11-09

A recording can be rebuilt as a song of its own parts, every note of them yours to change: `claudius remake
--rebuild`, **Rebuild it** in the studio's New song dialog, or `remake` with `rebuild: true` for an assistant. Its
drums are struck as it strikes them, each section on a pattern of its own; its bass and the rest of it are the notes
Spotify's Basic Pitch hears in their stems, on the genre's sounds; its voice stays on a track of its own and the melody
it sings is written out. On the cookbook's house song nearly every kick and hat is right, nine bass notes in ten and
two in three of the rest. Basic Pitch (Apache-2.0) is ported to Rust in earshot, and `claudius setup` downloads its
model (0.2 MB) with the others; until it is there, a rebuild plays the genre's bass and chords on the recording's
chords.

Twelve more genres, sixty-three in all. Festival EDM: big room (which "edm" now names along with electro house, future
bass and trance), progressive house and slap house. The hard styles: hardstyle, hard techno and gabber, their kicks
always synthesized and distorted in their own lanes, with a drummer of their own who rolls the kick into the next
phrase. And the scenes of the last few years: hyperpop, Jersey club (its five-kick bounce, and a drummer whose kick
bursts into triplets), afro house, melodic techno, baile funk on the tamborzão, and breakcore. Each has its forms,
drums, parts, mix and what the ears listen for, and a starting point in the skill.

claudius is now released every day that it has a new feature, a fix or a change of performance, rather than whenever
someone starts a release, so what is fixed on `main` reaches `claudius update`, the studio's own update check,
Homebrew and the install scripts by the next morning in Sydney.

A track can be played by several sounds at once, as a modern bass or lead is built: a clean sub for the weight, a
distorted mid for the growl, a bright top for the edge. `rack()` in a script and `set_layers` for an assistant give a
part, a drum lane or a pattern track's sound up to eight layers, each playing its notes with its own sound, the band of
frequencies it keeps (through crossovers that add up to the whole), its level against the others, its pan, transpose,
duck under the kick and effects; a tremolo or a gate in a layer pulses that band alone. The rack sums them before the
track's own effects, so the track stays one row and one fader. The new `band` effect keeps one band of a sound, which
also splits one sound into bands to treat each on its own in a `parallel` effect's chains.

The ears run on the CPU on a Mac, as they do everywhere else. ONNX Runtime had been putting them on CoreML: every
claudius that listened compiled its models into the temp folder, about 200 files, and one that was killed rather than
quit, as assistants end `claudius mcp`, left them there, from a few megabytes to a few hundred each time. A judgement
now takes two thirds of the time, with the same verdict. What earlier versions left is in `$TMPDIR` as
`onnxruntime-*`: macOS clears it after three days unused, or delete it while claudius is closed.

A sample chopped onto the song's grid keeps time inside each slice too. Each half beat of it used to play whole at the
record's own speed from the song's half beat, so its second sixteenth landed a quarter of a sixteenth or more off the
song's: a break at 93 BPM chopped into lofi at 71 put every other hit 50 ms early against the song's hats. Now each
sixteenth of a slice plays from the song's sixteenth, cut short or followed by a gap as an MPC chops by the hit. The
critic now hears a boom bap song's chopped phrase and break keep its 93.88 BPM exactly.

Tracks are balanced as a mix engineer stages them.
- A track whose sound is more than 6 dB from its role's level goes into its effects 6 dB from it. Before, a pad made
  20 dB hot went into its saturator and compressor that hot, distorted, and was only turned down after. Its effects
  now work on it as they were set to; a sound made near its role's level is unchanged.
- A recording that plays under −45 LUFS, what a stem leaves of what it took out, is raised 12 dB at most, not the
  30 dB that put a near-silent hook's hiss on top of a song.
- A rework's voice sits 2 dB higher, where it is heard over the genre's drums and bass. It was 3.5 dB under the kick.
- A recording kept in memory (a page's file, a test's) is told from another kept under the same name by what it
  holds. Before, a loop warped from one could be reused for the other from the disk cache.

The studio says what it is doing with a recording, and shows what came of it. **Sample its vocals into the song**
and **Take its groove** used to print where each phrase went inside the New song dialog, and nothing else: the
dialog stayed open over the song they had changed, and nothing said whether claudius was still working, waiting for
a click, or had failed.
- While claudius works on a file, the dialog and the busy line at the top say what it is doing: taking it apart into
  its voice, drums, bass and the rest (with how far it has got), listening to it, sampling its voice, taking its
  groove, remaking it.
- When the song has changed, the dialog closes, so that the song shows with its new tracks. The toast says what came
  of it in a line ("sampled 2 phrases of song.mp3 into the song: vox3, vox4"), and the render starts on the busy line.
- The whole answer stays in the dialog and the Log.
- A sample's answer (and its undo) now starts with that line.
- **Analyze** hears a recording with its stems apart, as a remake does.

The critic hears whether a song's recordings keep its time. A remake whose recording played a few percent off the
song's tempo, its drums flamming against the genre's, could score 90 or more: nothing it measured, and nothing CLAP
hears, notices time. Now each track that plays a recording (a remake's `original`, its hook, passages and break, a
loop, a take) has its onsets measured where the renderer makes it: how tightly they gather on the song's sixteenths,
on those of the tempo near it they keep best, and how far they wander. A recording keeping a tempo of its own, or
wandering more than 40 ms off the beat, is an issue naming the track (`time:<track>`), and the verdict keeps at most
35 % of its total. A remake declared 0.7 % off its recording's tempo now scores 32 where it scored 91. Voices are not
judged: their syllables keep no grid, and they keep the time of the rest of their recording. The verdict's new `time`
score and the measures `time_<track>_on_grid`, `_own`, `_own_bpm` and `_drift_ms` show it.

A remake plays a recording's voice on tracks of its own, and no longer turns a singer into a chipmunk.
- A rework plays its voice all through on a track of its own, `vocals`, mixed as a voice, beside the rest of it on
  `original`, so that the voice can be turned up, treated or muted on its own.
- A flip builds on its hook without its voice, and the voice comes in on its own tracks, `vox1`, `vox2` and so on.
- A hook that keeps its voice (without the ears, or when the voice is most of it) plays in its own key, stretched or
  at its own tempo. It used to be sped up as much as five semitones to meet the genre's tempo, its singer's voice
  with it. Chipmunk soul, whose sound that is, still speeds it up (`speeds_voices` in a genre's profile).
- Every track with the `vocal` role (a sampled phrase, a take) is stretched rather than resampled, and moved to the
  song's key with its formants kept where they were, so that a voice three semitones down still sounds like the same
  singer.

A recording is taken apart into its vocals, its drums, its bass and the rest before a remake or the auto-sampler uses
it, with Deezer's Spleeter (its four nets, MIT, about 160 MB, downloaded with the ears' models by `claudius setup` or
the first time they are needed; separating a four-minute song takes about 8 s, and the stems of the last three
recordings are kept). Until now "without its drums" meant without what strikes, by harmonic-percussive filtering, which
left the rest of the recording's sound in the "vocal" and a smear of its drums in everything, playing against the
genre's.
- A sampled vocal is the voice, on its own, in stereo.
- A rework plays the recording's voice and the rest without its drums or its bass, under the genre's.
- A flip's hook is everything but the drums, and its break the drums alone.
- The analysis hears the beats and drum habits in the drums, the chords without the voice's melody over them, and
  where the voice and the kit come and go.

A recording with no kit, which used to be read as a kick on every sixteenth, now has no drum habits. Without the ears
(Intel Macs, Windows) a recording is heard in its mix as before. `claudius doctor` says whether the nets are there.

A recording of a band keeps time with the song made from it. Its tempo used to be read as one, a grid fitted to the
whole recording, and a band that speeds up and slows down drifts off any one tempo: a phrase cut from late in the song
started half a beat or more off its bar, and a rework's recording drifted against the genre's drums. Now claudius
follows the beats the band plays when they drift off the grid, cuts every piece (a sampled vocal, a remix's hook, its
break, a rework's whole recording, a chop) on the bars as they were played, and stretches each of its bars to one
length, so that the piece keeps one tempo and lands on the song's grid. The chords, the drum habits and the sections
it hears in a recording are measured over those bars too. The grid of a recording that keeps one tempo is finer than
it was: its tempo is fitted to all its beats rather than the median gap between two, which was a whole number of 5 ms
frames and could leave the grid a tenth of a beat off by the end of a song.

Leads are written the way each genre's are, in 20 idioms, instead of one random motif for every genre:
- G-funk's portamento whine and trap's dark bells;
- drill's piano bouncing in triplets and afrobeats' flute;
- reggaeton's hook on the tresillo;
- synthwave's octave leaps and trance's gated riff;
- house's organ riff and disco's octaves;
- horn riffs and reggae's lazy horn lines;
- the synth riff of grime and rage, and garage's chopped vocal;
- lo-fi's sevenths, R&B's runs down the scale and a rock lead;
- ambient's long notes, techno's hypnotic stab, phonk's cowbell and the 90s' dark piano riff.

They follow the chords and end their phrases on a turn. The genres' leads play them (`part("lead", #{ style:
"trap_bells" })` in a script); `motif` is still there.

Drums end their phrases the way each genre's drummers do, instead of the same snare roll in every genre. Twenty
drummers play turns at the end of four bars and fills at the end of eight and of a section, the same across the
lanes:
- boom bap's kick pickups and kick and snare trading eighths;
- trap's hat rolls in thirty-seconds, triplet snares and a beat dropped out for the tag;
- drill's skipping triplet hats;
- house's clap rolls and the kick left out;
- trance's snare roll through the bar;
- drum and bass's snare rushes and break edits;
- reggae's rim into the next bar and its triplet roll into the drop;
- reggaeton's timbal;
- afrobeats' conga runs;
- funk's ghost notes and four on the snare;
- rock's and synthwave's toms down the kit.

A fill goes on the nearest lane the kit has, a snare fill on the clap or a tom run pitched on the snare, and it fills up
to the beat of silence before the next section. Drums generated from another genre bring its drummer. Trap, cloud
rap, emo rap, phonk, plugg, rage, Chicago drill and alt R&B now fill in their verses and hooks.

A track can be written the way any genre plays it, into the song as it is: **+ Track**, **In a style**, then what
(drums, percussion, bass, chords, keys, pad, strings, lead or arp) and the genre. A part is written as that genre's own
part of the role is, in its idiom, on a sound from its palette, in its register and with its mix, as a new track or in
place of one of the song's parts; drums write the genre's lanes from its templates and kits in place of the song's
lanes of their names, and percussion adds its shakers and rims beside them. A row's menu has **Another take**, a lane's
written again as the genre it came from plays it, and **Vary it**, the same take with other details (a part keeps its
rhythm, a drum lane its strong hits), and the Parts tab **Vary**. A lane remembers that genre in the script as
`lane("kick", #{ genre: "reggaeton" })`. Assistants have `generate_track` and `vary_track`, and the API the commands of
those names.

Chord parts comp the way each genre's players do, in 18 idioms written in chords: house's stabbed piano, gospel and
neo-soul's pushes and slips into the changes, lo-fi's lazy jazz chords, trap's held keys with the top voice picked
out, reggae's skank and organ bubble, funk's chicken scratch, a strummed guitar, highlife's picking, a ballad's
arpeggio, and for strings and horns a held legato, a driving ostinato, pizzicato, disco's stabs and runs, tremolo and
horn stabs. The genres' keys, guitar, string and horn parts play these, and a strings track generated in a genre plays
as its family's arrangers write them.

Bass lines are played the way each genre's bassists play them, in 29 idioms written bar by bar as those players
would: reggae's one drop, which leaves the one empty and plays around the drop on three; funk's slap, its dead notes
between octaves popped on the offbeats; disco's octaves walking up into the next chord; UK garage's skipping line;
reggaeton's dembow on the tresillo; afrobeats' pushes; amapiano's log drum; a jazz walk with chromatic approaches and
enclosures; neo-soul's ghosts and slides; G-funk's Moog; boom bap's held roots and pickups; drum and bass's two-step;
and more, with 808s that glide up into a trap hook's phrase ends (`glide`) or slide from note to note as drill's do
(`drill`). A line plays in phrases that end on a turnaround, and varies its details from bar to bar (a dead note, an
octave, an approach into the next chord, a note pushed ahead of the bar), instead of one bar over and over. The
genres' bass parts play these now (`part("bass", #{ style: "one_drop" })` in a script), and a new seed is another take.

A sound you do not like is a click from another. Hover a part's or a drum lane's name in the arrangement (or a lane's
in Steps, or a part's sound in Parts) and click the swap button: the track plays the next sound that fits it, its
genre's own first, then what the genre draws for that role, then further afield, never one another part plays; a
drum lane goes through the installed kits and its synthesized voice. Right-click the row for every sound it could
play. **Sounds**, after Mutate, swaps the whole song's at once: every part's sound and the drums' kit, or just one of
the two. The notes, patterns and mix stay, and Undo swaps back. Assistants swap with the new `swap_sound` tool, and
the API's `swap_sound` command; a track's view lists its `swaps`, the one it is `playing` and its `next_swap`, and
the song's lists the `kits`.

FLAC files come out smaller and in a fraction of the time: claudius encodes them frame by frame, each frame in the
smaller of the encoder's two ways of choosing predictors, and a frame both misjudge (4,096 samples, half silence and
half noise, came to 1.3 GB either way) holds its samples verbatim instead of being written out first. A three-minute
song's FLAC took 6 seconds and 12.7 GB of memory and came out as large as its samples; it now takes under a second
and 82 % of them. Keeping a recording as a take no longer takes gigabytes, or stops claudius on Windows.

A melody of single notes gets chords under it: **Add chords under it**, in a part's menu in the arrangement (or
`harmonize` for an assistant, or `part("lead_chords", #{ role: "keys", harmonizes: "lead" })` in a script), adds a part
that plays chords fitting the melody's notes and the song's own chords. The song's chord stays where the melody's
notes are its chord tones or pleasant extensions (a 9th, a 6th, a 7th); over a held note that clashes with it, the
key's chord that holds the note takes its place, as a player would reharmonize it. A chord on each note (`block`, on
the melody's own sound, voiced under it with smooth voice leading) makes the melody itself sound in chords; a pad,
stabs or offbeats play the chords in a chord part's rhythm. The chords follow the melody through edits, mutations and
a new seed, and play only where it does. Removing a part now also lets the parts that doubled or harmonized it play
their own, so the song's script still runs.

The studio looks sharper and quieter: its text is set in Inter instead of egui's default font, its buttons' icons
are Lucide's, one line weight throughout, instead of shapes drawn by hand, and its controls are filled, rounded and
outlined only under the pointer, with a slim slider handle. The status bar's keys and the arrangement's legend of
section kinds no longer run over what is beside them in a narrow window.

claudius keeps count of how fast it runs: each render, each listening of the ears and each recording decoded, the
seconds of audio and the seconds they took. `claudius serve` answers `GET /api/metrics` with the totals in Prometheus'
text format, for a scraper or a look. The usage statistics, for those who turned them on, now also send each kind's
speed (seconds of audio a second, to two figures) at most once a day, so that a release that renders slower shows; the
events have a `value` for it (`"v": 2`), and older versions' events still count.

The phone's turntable plays records a DJ would reach for: the song's samples (the phrase it was built on, a flip, a
take), its voices, its parts, a sampled break, or the whole mix, never a lone kick or clap. With the motor on, the
record spins in time with the song, and a pitch fader moves it up to 16 % either way, with a button back to time. A
finger holds it as a DJ's does: resting, it drags the record slower the harder it presses (read from how large the
fingertip's touch is, since a phone measures no force) and stops it under a firm press; moving, it grabs it to scratch
or spin it by hand; and let go mid-swipe, the record runs on faster, or spins back, until the slipmat brings it back.
The motor brings the platter up to speed and the brake stops it in a third of a second, as a DJ's turntable does.
It also puts on samples from the library: the phrases, vocal chops and breaks gathered for the song's genre, and Apple
Loops and your own loops of its kinds, each spinning at the speed that plays it in time with the song, and a scratch
on one credits it in the song's `credits.txt`. **● mic** records a record off the phone's microphone, up to 8 seconds,
where the browser lets the page use one (the demo's page, or the page opened on the computer running claudius); a
scratch on it is a take like any other (`add_scratch` has a `recording`).

Songs play with a feel. `humanize` no longer jitters each hit on its own by a few milliseconds, too little to hear:
each hit now drifts with the ones around it, behind the beat for a while and ahead for a while, as a player's does
(a 1/f drift, which listeners prefer in Hennig et al.'s study), by about 15 ms at 1, the kick less and the hats
more. The drum lanes share part of the drift, as one drummer's limbs. A lane or a part can also play every hit
behind or ahead of the beat on purpose (`lane("snare", #{ late: 25 })`, `part("bass", #{ late: 15 })`,
`set_lane`'s and `set_part`'s `late_ms`, a **feel** slider in the sequencer's lane settings), as an MPC's shift
timing moves a pad: J Dilla's snare late and kick early. The genres that play that way do it from the start: a
neo-soul snare 18 to 38 ms behind and its bass 12 to 30, a boom bap or lo-fi backbeat laid back, reggae's rim and
bass behind, a funk drummer's hats pushed. Songs made before sound a little looser than they did.

Hip hop sounds like hip hop rather than a lounge: no more vibraphone leads, organ, pizzicato, choir or soul-jazz
vamps, but dark minor loops of a few chords on a piano or a Rhodes, strings under them now and then, a ticking hat,
and a distorted 808 or sub. And a song sounds of the 80s only where its genre does: the FM tine piano, leads, basses
and mallets, the square and pulse-width leads and pads, the string machine and the chip are drawn only in a genre
whose palette is `retro` (synthwave) or whose parts name them (grime's square lead, UK garage's FM bass), and so are
an installed FM piano, CP-80 or Pianet and General MIDI's synth patches, the cheap polyphony of an old sound card;
General MIDI's other sounds play only where nothing else of their kind is installed. Alternative hip hop, neo-soul
and R&B play Rhodes and Wurlitzers, pianos, real strings and warm or vocal synths instead of a DX7 piano, an FM lead
standing in for a flute and a string machine.

Genres can be searched, and are grouped by family. The New song dialog has a search box above the genres, which it
lists under their families (hip hop, house, bass music ...) until one types: then it shows those that answer, best
first. A search finds a genre by its name, by the other names, eras, scenes and artists it goes by (`aliases`: "90s
hip hop", "golden age", "west coast", "r&b"), by its family and by its sound ("dusty"). So does `claudius genres
WORDS`, `GET /api/genres?q=WORDS` and the MCP tool `find_genre`; `catalog` lists the genres by family with their
other names, and `new_song` and `remake` take another name that is no other genre's ("90s hip hop" is boom bap). A
genre file of your own can say its `family` and `aliases` too.

Fourteen more genres, most of them the hip hop and R&B people asked for by name: G-funk (the West Coast's Minimoog
bass and the whine of a new synth lead that glides a long way, `glide_lead`), gangsta rap (the 90s' hardcore dark
piano and string loops on dusty breaks), jazz rap (the Native Tongues' jazz records, upright bass and horns), chipmunk
soul (the 2000s' soul records sped up until the voices rise), crunk, cloud rap, emo rap (built on a guitar loop),
rage, plugg, NY drill, Chicago drill, 90s R&B (hip hop soul and slow jams on the DX7 piano), new jack swing and
alternative R&B. Each is searched by what it is called (`west coast`, `90s r&b`, `pbr&b`, `sped up soul` ...).
`drill` now finds all three drills rather than naming UK drill.

**Remake** keeps the song recognizable: it reworks the recording rather than building a new song on its hook. All of
it plays through, from its first downbeat to its end, at its own speed and pitch, its voice, chords and melodies as
they are, without its drums and with its low end cut; the song is its own sections bar for bar, on its chords bar by
bar and in its swing; and the genre plays under it, its drums, its bass on those chords' roots in place of the
recording's, its break and textures and its treatment of a sampled phrase, its mix. It plays at the recording's tempo, or
double it, so that nothing is stretched. The remix it made before, a new song of the genre on the
recording's hook, a passage of its verses, its drums, a flip of it and its sung phrases, is **Flip into** in the New
song dialog, and `flip: true` in `remake` (`--flip`, `?flip=true`).

The online demo listens to the recordings you choose, as claudius does, instead of making up what it hears: **Analyze**
analyzes the file, **Remake** reworks it and **Flip into** flips it, **Sample its vocals into the song** samples them
(it said "the demo samples no recordings: start `claudius serve` to sample one"), and **Take its groove** takes it
(it said "the demo hears no grooves"). It all runs in the page, and what a song keeps of a recording goes in the
project you save.

Your own recordings go into a song from the studio: drop a song or a sound anywhere on it, or press the new **+**
after the record button and choose one, and **Add a recording** adds it whole as a track from the section you pick,
or samples its vocals into the song. A take's menu in the arrangement has **Trim...**, which keeps part of its
recording, from a start to an end, so a whole song added as a track starts later in itself or stops sooner; effects go
on it in the mixer as on any track. Undo brings a trimmed take back whole. Assistants trim takes with the new
`trim_take` tool (and command), and the state gives each take's length (`seconds`). It works the same in the online
demo.

The same window searches the free online libraries (CC0, public domain and CC BY): type a few words, press ▶ to hear
a recording, and **Use it** to add it whole as a track or sample its vocals; the song credits it. Wherever a command
takes a recording's path (`add_take`, `sample_song`, `analyze`, `remake`), `library:<id>` names one a search found,
which claudius downloads; assistants search with the new `search_recordings` tool, and the HTTP API has
`/api/library/search` and `/api/library/audio`. A take added from a downloaded recording, and each phrase sampled from
one, now credits it too, as a song that plays the file did.

**Sample it...**, in the same window, opens the new **Sample** window: up to four pieces the auto-sampler found in the
recording, each to hear as it was cut and through a treatment side by side (dusty tape, an echo into a hall, lo-fi
crushing, a phaser, a telephone's band, a stutter, a reversed tail). Keep each as it was or treated, or leave it, and
**Regenerate** draws another take: other phrases, other lengths, other treatments. Assistants have `sample_pieces`,
`redraw_pieces` and `keep_pieces`; the HTTP API has `POST /api/sample/pieces` and `GET /api/pieces/FILE`, and the
state the `pieces`. It works in the online demo too.

The demo records takes too: the record button, which only the app and a claudius' own page had, records a voice or
an instrument over the song in the browser, and the take joins the song and the project you save. A take's menu in
the arrangement works there as in claudius: **How is it sung?** hears how it is sung, **Turn it into drums** turns a
played or beatboxed beat into the drum lanes, and **Turn the melody into notes** plays what was sung as a part, which
the demo turned down before (it said "the demo hears no singing" and "the demo hears no drums"). **Tune it** tunes a
take there too, and **Check my pitch** hears the phrases you sing back (it said "the demo hears no singing: start
`claudius serve` for a pitch check"); the voice it hears tunes your takes from then on, as in claudius, for as long as
the page is open.

### Added

- telemetry: Count how fast claudius renders, listens and decodes ([#144](https://github.com/devlato/claudius/pull/144))
- phone: Spin the song's records in time on the turntable, and brake, scratch or fling them with a finger ([#145](https://github.com/devlato/claudius/pull/145))
- phone: Put a sample from the library on the turntable, spinning in time with the song ([#147](https://github.com/devlato/claudius/pull/147))
- phone: Record a record off the microphone, and scratch it into a take ([#148](https://github.com/devlato/claudius/pull/148))
- render: Play with a feel: a player's 1/f drift, and lanes and parts behind or ahead of the beat ([#149](https://github.com/devlato/claudius/pull/149))
- genres: Hip hop that sounds like hip hop, and the 80s sounds only in the genres of that era ([#150](https://github.com/devlato/claudius/pull/150))
- genres: Search the genres by name, other names, era, scene and sound, grouped by family ([#151](https://github.com/devlato/claudius/pull/151))
- genres: Fourteen hip hop and r&b genres, from g-funk and jazz rap to rage, plugg, drill and 90s r&b ([#153](https://github.com/devlato/claudius/pull/153))
- remake: Rework a recording so it stays the song it is, with the genre under it; the old remix is the flip ([#152](https://github.com/devlato/claudius/pull/152))
- demo: The demo listens to the recordings you choose: analyze, rework, flip, sample their vocals, take their groove ([#154](https://github.com/devlato/claudius/pull/154))
- demo: Record takes in the online demo, and hear and transcribe them there ([#156](https://github.com/devlato/claudius/pull/156))
- demo: Pitch checks and tuning in the online demo ([#157](https://github.com/devlato/claudius/pull/157))
- studio: Add a recording of your own whole as a track, and trim takes ([#158](https://github.com/devlato/claudius/pull/158))
- studio: Search the free libraries for a recording, hear it and add it ([#159](https://github.com/devlato/claudius/pull/159))
- studio: The Sample window offers the auto-sampler's pieces, raw and treated, to hear, regenerate and keep ([#160](https://github.com/devlato/claudius/pull/160))
- studio: A sharper, quieter look: Inter for text, Lucide's icons, filled controls ([#161](https://github.com/devlato/claudius/pull/161))
- theory: Chords under a melody: harmonize a part with chords that fit its notes and the song's ([#162](https://github.com/devlato/claudius/pull/162))
- studio: Swap a track's sound for the next that fits, or the whole song's at once ([#164](https://github.com/devlato/claudius/pull/164))
- theory: Bass lines played the way each genre's bassists play them, in idioms with phrases and turnarounds ([#165](https://github.com/devlato/claudius/pull/165))
- studio: Write a track the way any genre plays it, as a new track or in place of one, and vary it ([#166](https://github.com/devlato/claudius/pull/166))
- theory: Chord parts comp the way each genre's players do ([#167](https://github.com/devlato/claudius/pull/167))
- theory: Drums end their phrases the way each genre's drummers do ([#168](https://github.com/devlato/claudius/pull/168))
- theory: Leads written the way each genre's are, in 20 idioms that follow the chords ([#169](https://github.com/devlato/claudius/pull/169))
- remake: Separate a recording's vocals, drums, bass and the rest with Spleeter, and hear and sample them apart ([#171](https://github.com/devlato/claudius/pull/171))
- studio: A toolbar in plain words, with menus and the render's state at its right end ([#179](https://github.com/devlato/claudius/pull/179))
- studio: An arrangement, a section and a verdict easier to read ([#180](https://github.com/devlato/claudius/pull/180))
- studio: A New song dialog in two halves, from a genre or from a recording ([#182](https://github.com/devlato/claudius/pull/182))
- mcp: Every studio command checked and named for assistants, and install_packs ([#181](https://github.com/devlato/claudius/pull/181))
- mcp: Make_song from a person's words, and the song in plain words for them ([#185](https://github.com/devlato/claudius/pull/185))
- Example songs in the style of each decade's hits, to open from the studio, an assistant or the command line ([#186](https://github.com/devlato/claudius/pull/186))
- Eighteen more example songs, from boom bap to amapiano, and three classics remade ([#187](https://github.com/devlato/claudius/pull/187))
- studio: + Track adds a recording: a file, a search of the free libraries, or a take recorded ([#191](https://github.com/devlato/claudius/pull/191))
- studio: A (?) beside every setting that is not plain, in plain words, with a link to the docs ([#193](https://github.com/devlato/claudius/pull/193))
- engine: Layered sounds: a track played by several sounds at once, each in its band ([#190](https://github.com/devlato/claudius/pull/190))
- examples: Three songs built of layered sounds ([#195](https://github.com/devlato/claudius/pull/195))
- sampler: Four ways to sample a recording: its phrases, a passage, chops or a stab ([#196](https://github.com/devlato/claudius/pull/196))
- studio: A click selects a cell of the arrangement, and a track inspector shows the track ([#192](https://github.com/devlato/claudius/pull/192))
- studio: The signal flow opens large, in the arrangement's place ([#194](https://github.com/devlato/claudius/pull/194))
- studio: A command palette, and menus grouped under what they act on ([#198](https://github.com/devlato/claudius/pull/198))
- studio: The track card explains its settings and shows a layered sound's layers ([#199](https://github.com/devlato/claudius/pull/199))
- critic: Quick fixes for what one change fixes, at a click ([#200](https://github.com/devlato/claudius/pull/200))
- form: A build-up's style and how hard it builds ([#201](https://github.com/devlato/claudius/pull/201))
- studio: The script says what its numbers set, and Alt+arrows turn a number ([#203](https://github.com/devlato/claudius/pull/203))
- genres: Bass-heavy genres stack their bass for headphones and subwoofers ([#204](https://github.com/devlato/claudius/pull/204))
- examples: Studies of seven famous songs, from In the End to bad guy ([#205](https://github.com/devlato/claudius/pull/205))
- demo: The demo opens the projects it saved ([#202](https://github.com/devlato/claudius/pull/202))
- studio: Say in words what the studio's names and numbers are ([#207](https://github.com/devlato/claudius/pull/207))
- genres: Twelve more genres, from big room and hardstyle to hyperpop, Jersey club and afro house ([#211](https://github.com/devlato/claudius/pull/211))
- earshot: Hear the notes one instrument plays, chords and all, with Spotify's Basic Pitch ([#213](https://github.com/devlato/claudius/pull/213))
- remake: Rebuild a recording as a song of its own parts, every note of it editable ([#216](https://github.com/devlato/claudius/pull/216))

### Fixed

- takes: Credit what a scratch's record was cut from, even once the song no longer plays it ([#146](https://github.com/devlato/claudius/pull/146))
- studio: The New song dialog says what Remake and Flip into do ([#155](https://github.com/devlato/claudius/pull/155))
- encode: Encode FLAC frame by frame, a frame the encoder misjudges kept verbatim instead of written out in gigabytes ([#163](https://github.com/devlato/claudius/pull/163))
- analysis: Follow a band's beats when they drift off one tempo, and cut pieces on its bars ([#170](https://github.com/devlato/claudius/pull/170))
- remake: A recording's voice on tracks of its own, its pieces from where it plays, and no chipmunk vocals ([#172](https://github.com/devlato/claudius/pull/172))
- judge: A recording out of the song's time is named and cuts the verdict ([#173](https://github.com/devlato/claudius/pull/173))
- studio: Say what is being done with a recording, and show what came of it ([#174](https://github.com/devlato/claudius/pull/174))
- mix: Stage each track's gain into its effects, and leave what a stem left out quiet ([#175](https://github.com/devlato/claudius/pull/175))
- sampling: A loop chopped onto the song's grid keeps it inside each slice too ([#176](https://github.com/devlato/claudius/pull/176))
- studio: An Instruments row that fits, with its density as a percent ([#183](https://github.com/devlato/claudius/pull/183))
- ears: Run the models on the CPU, so they stop leaving CoreML copies in the temp folder ([#188](https://github.com/devlato/claudius/pull/188))
- studio: The Sample window plays its pieces, and says how to put them in the song ([#189](https://github.com/devlato/claudius/pull/189))
- studio: Rows wrap instead of overlapping in narrow windows, and the dock keeps its height ([#206](https://github.com/devlato/claudius/pull/206))
- deps: Update rusqlite to 0.41 and rmcp to 3.9 for RUSTSEC-2026-0457, 0459, 0461 and 0462 ([#209](https://github.com/devlato/claudius/pull/209))
- studio: Rows never widen the panel that holds them, so the Sounds tab keeps room for its sounds ([#208](https://github.com/devlato/claudius/pull/208))
- analysis: A clap struck with the kick is heard, and an open hat is no snare ([#215](https://github.com/devlato/claudius/pull/215))
- analysis: A steady track whose beats slip onto its offbeats keeps its grid and its first bar ([#214](https://github.com/devlato/claudius/pull/214))

## [0.4.0] - 2026-11-06

The phone plays the song in the studio as well as following it: **▶** plays it and **■** stops it, so a take needs no
trip to the computer. With the song stopped, ● starts it a bar before the section it is at, and the take starts with
that section.

**Remake** remixes a recording in the genre you pick, rather than writing a new song only on its skeleton. The new
song is built on the recording's own sound. Its hook without its drums plays in the hooks, and the song takes its key
and chords. Another passage of it plays in the other sections, and its drums are the break where the genre plays one.
A flip of it, half beats cut from all over it on the hook's chords, plays in the intro and the outro, and its sung
phrases come in where they agree with the chords. The genre plays it at the recording's own tempo, or at a multiple of
it as a sampler would. `sampled: false` (`--skeleton` on the command line) remakes the skeleton only, as before.

A new genre, `alt_hip_hop`: alternative hip hop in the vein of Tyler, the Creator's records, layered as its producers
layer it. It has lush ninth and eleventh chords (a new progression style, `lush_soul`, with its minor iv borrowed and
chromatic mediants) on a Rhodes stacked on warm synths, strings and a flute; a distorted 808 with a fuzzy synth bass
an octave over it; a swung kit with a clap on the snare; soul records chopped under it; and a beat switch into half
time before the last hooks. Its songs are layered at complexity 0.8 unless asked otherwise.

A new song can be as layered as you like: **Layers** in the New song dialog, `--complexity` on the command line and
`complexity` in `new_song` and `song()`, from 0 to 1. At 0.5 a song is its genre as written; toward 1 its harmony and
lead are doubled on second instruments (an octave up, or in unison on another sound), its bass an octave up through a
high-pass, and a counter-melody, an arpeggio over the hooks, a pad, a clap on the snare, a shaker and a percussion line
come in where the song lifts, with more of the samples a sampled genre colours its songs with and the drums a break
stands in for played over it. Toward 0 it is thinned to its core. A double is a part that plays another part's notes
(`doubles` and `octave` in `part()`), so it follows that part through edits and mutations.

A sample doesn't always play slowed down or sped up to the song's tempo. A phrase can also be chopped onto the song's
grid at its own pitch, at two thirds, three quarters, four thirds or three halves of its tempo, as an MPC chops a
record: each half beat plays from the song's half beat, so its bars and chords line up. A 120 BPM record plays at its
own pitch in a boom bap song at 90. The song's seed picks among the ways that suit the record and the genre: chopping
suits a record with a clear pulse in a genre that chops, and house still speeds its records up. A break off the song's
tempo is chopped onto the grid too, rather than stretched, so its hits stay crisp. In the web demo, where nothing
stretches, a phrase no speed fits now plays chopped instead of being left out.

On a phone playing along, a quick second tap plays again instead of zooming the page in, wherever it lands, and two
fingers apart are two fingers rather than a pinch. The pads and the keys are drawn on a canvas, where every finger is
its own, so several play at once and a finger slid along the keys glides from key to key.

A scratch sounds like a turntable's, on the phone and in the take it makes. The platter follows the finger as a
platter follows a hand, its speed changing smoothly through each turn back, where it jumped every few milliseconds. A
record moved fast whistles no highs folded back: the needle reads it from a copy whose highs are taken out as far as
its speed needs. The crossfader opens within a hair of its travel, as a scratch DJ's does. The record waits at its
first sound, which a sticker marks, and the deck takes a voice, a sample, a lead or a stab when the song has one. Let
go, the record comes up to speed (or to rest) in a fraction of a second, as a real one does.

The [studio demo](https://claudius.devlato.com/studio/?mock) mutates and evolves songs, as claudius does. Its engine
judges the variations one after another in the page, without the ears, and keeps the best when it beats the song;
**Stop** keeps the best judged so far.

The [studio demo](https://claudius.devlato.com/studio/?mock)'s download button hands over the song as FLAC,
lossless at about half the size of the WAV it gave before. Its export menu offers WAV, AIFF, FLAC, MP3 and Opus,
which the demo's engine writes in its Web Worker, so the page doesn't stop while a song encodes.

A song begun in the demo can be carried on in claudius. The export menu's **claudius project (.zip)** holds the
song, every sample it plays (cut from the free libraries' recordings, in lossless FLAC) and, beside each, the
recording it came from: its page, who made it and its licence, with their credits in `credits.txt`. **Open** the zip
in the studio, or `open` it from an assistant, and claudius unpacks it into a song folder of its own under
`~/Music/claudius` and opens it there, samples and all. The `blueprint.json` of the folder Safari unpacks the zip
into opens the same way.

Some genres sample a bass note, as their records do: funk a slap bass, reggae a dub bass, phonk a distorted 808,
boom bap, lo-fi and trip-hop an upright's pluck, and the disco, soul and hip hop genres a bass guitar, a fretless or
an 808 now and then. The song's bass keeps its notes and plays them on the note, as a sampler would. A note is cut
from its attack, at the pitch it sounds at: an 808's C1 is found, and so is a low note whose fundamental is weaker
than its octave. A kick, a drum loop, a whole song or a note out of a full mix isn't kept.

The mix balances each track on how loud its hits are. It measured a track over 3-second windows, which hear a clap on
two and four with the silence between its hits, so the sparse tracks played louder than their levels said: snares and
claps by about 4 dB, crashes by 3, impacts by 5 and reverse crashes by 7, an impact as loud as the kick. Measured over
the 0.4-second windows that hear each hit, every track now plays within about a dB of its level, and the snares, claps
and transitions no longer crowd the bass and the chords.

The critic hears each track against the others. It judged the mix by meters on the master alone, so a song with its
chords 9 dB too loud could still score in the high 80s. Now a track more than 3 dB from the level its genre makes it
at is named and costs the mix (`chords is 9.0 dB louder than the chords level`, target `level:chords+`), and evolution turns it
back. A part playing a sound its genre has no place for costs the song (`sound:<part>`). The critic is held to this
by tests that break a song it passes, one fault at a time.

Eight new genres, thirty-six in all:
- **hip hop:** modern, between boom bap and trap.
- **R&B:** lush ninths on Rhodes over an 808, with rolling hats and snaps.
- **funk:** on the one, with ghost-note snares, clavinet, rhythm guitar and horns.
- **tech house:** a rolling offbeat bass under looping percussion.
- **ambient:** pads, drones and field recordings that swell and fade.
- **grime:** jagged 140 BPM drums with square-wave bass and eski synths.
- **phonk:** a distorted 808, with a new `cowbell_lead` preset playing the melody the way an 808's cowbell does.
- **reggae:** the one drop, with a skank on the offbeats and dub's echo.

Each digs for its own kinds of record when it samples.

A song of any genre can be built on samples from free libraries, as records built on samples are: a phrase the song
takes its key, tempo and chords from, a drum break, a texture. Each genre digs for its own kinds of record (house for
disco, gospel and philly soul, trap for orchestral strings, choirs and flutes, afrobeats for highlife guitar), tried in
an order each song's seed picks, or for words of your own (`new_song` with `sample_search: "70s soul"`,
`claudius make --sample-search`). A phrase plays as a sampler plays a record, faster or slower by whole semitones until
it falls in the genre's tempo, and the song takes the tempo and key that come of it, so it is resampled, not stretched,
and in tune. Lo-fi, jungle, big beat and filter house are now built on samples by default, like trip-hop and boom bap;
`sampled: false` (`--unsampled`) makes them of their own sounds. A genre's collection grows a few recordings with each
new song ([Songs built on samples](https://claudius.devlato.com/docs/guide/online-samples.html#songs-built-on-samples)).
The [studio demo](https://claudius.devlato.com/studio/?mock) samples every genre the same way, from Freesound, Jamendo
and Wikimedia Commons: claudius itself cuts each recording in the page, a phrase out of a whole song as the app cuts
one, where the demo cut only loops whose titles stated a tempo. In the studio and the demo alike, the New song dialog's
**auto-sample from free libraries** turns it on or off for the song, and its field takes the kind of record to search
the phrase for.

A song built on samples plays two passages of its record, as records built on samples change what they play from one
part to the next: the phrase, now chosen from bars the recording plays again, so that it loops as the record does,
and two bars from another section of the recording (or on other chords). The louder of the two plays where the song
lifts, in its drops and hooks, and the other in its verses, breaks, intro and outro, each on its own chords (the
`sample` and `sample2` tracks).

A song treats its phrase as producers treat a record, with one move that its seed picks from those its genre makes:
held behind a filter that opens as the song lifts, darkened, narrowed to a telephone's band in the intro and the
breaks, overloaded or smashed, or crushed to 12 bits. Trip-hop darkens and filters, big beat overloads, lo-fi darkens
and crushes, and filter house keeps its own sweep. The song's history names the move.

Songs chop vocals from other records, as garage, house and future bass do: a gathering finds a note a voice holds on
an a cappella or a vocal sample (the steadiest and loudest of about a third of a second), and a new part, `vox`, plays
it on the song's chords in the drops and hooks, moved from the note it was sung at as a sampler would, as a motif or an
arpeggio within a fifth of it. Eleven genres dig for vocals, each for its own kind (R&B vocals for garage, gospel and
diva vocals for house, ragga for jungle), and it works in the web demo too, since a note has no tempo to fit.

Songs play only sounds their genre has a place for. A part that leaves its genre's own sound plays another synth of
the same family (the other electric piano, another analog bass, another soft lead), any synth pad for a pad, or an
installed instrument of a kind its genre's palette lists. Bells, winds and brass, whose sound pierces a mix, play only
where the genre plays one of their kind itself. So a house or drum & bass lead no longer rings a bell or whistles, an
installed glockenspiel or tubular bells play only where the genre plays bells (trap, UK drill, IDM), and a flute or a
saxophone only where one of the genre's parts names it. Where a song's sampled phrase plays, its lead and arpeggio
step aside, so the record carries the melody.

Searches for samples leave out the recordings of papers' supplementary material, which Wikimedia Commons holds
by the thousand under their journals' names for them (`…-pone.0062397.s008.oga`): a vowel recorded for a study of
voices holds a note, but it is no music. The studio demo's searches leave them out too.

A recording decodes ten times as fast: converting its rate (44.1 kHz, most often) to claudius' 48 kHz works out its
filter's weights once for each position between samples, where it worked them out for every sample, and what comes out
agrees to a rounding of a 32-bit float. The demo cuts a 3.6-minute song into a phrase in about 4.5 s where it took 18.

An edit renders again only the tracks it changed: a level, a pan, a send or the master renders no track again, and
another track's notes only that track, so mixing waits for the mix alone (a level change in the web demo takes about
13 s where the whole song takes 31). What comes out is the same to the sample as a fresh render. The tracks it keeps
leave out their silent stretches, about half of a song, so they take half the memory, which matters most in the
web demo on a phone.

In the [studio demo](https://claudius.devlato.com/studio/?mock), an edit is heard where you are listening within a
second: the twelve seconds from the playhead, rendered again with the edit through the same effects as the whole song
(within a rounding of it, at the loudness of the render before), while the whole song renders again behind them. Where
the browser has cores to spare, the demo renders a song's tracks side by side in copies of its engine, as the app does
on threads, and comes out the same: a four-minute song renders whole in about 19 s where it took 29. The heaviest
track, a song's chords or pads, is shared out too, each copy rendering the notes of a stretch of it.

A phone plays along: the studio's new phone button shows a QR code that opens drum pads, keys and a turntable on a
phone on the same Wi-Fi, with the song's own sounds. The phone plays them itself, so a tap sounds at once, and follows
the studio as it plays, so a take lands where it was heard. A take on the pads becomes the song's drum lanes, on the
keys a new part, and a scratch a take of its own ([Playing from a phone](https://claudius.devlato.com/docs/guide/phone.html)).
The [studio demo](https://claudius.devlato.com/studio/?mock) plays along with a phone too, on any network, through a
relay on the site. A MIDI controller plugged into what opens the page plays its pads, keys and turntable, the jog wheel
and crossfader learned once, and MIDI drum pads in the Record window play the song's drum lanes by the General MIDI
drum map. Assistants and scripts reach the same through the new `add_hits` and `add_scratch` commands.

The [studio demo](https://claudius.devlato.com/studio/?mock) runs claudius itself: the same composer, edits, script
language, renderer and critic as the app, in a Web Worker of the page, in place of the stand-in that made every genre
sound alike. Its songs are the app's, every track and section of them, on claudius' own synths and drums; a
script runs as in the app, and a song file opens. A new song plays its first 16 bars a few seconds after it is made,
and the whole of it once that has rendered. What needs a computer of one's own, such as recording, packs and
evolution, the demo says it leaves to the app.

Trap's and UK drill's 808 hits like a subwoofer: 6 dB louder than before, lower, driven through a saturator and kept
dry and centred, so it is the loudest thing in the song. Every track has a drive in the mixer (`drive`, 0 to 36 dB, in
`mix()` and `set_mix` too) that overloads it at the loudness its level gives it. The critic takes an 808 genre's
heavier sub as its sound rather than a fault, and Evolve no longer sends a bass or the kick into the reverb or pans
them.

Boom bap is built on samples too: a dusty drum break, a soul or jazz phrase from a record, chopped and crushed to 12
bits, and vinyl crackle, gathered from free libraries as trip-hop's are. The ears no longer hear it as stock ukulele
music; they hear the hip hop family, lo-fi hip hop (boom bap's offspring) first.

The web demo samples too: a trip-hop song in the [studio demo](https://claudius.devlato.com/studio/?mock) is built
on loops from Freesound under CC0 or CC BY, found as the song is made. Its tempo, key and chords come from the phrase,
and a drum break (re-chopped in the fills) and vinyl crackle play with it, each credited in its track and in the log.
The browser asks only the site, whose Worker asks Openverse and Freesound.

The studio and assistants gather samples on demand too: the first new trip-hop song gathers its break, phrase and
crackle as a job, with progress and its log, then makes the song with them. `claudius studio --offline` and a shared
claudius gather nothing.

Four genres play their signature sounds instead of whatever the palette drew, and the ears hear the first three
as themselves more often:

- dubstep's wobble bass, a sine sub and a big snare-and-clap on the third beat, on an 808 kit, with hats no longer
  on the offbeat, which the ears heard as techno;
- future bass's supersaw chords, plucked and vocal leads, and no chip or mallet sounds, which the ears heard as
  chiptune;
- synthwave's saw and Moog basses, string-machine and PWM pads, saw and square leads, chorus and a wobbling tape;
- amapiano's log drum, a new synth preset (`log_drum`): a pitched, woody knock that glides from note to note. The ears
  still hear its close kin, afrobeats, first.

Art rock plays like a band rather than a dance track. It has an acoustic kit with fills, a pick or finger bass that
distorts in the climaxes, piano, strings, a clean guitar arpeggio, and two distorted power-chord guitars panned wide
in the rise and the climaxes, over dark minor and phrygian chords. EDM risers, impacts and downlifters, harps,
mallets and music-box bells are gone. Chord parts can be voiced as power chords (`"voicing": "power"`: the root, its
fifth and the octave).

Trip-hop is built on samples now, as trip-hop records are: a slowed drum break whose own hits the drum lanes play, a
dark phrase from a recording that the song takes its key, tempo and chords from, and vinyl crackle under it. `claudius
make` gathers them first from free online libraries, cuts them on their beat grids and lets the ears choose the ones
that sound right; `claudius samples gather <genre>` gathers on its own, and `--offline` plays what was gathered. Other
genres can do the same with a `sampling` section in their profile
([Genres built on samples](https://github.com/devlato/claudius/blob/main/docs/src/guide/online-samples.md#genres-built-on-samples)).

`claudius samples` finds sounds in free online libraries (Freesound and Wikimedia Commons through Openverse, Commons
itself, ccMixter) and downloads them: drum breaks, vinyl crackle, field recordings, stems, old records. It keeps only
what the licence lets you publish music made with (CC0, public domain, CC BY), leaves out uploads that say they were
cut from someone's record, and every song that plays a downloaded sound credits it in its `credits.txt`
([Samples from free online libraries](https://github.com/devlato/claudius/blob/main/docs/src/guide/online-samples.md)).

Verdicts are stricter about style. Every genre is now measured against stock library music too (corporate background
music, children's piano music, ukulele music, chiptune), and a song that sounds as much like it as like its genre
loses up to 40 % of its score, with an issue saying so. Songs that scored 90 while sounding like an advert's background
music now score in the 60s ([The critic](https://github.com/devlato/claudius/blob/main/docs/src/engineering/critic.md)).

### Added

- samples: Samples from free online libraries, kept only under licences that allow publishing ([#95](https://github.com/devlato/claudius/pull/95))
- genres: Trip-hop built on samples from free libraries ([#96](https://github.com/devlato/claudius/pull/96))
- genres: Art rock plays like a band, with power chords ([#99](https://github.com/devlato/claudius/pull/99))
- genres: Dubstep, future bass, synthwave and amapiano play their signature sounds ([#100](https://github.com/devlato/claudius/pull/100))
- server: The studio and assistants gather a genre's samples when a song of it is made ([#98](https://github.com/devlato/claudius/pull/98))
- demo: The web demo samples free loops for trip-hop ([#97](https://github.com/devlato/claudius/pull/97))
- genres: Boom bap built on samples ([#101](https://github.com/devlato/claudius/pull/101))
- studio: The download button downloads the song ([#102](https://github.com/devlato/claudius/pull/102))
- mix: A drive on every track, and an 808 that hits like a subwoofer ([#103](https://github.com/devlato/claudius/pull/103))
- demo: The studio demo runs claudius itself, in a Web Worker ([#106](https://github.com/devlato/claudius/pull/106))
- demo: Open with a deep house song ([#107](https://github.com/devlato/claudius/pull/107))
- api: Add_hits and add_scratch turn pads and a turntable into drums and takes ([#108](https://github.com/devlato/claudius/pull/108))
- studio: Play along from a phone: pads, keys and a turntable that send takes into the song ([#109](https://github.com/devlato/claudius/pull/109))
- demo: Play along from a phone with the studio demo, through a relay on the site ([#110](https://github.com/devlato/claudius/pull/110))
- studio: MIDI drum pads play the song's lanes, and a MIDI controller plays the phone's page ([#111](https://github.com/devlato/claudius/pull/111))
- sampling: A song of any genre can be built on samples, from the records its producers dig for or words of your own ([#113](https://github.com/devlato/claudius/pull/113))
- demo: The demo samples every genre as the app does, claudius itself cutting whole recordings in the page ([#114](https://github.com/devlato/claudius/pull/114))
- studio: The New song dialog builds a song on samples from free libraries, from the genre's own records or words of your own ([#115](https://github.com/devlato/claudius/pull/115))
- demo: An edit is heard where you listen within a second, the same effects run on the bars at the playhead ([#117](https://github.com/devlato/claudius/pull/117))
- sampling: A sampled song plays another passage of its record where it lifts ([#118](https://github.com/devlato/claudius/pull/118))
- sampling: A song treats its phrase with a move its genre's producers make: filtered until it lifts, darkened, a telephone's band, overloaded, crushed ([#121](https://github.com/devlato/claudius/pull/121))
- sampling: Songs chop vocals from other records, a sung note played on the song's chords where it lifts ([#122](https://github.com/devlato/claudius/pull/122))
- judge: The critic hears a track out of balance and a sound out of place ([#128](https://github.com/devlato/claudius/pull/128))
- demo: Download the song as FLAC, or as WAV, AIFF, MP3 or Opus ([#130](https://github.com/devlato/claudius/pull/130))
- genres: Hip hop, R&B, funk, tech house, ambient, grime, phonk and reggae ([#129](https://github.com/devlato/claudius/pull/129))
- demo: Save the song as a project that claudius opens ([#132](https://github.com/devlato/claudius/pull/132))
- sampling: Sample a bass note that the song's bass plays on ([#133](https://github.com/devlato/claudius/pull/133))
- demo: Mutate and evolve songs in the demo's engine ([#134](https://github.com/devlato/claudius/pull/134))
- sampling: Chop a sample onto the song's grid at a multiple of its tempo ([#135](https://github.com/devlato/claudius/pull/135))
- compose: A song as layered as you ask, from its genre's core to instruments on instruments ([#139](https://github.com/devlato/claudius/pull/139))
- genres: Alternative hip hop, layered as its producers layer it ([#140](https://github.com/devlato/claudius/pull/140))
- remake: Remix a recording in a genre, built on its hook, its drums and a flip of it ([#141](https://github.com/devlato/claudius/pull/141))
- phone: Play the song and record a take from the phone ([#138](https://github.com/devlato/claudius/pull/138))

### Changed

- render: An edit renders again only the tracks it changed, and comes out the same to the sample ([#116](https://github.com/devlato/claudius/pull/116))
- audio: A recording decodes ten times as fast, its rate converted with each position's weights worked out once ([#120](https://github.com/devlato/claudius/pull/120))
- demo: The demo renders a song's tracks side by side in copies of its engine, and comes out the same ([#119](https://github.com/devlato/claudius/pull/119))
- render: A kept track leaves out its silent blocks, half a song, so it takes half the memory ([#124](https://github.com/devlato/claudius/pull/124))
- demo: The demo shares out its heaviest track in parts too, its costs measured, and comes out the same ([#125](https://github.com/devlato/claudius/pull/125))

### Fixed

- site: The hero links every system's download again ([#93](https://github.com/devlato/claudius/pull/93))
- critic: Songs that sound like stock background music no longer score well ([#94](https://github.com/devlato/claudius/pull/94))
- demo: A song built on samples renders in the browser instead of panicking for a process id ([#112](https://github.com/devlato/claudius/pull/112))
- samples: Searches leave out papers' supplementary recordings, which hold a note but are no music ([#123](https://github.com/devlato/claudius/pull/123))
- compose: Songs play only the sounds their genre has a place for ([#126](https://github.com/devlato/claudius/pull/126))
- mix: Balance each track on how loud its hits are ([#127](https://github.com/devlato/claudius/pull/127))
- judge: A track at the level its genre makes it at is no fault ([#131](https://github.com/devlato/claudius/pull/131))
- scratch: A scratch that sounds like a turntable's ([#137](https://github.com/devlato/claudius/pull/137))
- phone: Taps play without zooming, on pads and keys drawn on a canvas ([#136](https://github.com/devlato/claudius/pull/136))

## [0.3.0] - 2026-11-03

Claudius updates itself from this release on: the studio downloads a new release in the background and offers to
restart into it, and `claudius update` does the same in a terminal
([Updates](https://github.com/devlato/claudius/blob/main/docs/src/guide/updates.md)). The releases before this one
can't, so install this one the way you installed the last.

Sample packs installed by 0.2 can hold damaged FLAC files: two notes of VCSL's harmonica take hundreds of MB and
play as noise. `claudius-packs install --defaults` converts such files again and downloads nothing else.

Eight more default packs, and 21 more instruments in VCSL and FreePats: Sonic Pi's samples, a solo cello, an erhu, a
steel pan, synth drums, body percussion, glitch kits and sound effects, among them a hang, wine glasses and a TX81Z.
`claudius setup` downloads them, about 0.9 GB more ([Sample packs](https://github.com/devlato/claudius/blob/main/docs/src/guide/packs.md)).

The studio's demo at [claudius.devlato.com/studio](https://claudius.devlato.com/studio/?mock) plays claudius' own
sounds instead of a rough synth: every synth preset as claudius renders it, the TR-707 and TR-808 drum machines, in
stereo, with reverb, delay and the kick's ducking, each track as loud as claudius' mix makes its role, and the
master at the genre's loudness.

The studio records, in the app and in the browser: a take from a microphone or an audio interface, which plays
once from the section it starts with and goes with the song, and what a MIDI keyboard plays, as a part's notes. A sung, hummed or played line becomes notes for an instrument or several, as it is or as harmony,
octaves, chords, a bass line, an arpeggio or a pad. **Measure** plays clicks and listens for them, so that takes land
in time ([Takes](https://github.com/devlato/claudius/blob/main/docs/src/guide/samples.md#takes)).

A take waits when it stops: play it back in the song, record it again, or keep it. An assistant can ask you for one
(`request_take`): the studio's Record window opens for it, and once you send the take, the assistant, which has been
waiting for it (`wait_for_take`), carries on with it
([A take an assistant asks for](https://github.com/devlato/claudius/blob/main/docs/src/guide/samples.md#a-take-an-assistant-asks-for)).

Scripts reach every effect: a chain on any track, bus or the master, `parallel` chains side by side at their own
amounts, buses of your own, and settings that move through the song or by section, such as a filter that opens across
every build or a reverb that only the break drowns in. The printed song lists every chain
([Effect chains](https://github.com/devlato/claudius/blob/main/docs/src/language/mixing.md#effect-chains)).

Ten new genres: `trip_hop`, `big_beat`, `electro_house`, `nu_disco`, `filter_house`, `dance_pop`,
`neo_psychedelia`, `art_rock`, `idm` and `dub_techno`. Their profiles use the new effect chains themselves: parallel
compression and crushed copies on the drums, a dub delay that feeds back harder in the breaks, an acid filter that
opens across the builds, a disco loop that sweeps through a lowpass with the arrangement, guitars that turn distorted
in the climaxes, pads gated harder as a groove goes on. The cookbook has a recipe for each
([Trip-hop, big beat, electro house, nu-disco, filter house](https://github.com/devlato/claudius/blob/main/docs/src/cookbook/breaks-and-disco.md);
[Dance-pop, neo-psychedelia, art rock, IDM, dub techno](https://github.com/devlato/claudius/blob/main/docs/src/cookbook/pop-psych-and-glitch.md)).

Five more: `boom_bap`, 90s hip hop with a sampler's lazy swing and a piano loop; `uk_drill`, at half time with
sliding 808s and skippy hats in threes; `dubstep`, a wobble over a clean sub under a big snare on the third beat;
`uk_garage`, a shuffled two-step with organ and Rhodes chords; and `jungle`, a chopped, rolling breakbeat over a deep
sub, its chords lost in long delays. The studio's demo plays them too, and the cookbook has a recipe for each
([Boom bap, UK drill, dubstep, UK garage, jungle](https://github.com/devlato/claudius/blob/main/docs/src/cookbook/hip-hop-and-uk-bass.md)).

And five more: `afrobeats`, a clave, congas and shakers under guitar plucks; `amapiano`, the log drum's woody bass
under a steady kick and jazzy piano; `reggaeton`, on the dembow; `trance`, a rolling bass and supersaws with a long
breakdown that builds back into the drop; and `neo_soul`, a laid-back live kit under 9th and 11th chords on Rhodes.
Each has a recipe in the cookbook too
([Afrobeats, amapiano, reggaeton, trance, neo-soul](https://github.com/devlato/claudius/blob/main/docs/src/cookbook/afro-latin-trance-and-soul.md)).

Genres fuse: `trip_hop+idm`, `art_rock+idm` or `house+dnb+lofi` is one genre, in scripts, on the command line, for
assistants and in the studio's New song dialog (**Fused with**). The first genre leads the song, its harmony, parts
and mix, and the last plays the drums and lends its sounds
([Fusions](https://github.com/devlato/claudius/blob/main/docs/src/cookbook/fusions.md)).

The auto-sampler samples a recording's vocals into a song: it finds the best sung phrases on the recording's own beat
grid, cleans them of its drums, fits them to the song's tempo and key, and places each where its notes agree with
the song's chords, mixed as a vocal (`claudius sample`, `sample_song`, and the studio's New song dialog;
[Sampling a song's vocals](https://github.com/devlato/claudius/blob/main/docs/src/guide/samples.md#sampling-a-songs-vocals)).

The studio has a Graph tab: the song as its signal flows, each track through its effects into its bus, the buses
and returns into the master, out, on a canvas to drag and zoom. Every node is editable beside it: a track's mix,
bus, sections and sound, an effect's settings or its place, a chain's new effects, the master's loudness. Assistants
read the same graph with the `graph` tool and change chains with `set_fx`.

Every drum step can do what a drum machine's trig does: play by chance, play only on some times round (every other
bar, the fourth, or the last bar before the next section), roll in a ratchet that swells or fades, flam, land early or
late of the grid, and change its pitch, decay, tone and pan for that stroke. Right-click a step in the step sequencer
and open **Trig**, or write `trig()` in a script; the step shows what it does
([The drum machine](https://github.com/devlato/claudius/blob/main/docs/src/cookbook/drum-machine.md)).

Each drum lane can keep its own time: a length of its own, so hats twelve steps long turn against a kick of sixteen,
a speed (triplets over a straight beat), a swing of its own, and a groove: a swing, a shuffle, a dragged `dilla`
feel, or the groove of a record. **Take its groove** under **New song** (or `extract_groove`, or `groove()` in a
script) measures where each sixteenth of a recording's drums lands and how hard, and puts the lanes in that feel.
Right-click a lane in the step sequencer for its time and feel, or write `lane()` in a script.

Beatbox a beat and it becomes the song's drums: right-click a take in the arrangement and choose **Turn it into
drums**. claudius names each hit a kick, a snare or a hat, folds the times round into a pattern of 1, 2 or 4 bars,
writes it into the drum lanes (a step hit only some of the times round plays with that chance) and mutes the take.
A drum loop goes in the same way, with `transcribe_drums` or `drums_from()`. The arrangement's right-click menu on a
row opens again: it had come up empty.

New songs sound far less alike. Every part draws its sound from 46 synth presets (26 new: FM, rubber, moog and
distorted basses; saw, PWM, brass, FM and vowel leads and a whistle; a string machine, glass, PWM, breathy and vowel
pads; a tine piano, a clav, a house piano, brass stabs, an overdriven organ, FM mallets and a harp pluck), each varied
so that no two songs play quite the same patch, and from every instrument of the installed sample packs that suits its
genre and role: strings, brass, woodwinds, mallets, pianos, electric pianos, guitars, organs, choirs and more. No two
parts of a song play the same sound, and a drum lane sometimes plays a kit of its own, so a song's drums come from
more than one machine. Packs without a licence or with share-alike terms are never drawn; choose them by hand. The
studio's Parts tab offers every installed instrument that can play a part. Chords, keys and pads on an instrument
recorded in mono get a light chorus, as a single-voice synth does, so they do not sit dead centre.

Nor do new songs share a shape or a mix. A genre's forms are templates: each song lengthens or shortens their
sections, and may add a bridge, a third verse and chorus, a lift into the first chorus or a last chorus played twice,
start or end cold, or thin its intro, its first verse or its outro. Its mix is its own too: the reverb's length,
darkness and pre-delay, the delay's time and bounce, every part's sends, a colour on some parts (a phaser that
deepens in the drops, tape on the keys, a tube on the bass), a high-pass on the music in the breaks, and the master's
saturation ([A form and a mix of its own](https://github.com/devlato/claudius/blob/main/docs/src/engineering/theory.md#a-form-and-a-mix-of-its-own)).

Their harmony bends the rules a little, as people's does. The progression library has 29 more progressions (86 in
all), among them borrowed chords (`I iii IV iv`, `I bVI bVII I`), secondary dominants, a tritone substitute and the
Neapolitan. A song may answer its loop, playing it again with another way back to its first chord (its dominant, a
borrowed chord, a suspension) and sometimes a chord coloured on the way, and its choruses may play a progression of
their own. Sevenths, ninths and suspensions keep to the key's notes: a dominant no longer gains a major seventh, and
the fifth of a minor key no longer a ninth the key does not have. The critic no longer counts a lead note the chord
under it has (a borrowed chord's third, a dominant's leading note) as outside the key
([The generator's harmony](https://github.com/devlato/claudius/blob/main/docs/src/learn/producers/harmony.md#the-generators-harmony)).

claudius hears how a voice is sung: the notes it means, how near each came, and how its singer sings (where they go
sharp or flat by register, how widely their notes scatter, how fast they settle, their vibrato). Right-click a take
and choose **How is it sung?**, run `claudius voice` on a file, or let an assistant call `assess_voice`
([Your voice](https://github.com/devlato/claudius/blob/main/docs/src/guide/voice.md)). Turning a take into notes reads
the same way, so a singer's flat high notes become the notes they meant.

A tuner moves a voice onto the notes it means, as far as its singer needs: their usual error goes, and of their scatter
only a few cents stay, as expression. It reads each note against the song's chords, brings it on as fast as asked
(slowly enough to keep the scoop, or at once for the hard-tuned sound) and keeps the voice's character. Right-click a
take and choose **Tune it**, add the `tune` effect in a script or the graph, run `claudius tune`, or let an assistant
call `tune`.

A pitch check plays six short phrases to sing back, in any octave, and learns from them how you sing, how much nearer
you land a step than a leap included; your takes are tuned as it heard you from then on. Press **Check my pitch** in the
Record window, or let an assistant ask with `request_pitch_check` and wait with `wait_for_pitch_check`
([Checking your pitch](https://github.com/devlato/claudius/blob/main/docs/src/guide/voice.md#checking-your-pitch)).

The studio adds and removes tracks. **+ Track** in the arrangement adds a part of any role (a second lead, keys on a
techno song) or a drum lane, with its name and its sound from a browser of the synths made for the role, the
installed instruments, and the drum voices and kits; right-click a row to remove a track. Scripts make a part of
any role with `part("lead2", #{ role: "lead" })`, and assistants use `add_track` and `remove_track`
([The studio](https://github.com/devlato/claudius/blob/main/docs/src/getting-started/studio.md#the-panels)).

The studio has a piano roll: a part's notes over a progression, as the theory engine writes them, to change note by
note (add, move, lengthen, take out); the first change writes the notes out, and **Back to the theory engine**
gives them back. Scripts write a part's notes with `notes("lead", "A", [[0, 0.5, 69], ...])` and give them back
with `clear_notes()`, assistants with `set_notes`, and a song printed as a script now keeps the notes a part has
written out, from a take or a keyboard too
([`notes()`](https://github.com/devlato/claudius/blob/main/docs/src/language/song-functions.md#notes)).

`claudius publish` checks a song the way stores and distributors check a release (its artwork's size, colours and
sharpness, its audio, the licences of its sounds, and its details, including how it was made) and writes a release
kit: the WAV and the cover a distributor takes, and the answers its form asks for
([Publishing](https://github.com/devlato/claudius/blob/main/docs/src/guide/publish.md)).

### Added

- studio: Connect an assistant from the app ([#25](https://github.com/devlato/claudius/pull/25))
- studio: A short tour the first time the studio opens ([#26](https://github.com/devlato/claudius/pull/26))
- Opt-in anonymous usage statistics ([#27](https://github.com/devlato/claudius/pull/27))
- macos: A disk image for each chip, and the app is called Claudius ([#29](https://github.com/devlato/claudius/pull/29))
- songs: Every release opens the songs earlier ones saved ([#30](https://github.com/devlato/claudius/pull/30))
- updates: Claudius downloads new releases and installs them on restart ([#31](https://github.com/devlato/claudius/pull/31))
- brand: A new logo, a C cut out of colourful ripples ([#32](https://github.com/devlato/claudius/pull/32))
- connect: Set claudius up with each assistant's own command ([#33](https://github.com/devlato/claudius/pull/33))
- assistants: A Claude Code plugin with the skills, and a Claude Desktop extension ([#37](https://github.com/devlato/claudius/pull/37))
- install: Download Claudius and drag it into Applications, no terminal needed ([#35](https://github.com/devlato/claudius/pull/35))
- packs: Eight more default packs and 21 more instruments: Sonic Pi's samples, a solo cello, an erhu, a steel pan, synth drums, body percussion, glitch kits and sound effects ([#45](https://github.com/devlato/claudius/pull/45))
- export: Songs export to WAV, AIFF, FLAC, Apple Lossless, MP3, AAC, Opus and Ogg Vorbis, and song.mp3 no longer needs ffmpeg ([#46](https://github.com/devlato/claudius/pull/46))
- studio: An export menu, and export over MCP and the HTTP API ([#47](https://github.com/devlato/claudius/pull/47))
- publish: Check a song for release, and write a release kit for a distributor ([#48](https://github.com/devlato/claudius/pull/48))
- studio: A Publish dialog, and publishing over MCP and the HTTP API ([#49](https://github.com/devlato/claudius/pull/49))
- studio: The demo plays claudius' own synth presets and TR-707 and TR-808 drums, mixed as claudius mixes ([#56](https://github.com/devlato/claudius/pull/56))
- takes: Recordings a song plays once from a section, sent to /api/takes or added with add_take ([#58](https://github.com/devlato/claudius/pull/58))
- studio: Record a take from a microphone or an audio interface ([#59](https://github.com/devlato/claudius/pull/59))
- takes: Turn a take's melody into notes that an instrument, or several, plays ([#60](https://github.com/devlato/claudius/pull/60))
- studio: Record what a MIDI keyboard plays, and write notes into a song with add_notes ([#61](https://github.com/devlato/claudius/pull/61))
- takes: A sung or played line becomes harmony, octaves, chords, a bass line, an arp or a pad ([#62](https://github.com/devlato/claudius/pull/62))
- studio: Measure how late takes land, and set the latency from it ([#63](https://github.com/devlato/claudius/pull/63))
- studio: Record takes in the browser studio ([#64](https://github.com/devlato/claudius/pull/64))
- studio: Record what a MIDI keyboard plays in the browser studio ([#65](https://github.com/devlato/claudius/pull/65))
- studio: Choose files on this computer instead of typing paths ([#67](https://github.com/devlato/claudius/pull/67))
- studio: Record the takes an assistant asks for, and play a take back before keeping it ([#68](https://github.com/devlato/claudius/pull/68))
- script: Set any effect chain, run chains in parallel, and move settings by section ([#69](https://github.com/devlato/claudius/pull/69))
- genres: Trip-hop, big beat, electro house, nu-disco and filter house ([#70](https://github.com/devlato/claudius/pull/70))
- genres: Dance-pop, neo-psychedelia, art rock, IDM and dub techno ([#71](https://github.com/devlato/claudius/pull/71))
- genres: Fuse two or three genres into one ([#72](https://github.com/devlato/claudius/pull/72))
- sampler: Sample a recording's vocals into a song ([#74](https://github.com/devlato/claudius/pull/74))
- studio: A graph of the song's signal, editable node by node ([#75](https://github.com/devlato/claudius/pull/75))
- voice: Hear the notes a singer means, and how they sing ([#76](https://github.com/devlato/claudius/pull/76))
- fx: Tune, which moves a voice onto the notes it means ([#77](https://github.com/devlato/claudius/pull/77))
- voice: A pitch check that plays phrases to sing back and learns the voice from them ([#78](https://github.com/devlato/claudius/pull/78))
- drums: Trigs, so a step plays by chance and condition, ratchets, flams, nudges and locks its sound ([#79](https://github.com/devlato/claudius/pull/79))
- drums: Lanes with their own length, speed, swing and groove, and grooves heard in recordings ([#80](https://github.com/devlato/claudius/pull/80))
- drums: Turn a beat, played or beatboxed, into the drum lanes ([#81](https://github.com/devlato/claudius/pull/81))
- compose: Songs draw their sounds from every pack and 46 synth presets ([#82](https://github.com/devlato/claudius/pull/82))
- compose: Every song plays a form and a mix of its own ([#83](https://github.com/devlato/claudius/pull/83))
- theory: Harmony that bends the rules: answered loops, choruses of their own, 29 more progressions ([#85](https://github.com/devlato/claudius/pull/85))
- studio: Add and remove tracks, with a sound browser ([#86](https://github.com/devlato/claudius/pull/86))
- studio: A piano roll, and notes() to write a part's notes ([#87](https://github.com/devlato/claudius/pull/87))
- genres: Boom bap, UK drill, dubstep, UK garage and jungle ([#88](https://github.com/devlato/claudius/pull/88))
- genres: Afrobeats, amapiano, reggaeton, trance and neo-soul ([#90](https://github.com/devlato/claudius/pull/90))

### Changed

- server: Compress the web studio, a third of its size, and cache its hashed files ([#39](https://github.com/devlato/claudius/pull/39))
- render: Saturation and the master stage stream their oversampling, the same samples faster ([#40](https://github.com/devlato/claudius/pull/40))

### Fixed

- install: Install claudius.app on a Mac, which opens without Gatekeeper's warning ([#28](https://github.com/devlato/claudius/pull/28))
- server: A session's renders go when it ends, and the tests keep theirs in target/ ([#41](https://github.com/devlato/claudius/pull/41))
- docs: Readable type, at the sizes the theme meant, and the new logo in the menu bar ([#43](https://github.com/devlato/claudius/pull/43))
- packs: Every FLAC conversion is read back, and installing again repairs the damaged ones ([#44](https://github.com/devlato/claudius/pull/44))
- deps: Update rustls-webpki, webpki-roots and webpki-root-certs for RUSTSEC-2026-0381, 0382 and 0383 ([#52](https://github.com/devlato/claudius/pull/52))
- deps: Update zip to 9.0.5 for GHSA-m665-v7pm-7grj ([#55](https://github.com/devlato/claudius/pull/55))
- studio: Say claudius, never the server ([#66](https://github.com/devlato/claudius/pull/66))
- compose: Chords, keys and pads on mono recordings get the light chorus ([#84](https://github.com/devlato/claudius/pull/84))
- model: Songs open from blueprint.json with every time exactly as saved ([#89](https://github.com/devlato/claudius/pull/89))

## [0.2.0] - 2026-10-19

### Added

- studio: Download the sample packs from the studio ([#17](https://github.com/devlato/claudius/pull/17))
- macos: claudius.app in a disk image, one app for Apple silicon and Intel Macs ([#13](https://github.com/devlato/claudius/pull/13))
- windows: An installer, with the studio in the Start menu ([#14](https://github.com/devlato/claudius/pull/14))
- linux: .deb, .rpm and AppImage packages, with the studio in the app menu ([#15](https://github.com/devlato/claudius/pull/15))

### Changed

- critic: Read realness over eight windows, and encode the MP3 while the critic listens ([#18](https://github.com/devlato/claudius/pull/18))

### Fixed

- packs: Setup installs a pack whose WAV files have a long fmt chunk, and gets the ears when a pack fails ([#19](https://github.com/devlato/claudius/pull/19))
- mcp: Wait for the ears to load before exiting, instead of crashing ([#20](https://github.com/devlato/claudius/pull/20))
- remake: Play a remake at a tempo its genre plays ([#21](https://github.com/devlato/claudius/pull/21))
- What a newcomer misread: download sizes, save messages, ears loading, MCP schemas ([#22](https://github.com/devlato/claudius/pull/22))
- critic: Advice a person can act on, instead of z-scores and near ties ([#23](https://github.com/devlato/claudius/pull/23))

## [0.1.0] - 2026-10-18

The first public release.

### Added

- A beatmaker that composes, arranges, mixes and masters songs in eight genres (house, deep house, techno, trap,
  lofi, drum and bass, synthwave, future bass), using real audio only: synthesized drums and synths, 162 sampled
  instruments from 14 freely licensed sample packs, Apple Loops when GarageBand is installed, and your own files.
- A critic that judges every render: loudness and tonal balance, the energy arc of the arrangement, music theory
  checks, and earshot's CLAP model for genre fit and production quality. Every issue names what to change.
- Mutation and evolution: songs change the way a producer would change them, and the critic keeps the better ones.
- A script language: Rhai with Strudel-style mini-notation patterns. Every song prints as a script that runs back
  into the same song.
- The studio, a native and web app (egui) with arrangement, step sequencer, mixer, harmony, script and verdict
  panels.
- MCP tools, over stdio and HTTP, so Claude, ChatGPT, Cursor, Codex and other assistants can make and edit songs
  while you listen, and skills that teach them the craft: making and editing songs, remixing recordings, and setting
  claudius up. `claudius connect` installs both.
- Analysis and remakes of any song: tempo, key, chords, sections and groove, rebuilt in any genre.
- `claudius setup`, `doctor` and `connect` for installing the sounds and models, checking an installation, and
  configuring assistants.
- Builds for macOS on Apple silicon and Intel (Intel Macs have no ears: their verdicts come from the meters and the
  theory checks), Linux on x86_64 and ARM64 with a headless build for machines without sound or a display, and
  Windows as a preview. One-line installers for each, which come with every release and are in its checksums.

[unreleased]: https://github.com/devlato/claudius/compare/v0.18.1...HEAD
[0.18.1]: https://github.com/devlato/claudius/compare/v0.18.0...v0.18.1
[0.18.0]: https://github.com/devlato/claudius/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/devlato/claudius/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/devlato/claudius/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/devlato/claudius/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/devlato/claudius/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/devlato/claudius/compare/v0.12.1...v0.13.0
[0.12.1]: https://github.com/devlato/claudius/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/devlato/claudius/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/devlato/claudius/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/devlato/claudius/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/devlato/claudius/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/devlato/claudius/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/devlato/claudius/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/devlato/claudius/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/devlato/claudius/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/devlato/claudius/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/devlato/claudius/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/devlato/claudius/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/devlato/claudius/releases/tag/v0.1.0
