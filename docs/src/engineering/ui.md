# The studio UI

`crates/ludwie-ui` is the studio: one egui application that runs as a native window (`ludwie studio`, or the
standalone `ludwie-ui` program) and as a WebAssembly app in the browser, served by `ludwie serve` at `/`. It is a
client of the HTTP API and nothing else: it depends on `ludwie-api` for the wire types, never on the engine.
[0008 egui for native and web](../design/0008-egui.md) records why. [The studio](../getting-started/studio.md) shows it
from the user's side.

The studio is still being finished; this page describes its structure, which is settled.

| file | what it does |
|---|---|
| `lib.rs`, `main.rs` | `run_native`, `start_web`, the `ludwie-ui` program's arguments; on a Mac the window's content runs up under a title bar with nothing drawn or written in it (`with_fullsize_content_view`), so the top bar is the title bar: it leaves the window's buttons their room (`transport::window_buttons`, AppKit's 9 to 69 points, none in full screen), and its background moves the window and zooms it on a double-click, as the system's setting for a title bar says (`app::title_bar`), as AppKit sends the clicks there to the studio |
| `app.rs` | `Studio`, the `eframe::App`: state, layout, shortcuts, applying server state |
| `net.rs` | the connection: long polling, commands, the backend (a server or the mock) |
| `edits.rs` | edits applied to a `SongView`, for optimistic updates |
| `cmds.rs` | builders for commands that change a few fields |
| `panels/` | one module per panel |
| `audio/` | the player: rodio natively, Web Audio on the web; the take [recorder](#recording): cpal and midir natively, Web Audio in the browser |
| `mock/` | the built-in demo: the ludwie engine in a Web Worker (in the app, on a thread of its own) ([below](#the-demo)) |
| `music.rs` | the theory needed to label things: keys, numerals as chord names, note names |
| `ludwie_api::words` | not a file of the studio's, but where its words come from: the names a script writes as a person reads them (`sub_bass` "sub bass", `tr909:bd` "kick (TR-909)"), pan ("30% left"), the verdict's measures with their units, effects and their settings, the drums' patterns. What each preset, drum voice and style is comes from the engine, in `SoundList`'s `about` and `styles`; the studio shows the words beside the values and in tooltips, and a name a script writes under them |
| `theme.rs`, `widgets.rs` | the two looks, dark and light (`DARK`, `LIGHT`), and the person's choice of them or the system's (`Look`), which egui follows; each colour a `Swatch` named for what it is for (`TEXT`, `PANEL`, `ACCENT`, `STRONG`), the look's own wherever it is drawn (`theme::follow` takes the look egui draws with at the start of every frame); one colour per role and section kind, which the light look draws at a clean middle shade of its hue (`shade`), so that a clip filled with it on white is a tint and not a grey, and writes as text darker still, until it reads (`legible`); what the arrangement draws on (`CANVAS`, white paper on the light look), what sits sunk in a panel (`WELL`: a fader's track, a meter, the roll) and a field one types in (white on the light look) kept apart, as a light look needs them; tests that hold text to 4.5:1 or more on every panel of both looks, the light look's coloured text and the LCD's lines too, and keep each colour's hue on the light look; the fonts (Inter for text, Lucide's icons, in `assets/fonts`, cut down to what the studio shows), the icons, knobs, faders, meters, chips |
| `mark.rs` | the logo's C, drawn at the size the header shows it, from the numbers `cargo xtask icons` draws the icons with |
| `pick.rs` | [choosing a file](#choosing-files) on the studio's computer and reading it into memory |
| `devplan.rs` | scripted runs of the studio, for checking the UI without a person: natively, and in a browser in a build with the `plan` feature |
| `native.rs` | `Native`, what the native window may do on its computer beyond the server (connect assistants) |
| `desktop.rs` | the native window as the system's apps are there: its title (the song's), the media keys and Now Playing through souvlaki (play, pause, stop, next and previous by section, seek; the song's title, genre and length, and its position again whenever it moves other than by playing on), and a notification (notify-rust) with the Dock or the taskbar asking for attention when a job of `desktop::LONG` (20 s) or more ends after another window came in front (`desktop::step`: a job's steps are the job, a job after it one of its own), or an assistant asks for a take while another window is in front. It runs from `Studio::logic`, which eframe calls while the window is hidden too (and `ui` not), on a clock of its own, as the input's time stands still then |
| `tour.rs` | the first-run tour: its cards, the parts of the studio they point at, and when it is done |

## The design system

The studio is built of a few parts, drawn as the agreed mockups draw them (the redesign began with Add a recording),
so that each window looks and works like the others. The colours are `theme`'s swatches, each named for what it is
for (`TEXT`, `PANEL`, `WELL`, `ACCENT`); the parts are `widgets`':

| Part | What it is for | `widgets::` |
|---|---|---|
| a dialog | a window shown over the studio, which nothing behind it takes a click while it is open (New song, Publish): framed as a window is | `dialog` |
| a dialog's head | the top of a dialog as a window's title bar draws it: a band with the title in the middle and a close button at its right | `head` |
| the primary button | what a window is for (Create song, Open it, Play it as ...): one a window, filled with the accent | `primary` |
| a window's foot | under what a window holds: a rule, then its buttons from the right, the primary first, then Cancel, then a word on what it does | `foot` |
| a segmented control | a choice of one of a few that changes what a window shows (New song's From a genre, From a recording, From the microphone, From an example) | `segmented` |
| a small segmented control | the same at a control's height, for a choice of one of a few in a row of the inspector or a tab's bar (a section's length, its drum pattern, the drums' variant) | `segmented_small` |
| an option card | a choice of one way of several, each with its icon and what it does in a sentence (Add a recording's ways to add one) | `option_card` |
| chips | a choice of one or several of many short things (the tracks in a section, how often a phrase comes round) | `chip` |
| a pill | a short fact, not to click (a song's genre, a tempo) | `pill` |
| icon and tool buttons | the transport and the toolbar | `icon_button`, `tool_button` |
| a field | a label in the inspector's column of labels, then what sets it | `field` |

Text is 13.5 points (13 on a button, 11.5 small, 16 a heading); a control is 24 points high and a primary button 30;
corners are 6 points on a control, 7 to 9 on a segment or a card, and 12 on a window. The keyboard reaches every part,
and the part it is on shows a ring (`focus_ring`).

`DESIGN.md`, at the root of the repository, says what the look is, for people and for agents; `PRODUCT.md` says who
the studio is for, what egui draws and what it does not, and each platform's ways. A change to the look changes
`theme.rs`, `widgets.rs` and `DESIGN.md` together, in Rust: nothing of the studio moves to HTML, CSS or JavaScript.
[Working with AI agents](../contributing/agents.md#design-skills) says how a change is checked, with screenshots before
and after.

## Layout

```text
┌───────────────────────────────────────────────────────────────────────────────┐
│ transport: play, stop, loop, volume, position, tempo / key / swing, score      │
│ toolbar: new song, open, save · variations ▾ · improve ▾ · sounds ▾ · export ▾ │
│          undo / redo · status: the job, its progress and cancel, or up to date │
├───────────────────────────────────────────────────────┬───────────────────────┤
│ views: arrangement | signal flow | script (`Main`)     │ inspector: the        │
│ arrangement: section blocks, one row per layer with    │ selected section      │
│ a cell per section, the waveform and playhead          │                       │
├───────────────────────────────────────────────────────┤                       │
│ dock (with the arrangement): drums · instruments ·    │ verdict: scores,       │
│       notes · chords · mixer · sounds · and at the     │ issues, ears, bands    │
│       right: log                                      │                        │
├───────────────────────────────────────────────────────┴───────────────────────┤
│ status: connection, server, audio errors, shortcuts                            │
└───────────────────────────────────────────────────────────────────────────────┘
```

| panel | what it edits | commands it sends |
|---|---|---|
| arrangement | section order; a cell selected (its track, `View::track`, and its section, which the right panel's track and section inspectors show); which layers play in which section (a cell's double-click or Enter, or with the paint tool, `View::paint`, a click or a drag across a row); seeking; **+ Add a track**, which opens the Add a track window (`add_track_dialog`, a card for each `AddKind`): a track in a style, a part of a role or a drum lane, named, its sound from `SoundList` (the role's synths first by `synth_roles`, the instruments, or a lane's drum voices and `kit`), or a recording, which opens the window it goes in by (a file chosen or a library search into Add a recording, `Import::search_for`; the Record window); a row's menu: mute, solo, on or off everywhere, removing the track, and a take's: how it is sung (shown in a window until closed), tuning it, its melody as notes | `move_section`, `toggle_layer`, `add_track`, `remove_track`, `assess_voice`, `tune`, `transcribe_take` |
| inspector | the selected section's name, length, intensity (its energy), chords, drum pattern (its variant), transitions (its flags) and the tracks playing in it; adding, duplicating, removing | `set_section`, `toggle_layer`, `add_section`, `remove_section`, `move_section` |
| step sequencer (the Drums tab) | one row per drum lane, one cell per sixteenth, one variant at a time; click toggles (velocity 0.8), drag paints, shift sets velocity, right-click offers presets; an accent dot and the "(accent)" and "(ghost)" labels follow `ludwie_api::{ACCENT, GHOST}`, the thresholds of the engine's step strings | `set_drum_step`, `set_drum_pattern` |
| record | a take recorded over the song from a count-in, played back, kept; latency measured; a take an assistant asks for; a pitch check: its phrases synthesised from `State.pitch_check` and played as the song a take records over, the answers sent to `/api/pitch-check` when the phrases end | `add_notes`, `cancel_take_request`, `request_pitch_check`, `cancel_pitch_check` |
| mixer | a strip per track, whole in the dock at its usual height: pan and the reverb and delay sends over the fader, duck and drive beside it, its level, mute and solo under it (the word "silent" in place of its level while another track's solo silences it, so that every strip keeps one height), its loudness from the latest render on its meter; the fader takes the height the dock has left and names the marks of its scale it has room for; the master's strip stays at the right as the tracks' strips scroll | `set_mix` |
| parts (Instruments) | style, sound, register (drag on a keyboard), density, reseed | `set_part` |
| piano roll (Notes) | a part's cycle over a progression from `PartView::cycles`, on a grid of beats and pitches: click adds a note at the grid (1/16 to 1/2), a drag moves a note or, by its right edge, makes it longer, right-click takes it out; a drag edits a draft sent when let go, and a cycle the theory engine writes is written out by the first edit. The demo writes its cycles with the same code it plays them with (`mock::synth::write_cycles`) and plays a cycle written out | `set_notes` |
| harmony (Chords) | which progression each section plays; progressions as chord chips, from the key's diatonic chords or as text | `set_section`, `set_progression` |
| script | one of the song's three views (`Main::Script`), beside the inspector and the verdict: the song as a script, highlighted, Run with Cmd or Ctrl+Enter, errors marking their line, sounds to insert, the reference | `run_script` |
| sounds | the packs and every sound name; click one to put it on a part | `set_part` |
| graph (Signal flow) | the song's lanes (`panels::lanes`, design 0025): each track, bus, return and the master a row the sound runs through, its source, its effects as blocks drawn as what they do (`response_db`, `transfer_db`, `shaped` give the curves), its strip and sends and where it goes, the strips lined up as a mixer's (`columns`), zoomed around the pointer and panned (`zoomed`, `fitted`, `clamped`), a block moved, added, taken out or switched off where it is (`moved`, `switched`), the keyboard choosing blocks while the lanes have it; one of the song's three views (`Main::Flow`, `View::main`, from the switcher `panels::views`), in the main area with the window to itself but for the toolbars; the inspector beside it edits the node chosen: a track's mix, bus, sections and sound, an effect's settings (each JSON field by its type, the rest as JSON text), a chain's effects added from `EFFECT_TEMPLATES`, moved or taken out, the master's loudness | `set_mix`, `toggle_layer`, `set_part`, `set_fx`, `run_script` (the master's loudness) |
| verdict | read only: the total, a bar per score, issues with their targets, the ears, the tonal balance | |
| log | read only: `State.log`, filterable | |

The keys of the studio's actions are the catalogue's (`catalogue::ENTRIES`' `keys`: Space, Shift+Space, Home, L, N, Shift+N, R, Shift+R, I, T, P, C, B, G, 1 to
9 for the tabs, Cmd+O, Cmd+S, Cmd+Enter, Cmd+Z, Shift+Cmd+Z, Shift+V, Shift+E, Shift+F, Shift+Cmd+E, ?), which `panels/keys.rs` answers by doing what the palette does
for the entry (`palette::act`), so a key, the palette and its button never do different things; a test holds every
key to one egui reads, and no two entries to the same. `keys::dialog` lists them with the keys that move about
(`MOVING`). The keys that move about are `app.rs`'s: the arrows (a section, a track), Enter and Delete (a cell), and
Escape, which lets go of the control that has the keyboard, then closes the window on top (`View::close_top`: the one
opened last, as `View::note_opened` keeps them in the order they opened, once a frame), then lets go of the track. None of them is taken while a field is typed in, and Space, Enter and the arrows are left to a
control that has the keyboard (egui presses a focused control on Space or Enter, and the knob and the fader move on
the arrows). The painted controls say what they are to AccessKit (`widgets::accessible`: a button, a toggle, a slider
with its value) and draw a ring while they have the keyboard, as round as they are; whatever else has it, egui's own
controls and every area that takes a click, gets the same ring from `widgets::focus_ring`, which the app draws once a
frame after the rest, on the control's own layer and cut to what of it shows. eframe's `accesskit` gives them to the system's screen
reader, and its `web_screen_reader` has a page speak what has the keyboard when **Speak what has the keyboard** is on
(`View::speak`, kept in the settings). Cmd or Ctrl+K, or Cmd+P, opens the
command palette (`panels/palette.rs`) from anywhere, a field being typed in too. Its actions are `ludwie-intent`'s
catalogue (`catalogue::ENTRIES`: each action's id, its name, the words it is also found by, where it lives and its
key), and the palette maps each id to what it does (`run_of`); a test holds it to every entry and every dock tab, so
an action or a tab added without the other fails. As the words change, the palette asks which actions they find
(`Backend::find`), and until the answer for those words comes, shows what they find by name (`Finder::find` without
a model). The answer ranks by name and by meaning, with the embedding model once it is there
([0011](../design/0011-meaning-on-device.md)). A server answers it (`GET /api/find`, `Host::find`), its session
holding the model (`ludwie_session::meaning`, which downloads it the first time it is asked). The demo answers on
the studio's own thread (`mock::meaning`), since a search takes microseconds and its engine may be rendering for
seconds: in the app with the session's model, in a page with the site's copy (`studio/models/`, which
`cargo xtask site --sounds` makes), which the page fetches the first time. Words found by name before the model came
are answered again once it has: the demo answers them again itself, and the palette asks a server again, a second
apart, for up to a minute after they were typed. The answer also holds the changes made to the song that the words
find (`Answer::done`, `ludwie_intent::find_among` over the state's `history`, the edits `go_back` can reach). They
are found by name and by meaning like the actions, once the words that only ask to go back are taken out, and the
palette lists them after the actions as Go back to before rows, which send `go_back`. The search fields of genres
(New song's cards, Change the genre, a track written in a style) and of sounds (a track's sound, the script's sounds)
find by their words themselves at once, and ask the engine what it finds by meaning too (`View::search`, `GET
/api/search`, `ludwie_intent::search`), whose answer adds the names near what the words mean under **near what you
mean**. The answer holds what the words
ask of the song, too (`Answer::proposed`, `ludwie_intent::ask::propose` on the state the engine has, built for both by
`ludwie_intent::answer`, which first reads a word typed with a slip as the word meant, `ludwie_intent::typos`,
never an English word, by SCOWL's list of them, and says so in `Answer::read_as`): each reading a proposal with what it says it does ("Increase guitar's drive from 20% to
95%"), what it does to each track, and its commands ([0013](../design/0013-requests.md)). A question about the song
("what's the bass volume", `ludwie_intent::asking`) is answered from the state instead (`Answer::told`,
`ludwie_intent::tell`), and the palette shows the answers first, as rows that send nothing; it proposes no change
unless it says something is too much or too little ("is the bass too loud"). Where the readings propose nothing for
two words or more and the rules answer nothing (`Answer::for_the_model`), the request model reads them, a question as
well as a request (`ludwie_session::meaning::ask_model`, [0014](../design/0014-request-model.md)), and what it reads
goes in the answer as the readings' and the rules' do (`Answer::take`): a question (its `ask` tool) answered by `tell`
from the question its call says again, a change proposed by the readings from the request it says again. A thread of
its own downloads the model the first time, reads the latest words it was asked about, and keeps what it read. Until it has read them, the answer says it is `reading`, and the palette
shows Reading your words… and asks again (`Palette::ask_again`, every 0.3 s for up to 20 s). What it read is proposed
as a request is, each proposal marked `by_model`. The demo asks it in the app, and has none in a page. The palette
lists the proposals first, under What your words ask, and a history row a reading already goes back to before is left
out. Its microphone (`Palette::listen_or_stop`, `Palette::listening`) records the default input
(`audio::record::Hearing`: cpal in the app, the recorder's worklet in a page) until a pause of 1.2 s after speech, a
level above 0.02, or for 15 s at most, and sends the WAV file of it to be heard (`Backend::hear`: `POST /api/hear` to a
server, `ludwie_session::hearing` on a thread of its own in the app's demo; a page's demo has no microphone,
`Backend::can_hear`). The words come back as `Event::Heard`, put right where ludwie knows better, and are typed in as
if they were typed (`Palette::said`) ([0015](../design/0015-spoken-requests.md)). Until the input opens, the palette
says Opening the microphone… rather than Listening…, since what is said before it hears is lost, and its 15 s begin
when it opens. `site/tests/palette.spec.mjs` says a clip to it in Chromium through the plan's `palette` and
`palette:say` steps, and reads what it shows (`palette: ...`). A proposal's row is
known by what it says (`do:` and its words), and does its commands only while the answer is for the words typed
(`Palette::run`). Edits go as one `together`, which the history records as one change named for what the row said,
and which the studio shows at once, each edit as it shows it alone (`edits::apply`). Undo, redo and going back go as
they are, each its own step (`commands_of`), as many as the state says there are (`undo_steps`, `redo_steps`). Enter does the action highlighted as the
palette was last drawn, and an action picked with the arrows stays picked as an answer by meaning ranks the list anew.

The menus are built of `widgets::menu_title` (what the menu acts on, and what that is, faint), `menu_group` (the
name of a group of items, in small faint capitals) and `menu_item` (an item with the key that does it too, faint on
the right), so that a long menu reads as a few short ones.

## State, commands and optimism

`Studio` keeps three copies of the server's state:

- `state`, what is on screen;
- `server`, the last state the server sent, without local edits, to fall back on when an edit is refused;
- `pending`, the newest state from the server, held back while something might be overwritten by it.

Every frame, the panels draw from `state` and push `Command`s into `out`. `flush` sends them, and for the edits it
can predict (tempo, key, swing, progressions, sections, layers, drum steps and patterns, parts, mix) it first applies
them to `state` itself with `edits::apply`, the same logic the mock uses, so a click in the sequencer shows at once
instead of after a round trip and a render. When the reply comes back refused, the song falls back to `server`.

A new state from the long poll goes into `pending` and is applied only when it is safe: not while the user drags
something (a fader, a section, a painted row of steps), and not while an edit is in flight or the state is older than
a reply already received (`Reply.version`), for up to 3 s. Without this, a long poll answering between a click and
its reply would flash the old value back.

The script editor follows the same idea: while its text has unsaved edits, new states do not replace it; it follows
the song's script again once a run succeeds.

## The connection

`net::Remote` runs one long poll at a time: `GET /api/state` first, then `?since=<last version>`, with a 45 s client
timeout against the server's 20 s. Each answer schedules the next. On failure it backs off 1, 2, 3, then 5 s, shows
`Cannot reach ludwie at ...` with how to start one (`ludwie serve`, or `cargo run --release -p ludwie-cli --
serve` in a checkout), Retry and Use the demo, and forgets its version and sound list, since a
restarted server starts counting again. After the first state it asks once for `/api/sounds` and `/api/hello` (and for
`/api/hello` again when a state says the ears have finished loading), and for `/api/reference` when the reference
window opens.

`ehttp` runs requests on threads natively and with `fetch` in the browser, delivering results through a channel and
asking egui to repaint. Natively the server's address comes from the argument, `LUDWIE_SERVER` or
`http://127.0.0.1:7878`; on the web it is the page's own origin, or `?server=` in the URL, or the mock with `?mock`.

The native window has no way to send a token. `ludwie studio` runs its own server without one; to use a
token-protected ludwie, open it in a browser with `?token=`, which sets the cookie every later request carries.

What the window does on its own computer goes through `Native`, which `ludwie studio` passes to `run_native`
(`connect::FromTheStudio` in `ludwie-cli`): reading the assistants' configurations and connecting one, on a thread of
its own so that a slow `claude mcp add` does not stop the window, keeping the answer about usage statistics that the
tour's last card asks for ([privacy](../guide/privacy.md)), and the updater (`update.rs`), whose state the studio
reads each frame and repaints for while it downloads ([updates](../guide/updates.md)). None of it goes over HTTP, so neither a page in a
browser nor anything else that reaches the server can change those configurations; the web studio, which has no
`Native`, lists the `ludwie connect` commands instead.

## Playback

When a new render arrives (`render.version` changed), the player loads it:

- **Native** (`audio/native.rs`): fetches the 24-bit WAV (`/api/audio/<version>.wav`), decodes it with hound, and
  plays it through a rodio source that reads shared atomics for play, seek, loop region, position and volume, so the
  UI thread never blocks the audio thread. Play and pause ramp the gain over about 5 ms so they never click. The
  output device is opened once, when the window starts; if that fails the status bar shows `audio: no audio output:
  ...`.
- **Web** (`audio/web.rs`): Web Audio. The render is decoded once into an `AudioBuffer` and played by a buffer source
  through a gain; the playhead is where the source started plus the audio clock's time since, through the loop. A seek
  starts a source again, fading in over the one before; so does a window of the live mix, written into the buffer
  with a 5 ms fade at each end.

A new render of the same song keeps the playback position (and the loop region, which the studio sets
separately), so you can listen to a section while you edit it and hear each change land in place.

## Recording

The Record window (`panels/record.rs`) records a [take](../guide/samples.md#takes), holds it while the person plays it
back (`take::preview`, the song with the take in it, through a player of the window's own) or records it again, and
sends the one they keep to `POST /api/takes`, in the app and in a browser alike. In the demo it goes to the engine
(`ludwie_api::Listen::Take` with the WAV), recorded over the render the player holds, and is kept in memory like
the recordings below.

**Add a recording** (`panels/import.rs`, the **+** after the record button) holds a recording of the person's own,
chosen (`pick::Want::Recording`) or dropped anywhere on the studio (`pick::read_dropped`, unless Publish is open and
waiting for artwork), and sends it as a take, to `POST /api/takes` like the Record window's (the demo's engine sniffs
its kind from its bytes), or hands it to the auto-sampler (`Listen` with `sample`, its `sections` and `every`). As
soon as it holds one it sends it to be heard (`Import::next_to_hear`, `/api/analyze` or the demo's
`Listen::Analyze` with `recording`), one at a time: what was heard comes back to the window that asked
(`Import::wants`, by the file's name) rather than opening the window of what ludwie hears. The answer after it is
the window's by its name, `hear_recording`, which the app gives the answer to the window's own request and the demo's
engine answers as (`Listen::what`), so another analysis that ends first is never taken for it
(`Import::hearing_answered`). Each
recording held is counted, so that what comes of one held before stays in the window unshown, and one chosen while
another is heard goes once that one is answered. The window draws its sections over its `waveform` with its `phrases` marked, each played
from the recording ludwie kept (`/api/listened/`) or, in the demo, the file itself. A drag across the waveform
chooses a span to sample by hand (`Import::chosen`, through `Pick`): `snapped` puts its ends on the recording's bar
lines, or its beats under a bar (free with Alt held), a drag from an edge moves that edge, a click inside it plays it
round and round (`Player::set_loop`), and every way sends it (`start` and `end`; `Listen::span`, `Upload::span`,
`Offer::span`), the sampler cutting there (`sampler::Options::span`); the Sample window keeps what was
heard in the recording it offers pieces of, for its timeline. The ways are cards, and where and how often are chips. Its search of the free libraries
(`Backend::search_library`: `/api/library/search`, or in the demo ludwie's site, as the demo's sampler asks it)
lists `LibraryHit`s, each heard in a player of the window's own (`Import::hear`: a browser plays its URL; the app
fetches it and decodes it as ludwie does before it plays, so nothing heard before plays meanwhile, and the window
says why one could not play). One chosen is fetched, to be heard as a file chosen is; with a ludwie it is added by
its id (`add_take` or `sample_song` with `library:<id>`, which ludwie downloads and credits), and the demo hands the
engine its record (`found`) with its audio, which credits it. **Choose its phrases →** asks for the auto-sampler's
pieces instead (`sample_pieces` by id, or `/api/sample/pieces` with the file, `kinds` `phrase`; **Choose its pieces
→**, of the Pieces of it card, every kind) and opens the Sample window
(`import::pieces`), which shows the state's `pieces` once the answer to that request has come (the offer ludwie held
before is the last recording's): each heard as it was cut and treated from `/api/pieces/`, ticked, drawn again
(`redraw_pieces`) and put in the song (`keep_pieces`). In the demo the engine offers them
(`ludwie_api::Listen::SamplePieces` with the file), each piece in the state as a small MP3 in its URL
(`listen::mp3_url`), which the app decodes, and a browser plays as a `blob:` URL: the site's policy plays media from
those only (`media-src 'self' blob:`). A take's **Trim...**, in its
track's menu in the arrangement, opens a window of the same file that sends `trim_take` with the track's `seconds`
for its range.

A take an assistant asks for (`request_take`) is the state's `take_request`. A new one that waits opens the window
set up for it (`Record::asked`), and the take kept for it, or the notes played, carry its id (`request` in the take's
query, in `add_notes`), so that ludwie marks it taken with its answer, which `wait_for_take` returns to the
assistant. Not now sends `cancel_take_request`. A web studio opened at `?record=<id>`, the link the assistant gives,
opens on the Record window.

What a take is lives in `audio/take.rs`, for both:

- **What it is.** What to record and what plays meanwhile (`Plan`), and the take (`Take`).
- **What plays and what is kept.** What the output plays (`fill`), and the take cut where it starts (`cut`), as a
  float WAV (`wav`).
- **What went wrong.** How often the input fell silent in it (`hushed`).

`audio/record.rs` records in the app; `web_record.rs` takes its name in the browser, with the same API.

`audio/record.rs` opens two cpal streams of its own. The player is paused meanwhile.

- **The output** plays the latest render from the count-in on, resampled to the device's rate, with a click on every
  beat of the count-in, and of the take too when asked (`fill`, a plain function the tests read).
- **The input** sends the chosen channels to the window in chunks, and its loudest sample to the meter.

While the window is open and nothing records, a `Listener` keeps the input open for the meter alone, and closes it
when a take starts, since some systems give a device to one stream at a time.

Each stream's timestamps give its own latency: playback minus callback says when what the output plays is heard,
callback minus capture when what the input hears was captured. A host's streams need not share a clock's origin, so
the two are related through the system clock read in each callback. Of those estimates the earliest wins (a callback
runs late, never early), after the first four, while the streams settle. The take is cut from where the section's
downbeat was heard, plus the window's **Latency** for what the devices do not report (`cut`). It goes as a 32-bit
float WAV at the input's rate.

What the devices do not report can be large. On macOS cpal counts a device's buffer, latency and safety offset, but not
its streams' latency (`kAudioStreamPropertyLatency`), where the built-in speakers and microphone report their
processing: on a MacBook Pro, 14.5 ms and 50 ms. A take recorded through them landed 44 ms late; the reported figures
would have made it 20 ms early. Since only a measurement gets it right, **Measure** measures:

- **The clicks.** `Plan::measure` plays eight clicks (`audio/latency.rs`, a few cycles at 3 kHz) unevenly apart, with
  no count-in and no offset, and `Recorder::lateness` cuts what the input heard exactly as a take is cut.
- **Finding them.** `lateness` high-passes the recording at 1 kHz. The lag from -100 to +600 ms where at least five
  clicks line up with something loud, scored by the quietest of the five, gives where to look; the first arrival
  near each click (the sound straight from the speaker, not a louder echo) gives its lateness.
- **Being sure.** At least five clicks must stand four times above the room's noise and land within 1.5 ms of their
  middle, and the answer is the middle one's. Otherwise the window says why.
- **The result.** The window sets **Latency** to what it found, and says through which output and input. A MIDI take
  has a Latency of its own: a loop through the microphone also counts the input's latency, which a key pressed does
  not have.

The tests play the clicks through a simulated speaker and room: band limiting, echoes louder than the direct sound, a
reverberant tail, noise, hum, clipping, lost clicks and a bang. Through a MacBook Pro's speakers and microphone it
found 45 ms twice, and a take recorded then landed within half a millisecond of the song.

A stream's dropped buffer (`Xrun`), or a route that changed under it, does not end a take: the window says how often
the take dropped audio. Any other stream error ends it.

A MIDI input (midir) records in place of an audio input:

- **Timing.** Each note on and off is stamped with the system clock as it arrives, so it lines up with the song by the
  same estimate of when the output's first frame was heard.
- **The guide tone.** The messages also go to the output stream, where a small guide (`Guide`, a sine and a little of
  its octave, up to sixteen voices) plays them for a keyboard that has no sound of its own.
- **The notes.** At the end, `pair` matches each note on to its off. A note on a pitch already sounding ends the one
  before, and a note still held at the stop ends there.
- **Sending them.** The window puts the notes on the chosen grid in beats and sends them as `add_notes`, which makes
  a part of them.

A take that fell silent to the bit for 50 ms or more between sounds (`hushed`) says so with ludwie's answer. A
microphone or a line in always hears some noise, so that is the input muted or gated, as the processing a system does
to a microphone for calls does. Frames a browser lost, which `Captured` fills with silence, are dropouts, not that. A
measurement that fails on such an input says the same.

### In the browser

`audio/web_record.rs` records with Web Audio, on one clock:

- **The song.** It is the render's WAV, which the window fetches for the take (`record::song`). `render_mix` fills it
  in a buffer at the audio context's rate, with the count-in and its click, as `fill` does natively. An
  `AudioBufferSourceNode` starts it at a set time on the context's clock, a quarter of a second after the input
  listens.
- **The input.** `getUserMedia` asks for the chosen input with the browser's echo cancelling, noise suppression and
  gain control off. It goes to an AudioWorklet (`record-worklet.js`, which trunk copies beside the page). The worklet
  hands the page about 43 ms at a time, each chunk stamped with the context frame its first sample reached the
  worklet in. `Captured` puts the chunks together, with silence for frames that went missing, each a dropout.
  Told to stop, the worklet hands over what it still holds and says it is done; the window waits for that, three
  seconds at most (a busy page takes a frame or two), before it cuts the take, which then says the browser held back
  its last moment.
- **Where the take starts.** It is arithmetic (`take_starts`): when its downbeat was to play, plus what the browser
  reports of the output's latency (`baseLatency`, `outputLatency`) and the input's (the track's `latency`), plus the
  window's Latency.
- **A MIDI keyboard.** Web MIDI (`requestMIDIAccess`) gives the keyboards once the page may use them. Where the
  browser says it was allowed before (`permissions.query`), the window lists them without asking; otherwise it offers
  to ask. A message is stamped where it arrived (`timeStamp`, on the page's clock), however late the page handles
  it; Chromium stamps a real keyboard's 0, so then `key_time` takes when the page heard it. `heard_at_stamp` puts it
  where the song was heard then, from the output's reading (`getOutputTimestamp`: the context time the output was
  playing, and when). `pair` makes the notes, as natively. The guide tone is an oscillator a key (`Voices`: a key
  pressed again starts over, sixteen at most). A CoreMIDI keyboard playing every half second, recorded in Chromium
  on a MacBook Pro, came out a beat apart to within 12 ms.

Browsers report little of their latency. Chromium on a MacBook Pro reported 8.5 ms (5.8 ms of `baseLatency`, an
`outputLatency` of 0, and 2.7 ms on the input), and takes landed 60 ms late. **Measure** works as natively, through
`Recorder::lateness`.

On that Mac, Chromium's capture of the built-in microphone was processed even with all of its own processing off. A
tone from the speakers, whether the page played it or another app did, came in 30 dB down, with runs of silence up to
two thirds of a second. The app's capture of the same microphone had none. A take there has holes, and Measure cannot
hear its clicks. What did it was not pinned down; macOS's per-app Mic Mode on Voice Isolation does the same, so the
window says the input went silent and points there (`hushed`).

The unit tests run the browser's path natively, in 128-frame quanta: a song scheduled on the context's clock, heard,
recorded with a quantum lost, and cut on its downbeat to the frame; a measurement through it that finds an
unreported 0.18 s; and keys pressed in time with what is heard, which come out on the beat. `site/tests/record.spec.mjs` records in Chromium with a file for a microphone, against a ludwie
of its own. It drives a studio built with the `plan` feature (`cargo xtask web --plan`), which runs the scripted plan
in its page's `?plan=` and prints what the Record window says to the console. The tests check that:

- a take kept arrives, plays in the song and holds the microphone's tone;
- a take an assistant asks for opens the window, plays back, and goes to the assistant; or is turned down;
- Measure with an input that cannot hear the clicks says so;
- a keyboard the test plays itself (a Web MIDI of its own, before the page's scripts) makes a part, a note a beat;
- a browser without Web MIDI, a page blocked from it, and one blocked from the microphone say what to do.

## Choosing files

Where the studio wants a file (a song to open, a recording to listen to or remake, a release's cover), the person
chooses one on the studio's own computer, and the studio reads it into memory (`pick.rs`). Natively that is the
system's dialog (rfd); in a browser, a file input of the page's own (hidden, `data-ludwie-pick` naming what it is
for), which waits in the page until a file is chosen. What was chosen arrives through `pick::chosen`, which the app
reads each frame:

- **A song** goes as its text in `open_text`, which opens a blueprint.json (by the file's name) or runs a script; a
  file that is not text is no song, and a toast says so. An example song, chosen in the New song dialog's **From an
  example** (`Start::Example`), goes the same way: its script, from `ludwie_api::examples`, compiled into the
  studio.
- **A recording** waits in the New song dialog, **From a recording** (or made **From the microphone**, by the same
  `Hearing` the command palette listens with, up to a minute, as `from the microphone.wav`), for what to do with it
  (`WithRecording`): its
  button sends it, the file
  itself (a flip with `flip=true`, a rebuild with `rebuild=true`), to
  `POST /api/analyze` or `POST /api/remake`, named so that its extension says its format. ludwie decodes it in
  memory. What an analysis heard comes back as data beside the words (`Analyzed::heard`, which `Event::Listened`
  hands to the What ludwie hears window, `panels::hears`); ludwie keeps that recording, and the parts it took it
  apart into, in the session's folder until it analyzes another, and the window's second player plays them from
  `/api/listened/{id}/{track}`. The demo's engine sends what it heard with its answer too, and the window plays the
  file chosen (`Source::File`).
- **A cover** goes to `POST /api/release/artwork`, as a dropped one does.

So nothing the studio asks for is a path on the computer ludwie runs on, and a studio on another computer works
the same. Scripted runs open the dialogs (`pick:<song|audio|cover>`) and press the buttons (`listen:<analyze|remake>`,
and the What ludwie hears window's `hears:<play|pause>`);
`site/tests/files.spec.mjs` fills the page's file input as a person choosing a file would.

## The demo

`mock/` is the built-in demo: the ludwie engine itself, which makes, edits and renders the studio's songs as the
server does, kept in memory. In a page it runs in a Web Worker, `ludwie-engine` (`crates/ludwie-web`), which trunk
builds beside the studio; in the app, on a thread of its own. Both run `ludwie_session::host::Host`: a new song from
the composer, the API's edits (`ludwie_session::edit`, the server's own), undo and redo, and a render after every
change, judged with the meters and the theory (the ears do not run in a browser). A render takes about an eighth of
the time the song plays on the one thread a page has (a 4:48 house song in 36 s), so a new song first plays its first
16 bars, a few seconds after it is made, while the rest renders: its render's `url` is `PREVIEW_URL` meanwhile, which
the studio treats as older than the song. The studio sends where its playhead is, and whether it plays, with each
command (`Link::playhead`). While it plays, a change to the mix is heard by windows, as from a server (`Link::window`,
`Host::live_window`), and the render waits until the studio has stopped asking for them for 2.5 s (`Host::waits`),
since it would hold them up for seconds. Otherwise an edit to a song heard whole is heard where the person listens: the
engine hands over the last render with the twelve seconds from there rendered again with the edit (`Host::window`,
`render::render_window`), within a second, at the loudness of the render before, while the whole song renders again;
a song an edit made longer or shorter gets its first bars. The player swaps either in where it was playing.

The page and the worker trade messages of JSON and audio (`mock/engine.rs`): a command at a time goes out, and its
reply and the state after it come back; a render comes with its master, handed over rather than copied. A message
sent before the worker has loaded its WebAssembly would be lost, so the page holds its messages until the worker
first speaks.

Where the browser has cores to spare, the engine makes a render's tracks side by side, as the app does on threads
(`crates/ludwie-web/src/crew.rs`):
- It starts up to three copies of itself (`ludwie-engine_loader.js?crew`), as many as there are cores beyond the
  page's and its own.
- It shares out the tracks the render would make anew (`Host::to_make`), the costliest first to the copy with the
  least to make, with the audio they play. Each copy speaks first, as the engine does, before it is handed its share.
  A track that plays a sampled instrument (below) it makes itself: its files are the engine's alone, and playing
  samples costs little next to a synth.
  What a track costs is measured, not guessed (`render::track_cost`): half a second of a note of its patch at the
  octave it plays around, and half a second of noise through its effects, each once.
- The costliest track, when it is more than an even share of the work and a synth that plays its notes apart, is made
  in parts, one a copy (`render::part_bounds`, `track_part`), unless one part would still hold most of its work (as a
  chord held from one beat would, every part that it sounds in rendering it whole). Each copy renders the notes that sound in its stretch of
  the song and adds them up as a render does, so its part is the track there to the sample; the engine puts the parts
  together and runs the track's effects (`render::track_joined`).
- It keeps each track a copy posts back (`render::track_sound`, `Host::made`). The render that waited for them then
  only mixes, and comes out as it would have alone. A copy that has made its share stops, which gives back its memory.

A crew that fails leaves the engine to make the tracks itself, as it does on a phone, whose browser holds a page's
workers in the memory it gives the page, and when started as `ludwie-engine_loader.js?alone`. With a crew of three,
a four-minute deep-house song renders whole in about 19 s where the engine alone takes 29, synthwave in 20 where it
takes 30, and trap in 12 where it takes 16, each the same to the sample.

What needs a computer of one's own the demo turns down, and says so: takes, folders, files written, installing packs
(it plays [web editions](#the-demos-instruments) of them). Mutation
and evolution run in its engine as the server's do, without the ears: a worker has no threads, so the engine judges
one candidate a turn (`evolve::Stepwise`, `Host::step`), with the messages that came meanwhile between them, and the
state's `busy` says how many it has judged. A stop keeps the best judged so far; an edit meanwhile ends it. The
download button hands over the render as a file its engine writes in its Web Worker, where the
seconds a song takes to encode do not stop the page: FLAC at 16 bits, or the format the export menu asks for (`State`'s
`exports`, which lists for the demo what its engine can write). The menu's **Project file (.ludwie)** is the song
itself (`Host::project`), a zip named `.ludwie` (`PROJECT_EXTENSION`) so that a browser keeps it whole (Safari unpacks
a `.zip` it downloads): its blueprint and script, and the files it plays, which only the engine's memory holds, at
the paths the blueprint names them by (`samples/<role>/<whose>/<recording>/break.flac`, `takes/...`), each cut with
the recording it came from (`Found`) in the `.json` beside it, a scratch's take with what its record was cut from
(`take::Sources`) in the `.sources.json` beside it, and `credits.txt`. A cut is kept as 24-bit FLAC, and a
drum hit, cut as floats, as a 32-bit WAV. The release the page keeps (Publish's details, and the cover the page holds
as the file itself, `Mock::set_artwork`) goes in once something is given for it, as a song folder keeps one
(`publish::project_files`: `release.json`, naming `artwork.jpg` or `artwork.png` beside it). Opened in the demo again,
the engine hands the release back with its answer (`Host::take_opened_release`, `Heard::Release`). What a cover is and
Publish's preview of it are made in the engine too (`Heard::Artwork`, `ludwie_session::release::artwork`), since the
page leaves the engine's crates, and their JPEG decoder, to the worker. The app and the web studio ask ludwie for the
same file (`Backend::project_file`, `GET /api/project`, `App::project_file`): it packs the song from the files it plays
on its computer (`song::pack_song`, under `takes/` and `samples/`, each with what it was cut from beside it), leaves
Apple loops and a pack's files where they are (`Packed::theirs`, said in `X-Ludwie-Note`), and the app's save dialog
keeps it (`keep::deliver`). On a Mac the file saved then shows as its name (`ludwie_macos::hide_extension`) and by the
cover it carries as its icon (`publish::project_cover`, `ludwie_macos::set_icon`: `NSWorkspace
setIcon:forFile:options:`). ludwie opens the project (`song::unpack_project`, from `load` or
`POST /api/project`, which the studio sends a chosen `.ludwie` or `.zip` to, `ludwie_api::is_project`) into a song
folder of its own; a song's paths that
name no file of its own (`find_moved`) are read in its folder, so the samples play from there. A `blueprint.json` the
app's dialog chose beside the files it plays, as an unpacked project's is, goes as a project too (`Picked::as_project`):
the studio reads those files, which ludwie on another computer could not. A recording chosen to listen to goes to
the engine as the file itself (`ludwie_api::Listen` with its bytes, the worker's `listen` message), which does with
it what the app does with one the studio sends (`ludwie_session::listen`, shared with the server): **Only say what
ludwie hears** hears it, **Remake it as** reworks it, **Flip it into** flips it and **Rebuild it on** rebuilds it
(without the ears, on its drum habits and its chords), **Sample its vocals into the
song** samples them, and **Put the song's drums in its groove** does that. Until the answer comes, the dialog shows what the server's busy line
says (`State::busy`, with `progress`): the server's `App::listening` puts each step there (taking the recording apart
with the stems' progress, listening to it, sampling it, remaking it) while no job holds the line, and clears it after
unless a job has taken it since, as the render a change starts does. The busy line offers to cancel only a job
(`State::cancellable`), since a step of listening runs to its end. An answer that changed the song closes the
dialog (`View::listened`), and the toast every answer gets shows its first line. A take recorded in the Record window goes the same way and joins
the song, where `assess_voice` hears how it is sung, `transcribe_drums` turns it into the drum lanes,
`transcribe_take` into a part's notes, and `tune` tunes it. A pitch check is the engine's as well: it makes the check
(`request_pitch_check`) and hears the answers (`ludwie_api::Listen::PitchCheck`), and the voice it hears tunes the
takes after it (`ludwie_session::edit::tune`, shared with the server). What it
keeps of a recording (the rework's whole recording, a flip's pieces, the sampled phrases, a take) is kept in memory
under `demo:takes/` (`take::IN_MEMORY`), and goes in the project the page saves under `takes/`. A project it saved
opens in it again (`ludwie_api::Listen::OpenProject`, `Host::open_project`): `ludwie::song::read_project` reads
the zip into memory as `unpack_project` would unpack it, and each recording the song plays is held again as
`demo:<its path in the zip>`, with what it was cut from and what a take credits. A command that names a path is
answered that the demo opens no paths. Scripts, opened songs and every edit are the engine's, as in the studio.

```sh
cargo run -p ludwie-ui -- --mock          # the native studio on the demo song
LUDWIE_MOCK=1 cargo run -p ludwie-ui
```

On the web, `?mock` in the URL does the same.

### A phone with the demo

A phone plays along with the demo through the site's relay (`site/worker/room.js`): the demo's **Play from a phone**
joins a room, named with 128 random bits kept in the tab's `sessionStorage` (a reload keeps it), as its host, and shows
the phone's page on the site, `/phone/?room=<name>`, as a QR code. The page is the one `ludwie serve` serves to a
phone ([Server, sessions and MCP](server.md#the-phones-page)); with `?room=` it sends each request as a message
`{id, method, path, body}` through the room. `mock/phone.rs` answers them as the server's `phone.rs` does: the song and
the clock from the demo's state and the transport the studio reports, each lane's hit, the keys' notes and a record
rendered by the engine (`ludwie_session::host::Host::sound`, a message of their own to the worker) and kept as WAV
files for the song's version, and a take sent to the engine as a command of its own name, whose answer goes to the
phone and to the person as a toast. A sound goes back as a binary message: the phone's id, the request's, and the WAV.

### The demo's samples

A song built on samples is built on them in the demo too: one of a genre that is by default (hip hop, trip-hop,
boom bap, lo-fi, jungle, big beat, filter house), or one asked to be (`sampled`, `sample_search`). Making it starts a job,
`mock/sample.rs`, that gathers what the genre samples, as the engine's genre info says (`GenreInfo::sampling`): a
phrase, and a drum break or a texture where the genre has them. For each it tries the genre's searches in an order the
song picks ("disco", "gospel choir", "funk drum break"; the phrase's searched for the words asked instead), takes the
recordings of a length the role takes under CC0 or CC BY, and fetches one, a loop or a whole song. The page only finds
and fetches: it hands the engine the file's bytes (`Link::recording`), and the engine, in its Web Worker, cuts it as
ludwie cuts one (`Host::sample`, `sampling::cut`): it decodes the file, finds its beat grid, and cuts the phrase out
of the two bars of its harmonic sections that are loudest (the demo has no ears to choose by), with their key and
chords, or the break with its own hits, or sixteen seconds of texture, and keeps the cuts in memory. A recording it can
cut nothing from it turns down, and the page tries the next; one is stretched, sped up or chopped into the genre's tempo as
the app does it, with the same stretcher (`sampling::meets`, `LoopPart::retime`). The song is made from what was kept as the server makes one from the samples it
gathered (see [Songs built on samples](../guide/online-samples.md#songs-built-on-samples)), and the log gives each
sample's full credit with the links.

The demo asks the site, never the libraries: `samples/search?q=…` and `samples/audio/…`, relative to the
page. The site's Worker answers those (see [Privacy](../guide/privacy.md#the-website)). Natively,
`LUDWIE_DEMO_SAMPLES` names an address, such as the local site's:

```sh
cd site && node tests/serve.mjs &          # its /studio/samples/ asks Openverse and the libraries live
LUDWIE_DEMO_SAMPLES=http://127.0.0.1:4321/studio/samples cargo run -p ludwie-ui -- --mock
```

### The demo's instruments

A browser has no folder to install packs in, so the demo plays web editions of them, which the site serves from
`/studio/packs/` (`cargo xtask site --sounds`, `ludwie-packs web`, `crates/ludwie-packs/src/web.rs`): the
Salamander piano, a Wurlitzer and a CP-80, the upright piano, the organ, the strings, brass, flute, harp, mallets, sax
and hand percussion of VSCO 2 and VCSL, the guitars and basses, the choir, the acoustic kit, the TR-808 and TR-707,
uzu's kit and FreePats' synthesizer percussion, 99 instruments in 25 MB, from packs the site may pass on (CC0, public
domain, CC BY; their credits in `/studio/packs/CREDITS.txt`). A song asks for a Rhodes most of all, and jRhodes'
samples may not be passed on for others to use, so the Wurlitzer answers for it; the TR-909's licence forbids passing
its samples on too, so the demo synthesizes the 909, as it does any kit it lacks. Of each instrument an edition keeps what a browser can fetch and hold
for a song: one velocity layer (two of a keyboard and of a drum), the first round robin, a root every three semitones
with its keys reaching halfway to the next, and four to six seconds of each note (two of a drum hit; a note that loops
keeps its loop), as Ogg Vorbis. Its index is a pack's like any other.

The engine fetches `packs/index.json` and each pack's index before it first speaks, so the first song already draws
their instruments, and hands each to `ludwie_packs::provide`: from then on they resolve as installed ones do. Before
it renders, it asks which files the song's instruments play that it has not got (`Host::instruments`,
`ludwie_packs::wanted`), fetches them all at once, decodes each into the packs' cache, where it stays
(`ludwie_packs::provide_file`), and renders once they are in; the browser keeps them for the next visit. A song of
a few instruments fetches 1 to 4 MB. A page served without them (`cargo xtask site` without `--sounds`, or
`trunk serve`) plays the synthesized sounds, as the demo did before.

Beside them the site serves the fuller editions of the same packs from `/studio/packs-more/` (`WEB_MORE` in
`xtask/src/site.rs`): every instrument of VSCO 2, VCSL, FreePats, the E-Pianos and the acoustic kit, the Splendid
grand and the light piano, 163 instruments in all against the 99 the demo starts with, and the electric guitar, the
two basses and the voice again. With them come the rest of the app's default packs that the site may pass on, which
the demo does not start with: Sonic Pi's samples, body percussion, the steel pan, the solo cello, the erhu, the
glitch kits and the sound effects, 59 instruments more (438 files, 12 MB). These editions keep up to three takes of each hit (`--takes 3`: round robins, else the takes a pack
plays by chance), played in turn as the pack plays them, where the start keeps one: after the first song the acoustic
kit, the guitar and the basses play a recording of their own at each hit, as the app plays them, rather than one
recording at every hit, which is what a cheap sampled instrument sounds like. The engine fetches them once its
first song has rendered (`more` in `crates/ludwie-web/src/worker.rs`), one pack's index after another, and hands
each to `ludwie_packs::provide` in place of the smaller pack of its name: the songs after the first draw on them, and
the demo starts as quickly as before. Their files come as a song plays them. The engine tells the page how many
instruments it has (`{"library": {"instruments"}}`), which Infinite Radio's page shows on its genres' row, and once
all are in, its sounds again (`{"sounds"}`) for the studio's lists. The TR-909, jRhodes, Dirt-Samples,
tidal-drum-machines and the mridangam stay out: their licences forbid passing them on, give no terms, or ask for
share-alike.

## Scripted runs

`LUDWIE_UI_PLAN` drives the native window from a list of steps separated by `;`, so a change to the UI can be
checked, screenshotted and repeated without a person at the screen:

```sh
LUDWIE_UI_PLAN='wait:4;shot:/tmp/a.png;tab:mixer;play;wait:2;shot:/tmp/b.png;exit' cargo run -p ludwie-ui -- --mock
```

The steps: `wait:<s>`, `tab:<name>`, `section:<i>`, `play`, `pause`, `seek:<s>`, `newsong`, `close`,
`tour[:<step>]`, `assistants` (the Connect an assistant dialog), `publish` (the Publish dialog), `radio` (the Infinite
Radio window), `cmd:<command JSON>`,
`size:<w>,<h>`, `look:<dark|light|system>` (the look, as the Look menu chooses it), `theme:<name>` (a theme added,
worn), `script:<code>`
(into the editor, `\n` for a newline and `%3B` for `;`), `run`, `reference`, `audiopath:<file>`, `shot:<file.png>`
(the window as rendered), `exit`, and synthetic pointer input in points: `move:x,y`, `click:x,y`, `rclick:x,y`,
`drag:x1,y1,x2,y2`, `sdrag:x1,y1,x2,y2` (with shift). A scripted run starts the first-run tour only when a `tour` step
asks for it, so that the screenshots of other steps do not have its card in them.

## Building

Natively, the studio is part of the `ludwie` binary (the `studio` feature, on by default) and of `ludwie-ui`. For
the web, trunk builds it into `crates/ludwie-ui/dist`:

```sh
cargo xtask web                       # trunk build --release, with relative asset URLs
```

`Trunk.toml` builds `index.html` with relative URLs (`public_url = "./"`), so the same `dist` works at `/` of any
ludwie and from a static file server, and hashes file names so a browser never runs a stale build.

The studio draws itself on a canvas, so there is no page to render ahead on a server. While its program arrives
(about 3 MB compressed, 10 MB unpacked), `index.html` draws the studio's outline itself, in HTML and CSS: the transport,
the toolbar, the arrangement, the dock, the inspector and the status line where the studio puts them, in the look its
settings keep in the page's local storage, with a meter of how much of the program has arrived. The page counts the
program as it arrives, unpacked, against how large it is unpacked, which `cargo xtask web` writes into the page
(`data-bytes`), as a server that compresses it, as the site and ludwie both do, does not say. The program itself goes
to the browser as it came, so the browser can keep it compiled for the next visit. `start_web` takes the outline away
once the studio runs. If the program does not arrive or the studio cannot start, the outline says why, and the page
links to [Troubleshooting](../guide/troubleshooting.md#the-studio-in-a-browser-does-not-start). CI runs clippy
for `wasm32-unknown-unknown` separately, because the native clippy run never sees the code behind
`cfg(target_arch = "wasm32")`. Preferences (the open tab, volume, the Variations and Improve settings) persist through eframe:
natively in `ludwie-studio/app.ron` under the platform's data folder, on the web in local storage.
