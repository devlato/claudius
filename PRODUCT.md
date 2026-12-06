# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Rust only. The studio, in the app on Mac, Windows and Linux and in the browser (the web demo), is one egui app,
`crates/ludwie-ui`, compiled natively and to WebAssembly. It draws every pixel itself, with egui's painter
([0008 egui for native and web](docs/src/design/0008-egui.md)). There is no HTML, CSS or DOM in it, and none is to be
added:

- no webview, no web framework and no JavaScript UI (`deny.toml` bans Tauri, wry, Dioxus, Leptos, Yew and their kin);
- no page made to do what the studio can do;
- no sketch or mockup of a screen in HTML: sketches are drawn in egui too.

Design work lands as Rust: colours as swatches in `theme.rs`, parts as functions in `widgets.rs`, layout in the
panels (`crates/ludwie-ui/src/panels/`), drawing with egui's shapes. The design skills in `.claude/skills/` are
written mostly for the web; `.claude/skills/ui-design` says how their advice turns into egui, and which of their
tools do not apply here.

Three pages outside the studio are plain HTML, CSS and JavaScript, and stay as they are: the landing page
(`site/index.html`), the Infinite Radio page (`site/radio/`) and the page a phone plays along on
(`crates/ludwie-server/src/phone/`). Nothing of the studio moves into them.

## Users

- People who make music on a computer: some have never made a song, others are producers and musicians who know a
  DAW. They start a song in a genre or from a recording they love, change its parts, record a voice or a guitar over
  it, and finish it.
- Their assistants (Claude, ChatGPT, Codex, Cursor), which make and change songs through ludwie's MCP tools while
  the person watches the studio and hears each change.

## Product Purpose

ludwie makes music the way a producer does in a DAW: it picks real sounds, writes drums, bass, chords and melodies
with music theory, arranges them into a song with builds and drops, mixes and masters it, listens to the result with
a critic, and changes what it does not like. The studio is where a person sees all of it and changes any of it,
layer by layer. It succeeds when a person finishes a song they like, made of parts they can still change.

## Positioning

A beatmaker that listens to its own songs. Every render is judged by a critic with ears (meters, music theory and an
audio model) that says what to fix. Every sound is real audio, synthesized in code or recorded, never generated audio
or General MIDI. Every layer stays editable, and an assistant can do everything the studio can while the person
watches it happen.

## Operating Context

- The studio plays while it is changed: the playhead moves, the meters move, a new render lands where the person is
  listening, and jobs (a remake, a render, an analysis) run for seconds or minutes.
- It sits beside an assistant's chat or an editor as often as it fills the screen. Its window opens at 1600 × 1000
  points and goes down to 1100 × 680.
- In a browser it is the web demo (https://ludwie.com/studio/?mock): the same studio, with the engine in a
  Web Worker, on a desktop browser or a phone. A first visit downloads about 3 MB.

## Capabilities and Constraints

What the studio shows (`docs/src/engineering/ui.md`): the transport (play, the position, tempo, key, swing, the
score), the toolbar, three views of the song (the arrangement, the signal flow as lanes, the script), the inspector,
the dock (drums, instruments, notes, chords, mixer, sounds, log), the verdict, and the windows over it: New song, Add a
recording, Add a track, Publish, Record, Infinite Radio, and the command palette on Cmd+K.

What egui draws, which every look has to stay inside:

- flat fills, strokes, rounded rectangles, circles, paths and meshes, and egui's own soft shadows; no blur behind a
  surface, no filters, gradients only as meshes painted by hand;
- text from static font files, each weight a file of its own, cut down to the characters the studio shows, under the
  SIL Open Font License or a licence as open; no variable-font axes; icons from an icon font (Lucide now);
- motion as values eased from frame to frame, the studio repainting only while something moves.

What the studio holds to:

- two looks, dark and light, and the system's choice between them; themes are data (`themes.rs`: a look's colours
  named by role in a JSON file), so any look has to be expressible as a theme;
- text at 4.5:1 or more on every panel of both looks, which `theme.rs`'s tests check;
- the keyboard reaches everything, and whatever has the focus shows a ring (`widgets::focus_ring`); painted controls
  say what they are to screen readers through AccessKit;
- windows keep their size while what they hold changes: a list that grows scrolls in a space of its own;
- the browser's download stays small: one family of text and one icon font.

Each platform's ways, which are behaviour and never a different look:

- Everywhere: the media keys and the system's now playing, and a notification when a long job ends while another
  window is in front (`desktop.rs`).
- Mac: the window's buttons at the top left, in the studio's own title bar (`transport::window_buttons`); the title
  bar moves the window and zooms it on a double-click, as the system's setting says; Cmd in shortcuts.
- Windows: the window's buttons at the top right; Ctrl in shortcuts; Alt+F4 closes; the window snaps to the screen's
  halves and layouts as other Windows apps do.
- Linux: Ctrl in shortcuts; the window's buttons where the desktop puts them; the desktop's dark or light setting
  followed.
- Browser: the browser keeps its own keys, apart from Cmd+K and the studio's keys while the studio has the focus. On a
  canvas, text a person wants to copy, the page's zoom, finding in the page, typing in other scripts and screen readers
  each need deliberate care, since egui draws them itself.

## Brand Commitments

- The name: ludwie in text, lower case; the app is ludwie (its window, its installers, the Dock and the Start
  menu).
- The mark: the C (`crates/ludwie-ui/src/mark.rs`, the same numbers `cargo xtask icons` draws the icons with).
- Words in the interface are for people: short, plain English, never log output, never the word "server". What is
  not obvious gets a tooltip that links to the docs. The words the docs do not use (`docs/src/contributing/docs.md`)
  are not used in the interface either.
- One look of ludwie's own, the same on every platform: designed, not an assembly of a platform's native controls,
  and not a costume of studio hardware. Each platform's behaviour is respected, as listed above.
- The look is being chosen anew (23 November 2026). DESIGN.md records the direction once it is picked; until then,
  the incumbent is the studio as it draws itself now (`theme.rs`'s two looks, `widgets.rs`'s parts).

## Evidence on Hand

- The studio itself: `cargo run -p ludwie-ui -- --mock` opens it on the demo song, and the web demo is at
  https://ludwie.com/studio/?mock. Scripted runs take screenshots of it (`LUDWIE_UI_PLAN`,
  `docs/src/engineering/ui.md` § Scripted runs).
- Real content for any sketch: the demo song (house, seed 9: the tracks kick, clap, hat, ohat, shaker, perc, bass,
  chords, pad, lead and arp; the sections intro, groove, break, drop and outro), the example songs
  (`ludwie_api::examples`), and the names the engine gives songs.
- The site's pictures and songs (`site/assets/img/`, `site/audio/`).
- There are no testimonials, numbers of users, press or prices: none are to be made up.

## Product Principles

1. Every layer stays editable, and the studio shows how: nothing is a box a person cannot open.
2. Hearing comes first: what plays, what changed and what the critic heard are always within reach.
3. The keyboard and the assistant reach everything the pointer does.
4. A feature is never removed to fix it: it is made to work, then made easy to find where it is needed.
5. Plain words over jargon: a musical word is explained where someone new meets it.

## Accessibility & Inclusion

WCAG 2.2 AA as far as egui allows: text at 4.5:1 (checked by tests), a visible focus ring on everything the keyboard
reaches, AccessKit roles and values on the painted controls, and Speak what has the keyboard in the browser
(`View::speak`).
