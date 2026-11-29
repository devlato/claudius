---
name: ludwie-songs
description: >-
  Makes and edits songs with ludwie, a music producer that composes, arranges, mixes and masters music from real
  synthesized and sampled sounds and judges every render with a critic. Covers starting a song in a genre, writing
  beats, basslines, chords and melodies as Strudel-style patterns, arranging builds and drops, mixing, fixing what
  the critic finds, and saving the result. Use it whenever someone wants to make, change, improve or finish a song,
  beat or loop with ludwie, mentions its MCP tools (new_song, run_script, listen, mutate) or the ludwie
  command, or asks for house, techno, trap, lofi, drum and bass, synthwave or future bass music while ludwie is
  installed or connected.
---

# Making songs with ludwie

ludwie writes music the way a producer works in a DAW: drum lanes, a bass, chords, a lead, an arrangement with
builds and drops, a mix and a master. Every sound is real audio, synthesized in code or recorded (sample packs,
Apple Loops, the person's own files), never General MIDI. After each change it renders the song and a critic
judges it. You do the work; the person you make music with decides what sounds good.

## Find out how to reach it

- **MCP tools** (`new_song`, `get_song`, `run_script`, `listen` and the others, often shown with a `ludwie`
  prefix). Prefer these: the person hears every change in the ludwie studio while you work. If they say the
  studio does not show what you changed, call `version`: it says which ludwie you drive and whether their studio
  follows it. No `version` tool means you were set up with a ludwie before 0.11: ask them to connect you again from
  the studio (? menu, Connect an assistant) and restart you.
- **The `ludwie` command**, when you have a terminal but no tools. A song is a folder (`song.wav`, `song.rhai`,
  `blueprint.json`, `verdict.json`); [references/tools.md](references/tools.md) maps every tool to its command.
- **Neither**: ludwie is not installed or not connected. Installing takes `curl -fsSL
  https://github.com/devlato/claudius/releases/latest/download/install.sh | sh` (macOS, Linux) and `ludwie setup`;
  `ludwie connect` adds it to an assistant. If the ludwie-setup skill is available, it covers this in detail.

## The loop

1. **Get the brief.** Genre or mood, tempo feel, a song it should be like, how long. Ask one or two questions at
   most, pick sensible defaults for the rest, and say which you picked.
2. **Start.** When the person says what they want in a sentence ("a chill lo-fi beat around 80 bpm in D minor,
   minimal"), `make_song` with their words reads the genre (two joined, "trip hop with idm", fuse), the tempo, the
   key and how full or sparse it should be, makes the song, and says what it read: tell them, so they can correct it.
   A brief that names no genre gets the nearest one, said so, or an answer to ask them which. `new_song` with a genre
   (and seed, bpm, key if they matter) gives a complete, arranged song in 10 to 60 seconds; when the person names a
   style, an era or a scene rather than a genre ("90s rap", "west coast"), `find_genre` with their words answers the
   genres for it. A song built on samples (hip hop, trip-hop, boom bap, lo-fi, jungle, big beat and filter house are;
   any other genre with `sampled: true`, or `sample_search` naming a kind of record such as "70s soul") gathers a few
   first, a minute or two more. `complexity` says how layered it is: 0.8 to 1 for a full, layered or lush song (its
   harmony and lead doubled on second instruments, a counter-melody, a pad, more percussion), 0.1 to 0.3 for a sparse
   or minimal one; leave it out for the genre as written. A script that begins with `blank("<genre>")` builds one
   from your own patterns instead. Use the generator when the person wants a song; use patterns when they describe
   the parts.
3. **Listen.** Every edit through the tools renders and returns the verdict. On the command line, `ludwie script`
   and `ludwie render` write the folder and print the verdict.
4. **Change one thing**, from what the person says or from the verdict's "Fix first" list, then listen again. A
   render takes 10 to 60 seconds and a fix usually moves the score a point or less, so changing several things at
   once hides which one helped and which one hurt. With the studio open, `play` with the section you changed lets the
   person hear it there.
5. **Undo** a change that made it worse (`undo`; on the command line, go back to the previous folder), and tell the
   person you did. A change the person asked for, or one that serves the brief, can cost a little: under a point with
   no new issue is a matter of taste, so keep it and say what it cost. Undo it when it costs more or raises an issue.
6. **Save** when they're happy (`save`), and tell them where the folder is. On the command line, give `--out` a
   folder they know, such as `~/Music/ludwie`: by default songs go into `out/` in the current folder.

## Editing with scripts

A script runs against the song that is open and changes only what it names. `get_song` returns the whole song as a
script; running it unchanged changes nothing, which also makes it the best way to read a song before editing it.

Before your first script in a session, read the language reference from the installed ludwie (`script_reference`,
or `ludwie reference`): it always matches the version that runs your code. The essentials, with recipes, are in
[references/script.md](references/script.md).

```js
blank("house");
tempo(124);
key("A minor");
prog("A", "i VI III VII");
track("drums", s("bd*4, [~ cp]*2, [~ hh]*4"));
track("bass", chord("prog").root().struct("~ x ~ x").s("sub_bass"));
track("keys", chord("prog").struct("x ~ ~ x ~ ~ x ~").voicing().s("epiano").room(0.25));
form([sec("intro", 8, "drums keys"), sec("drop", 16, "*").impact(), sec("break", 8, "keys"), sec("drop", 16, "*")]);
```

- Several edits in a row: `run_script` with `listen: false`, then one `listen`.
- **Effects.** Every track, every bus and the master has a chain of effects, which `get_song` prints and a script
  sets whole: `fx(track, [...])`, `bus(name, [...])`, `master(#{ fx: [...] })`, and `send_fx()` for the reverb and
  delay the sends feed. A `parallel` effect runs chains side by side, each at its own `amount`; `mix(track, #{ bus })`
  groups tracks on a bus of your own. That is how a song gets layers of production: parallel compression and
  saturation, a glue bus, a filtered copy of a sound, a reverb only one section has. The settings and examples are in
  [references/script.md](references/script.md). `graph` describes the whole signal flow in words, which is the
  quickest way to see what a track goes through before changing it, and what the person sees in the studio's Graph
  tab.
- **Drum steps.** A drum lane's step can do what a drum machine's trig does: `trig(lane, step, #{ ... })` gives it a
  chance (`prob`), a condition (`cond: "1:2"`, `"last"` for the bar before the next section), a ratchet that swells
  or fades (`ratchet`, `ramp`), a flam, a nudge off the grid, and its own pitch, decay, tone and pan. Rolls into a
  beat, a turnaround only in a section's last bar, ghost notes by chance and late snares come from these, not from
  more lanes. Steps count sixteenths from 0 (4 is beat 2).
- **Drum time and feel.** `lane(lane, #{ ... })` gives one lane its own `length` (hats 12 steps round against the
  kick's 16 is a polymeter), `speed`, `swing` and `groove`: ludwie's own (`swing62`, `shuffle`, `dilla`, `push`,
  `lazy` ...) or one heard in a record. `extract_groove` (or `groove(name, file)` in a script) measures where each
  sixteenth of a recording's drums lands and how hard, and puts the lanes in that feel; pass `bpm` when the tempo is
  known, as a loop's heard can come out twice or half what it is.
- **A beat of the person's own.** Someone who can't program drums can beatbox them: `request_take` asks for a beat
  over a section ("beatbox a bar or two: kick, snare, hats"), and `transcribe_drums` with that take writes it into
  the kick, snare (or clap) and hat lanes and mutes the take. A drum loop goes in with `path`. It gets some hits
  wrong, so say what went where and offer to fix steps; `trig()` and `lane()` take it from there.
- **Played on a phone.** Someone who would rather tap than type can play along on their phone: `phone` opens the page
  (or the studio's phone button does), and the studio shows a QR code that opens drum pads, keys and a turntable with
  the song's sounds. Their takes arrive as edits, `add_hits` (into the lanes they struck), `add_notes` (a new part)
  and `add_scratch` (a take, `scratch1` ...), and show in the log; read the song again before you change what they
  played.
- An error names the line and what it accepts (`unknown sound 'bdd' (drums: bd kick ...)`). Fix that and run again;
  don't guess around it.
- **Exact notes.** For a melody, a bass line or chords you write out, or that the person dictates, use `add_notes`. It
  takes the section the notes start with and each note's start and length in beats, its MIDI pitch (60 is middle C)
  and its velocity. They become a new part playing `sounds`. Patterns are for loops; `add_notes` is for a line that
  should be exactly so.
- **A track in a style.** "Give it a reggae bass", "trap hats", "disco strings": `generate_track` writes the track the
  way that genre plays it (its idiom, its sounds, its register and mix) into the song as it is, as a new track or
  `replace`-ing one of its parts; drums rewrite the song's lanes of their names. Each call is another take;
  `vary_track` keeps a take's rhythm and changes its details, or with `take` writes another.
- **Another sound.** When the person dislikes a sound ("this bass is weak"), `swap_sound` with the track puts it on
  the next sound that fits, its genre's own first and never one another part plays, and lists what else it could
  play, so the next try can name one (`to`); when the person names what they want ("a warmer pad", "an 808"),
  `find_sound` with their words gives the sounds that answer it. Without a track it swaps the whole song, every part's
  sound and the drums' kit (`only: "drums"` or `"parts"` for just those); the notes, patterns and mix stay. A bass a
  bass-heavy genre stacked (a rack: a sub under it, grit over it) swaps the sound it is heard by and keeps the rest of
  its rack.

## Reading the verdict

The total out of 100 combines mix (the meters), arc (does loudness follow the arrangement), theory (the notes), and,
when the listening models are loaded, genre and production. Each issue has a severity, a sentence, and a target that
says where the fix lives:

| target | what to change |
|---|---|
| `master` | loudness or true peak: usually the mix balance, rarely `master()` |
| `band:<band>+` / `band:<band>-` | the tracks that live in that band: levels, sounds, filters |
| `width+` / `width-` | panning, stereo pads and effects, a centred bass |
| `level:<track>+` / `level:<track>-` | that track's level, back toward the one its genre made it at |
| `form` | section energies and layers, section lengths, the song's length |
| `part:<name>` | how that part is written: its style, seed, density or register, or its pattern |
| `sound:<part>` | that part's sound: one of the sounds its genre plays (`swap_sound`) |
| `genre`, `production` | sounds, patterns and tempo typical of the genre; fix band issues first |

[references/verdict.md](references/verdict.md) has every issue the critic raises and a change that answers it.

A score in the high 80s means nothing measurable is badly wrong; it does not mean the song is good. The genre
reading is a hint, since styles at the same tempo sound alike to the model. Fix what the person can hear too, and
stop when they're happy rather than chasing points against their taste.

## Making a section hit harder

Every verdict measures each section's loudness: the tools' reply has a "loudness by section" line, and on the command
line `verdict.json` has a `section_<n>_<name>_lufs` measure for each.
The critic itself only checks the drop against the break, so compare the drop with the groove and the build too: a
drop that should hit harder is usually 1 to 3 LU above the groove and 3 to 7 above the break.

`mix()` sets a track for the whole song, so sections differ by what plays in them and how:

- settings that move with the form: `sections(rest, #{ section: value })` in an effect holds or moves a value through
  each section, such as a lowpass opening across the build (`cutoff: sections(1200, #{ build: [1200, 9000], drop:
  9000 })`), a reverb that only the break drowns in, or saturation that bites harder in the drop;

- which tracks play: thin the sections before the drop (`section("build", #{ layers: "..." })`), and keep a layer
  or two for the drop only (`layer("drop", "lead", true)`);
- drum variants: a `sparse` pattern for the quieter sections (`drum("kick", "sparse", "x.......x.......")`,
  `section("groove", #{ variant: "sparse" })`), velocities in the step string (`X` accents, `1` to `9` for tenths);
- the moment itself: `.build()` (riser, snare roll, filter sweep; `.build("roll")`, `.build("sweep")`,
  `.build("riser")` or `.build("drop_out")` for one way of building, and a second number, 0 to 1, for how hard) and
  `.gap()` (a beat of silence) on the section before, `.impact()` (crash and hit) on the drop.

A section's `energy` is what the critic expects of it and decides where new tracks go; it does not change the sound
by itself.

## Letting ludwie try things

- `quick_fix` first, when the verdict lists `quick fix (<target>): ...` lines: each is one change that fixes its
  issue outright, such as a sample stretched from the tempo its recording keeps, a track moved to the level its
  genre mixes it at, or a band of the master equalized into its range. With no `target` it makes all of them as one
  edit. Say what it changed (its reply does) and offer undo.
- `mutate` (count, keep_best) tries a few variations a producer would try (a section again or left out, a part or a
  layer more or fewer, another sound, an effect, an equalizer move, a drum step's feel, a sample re-chopped), biased
  toward the issues, and keeps the best one if it beats the song. Good for ideas or when the score is stuck.
- `evolve` (generations, children) searches longer, 10 to 40 seconds per generation. When it outlasts the call (45
  s), the call says it is still going: follow it with `status`, which gives its answer once it is done.
- `change_genre` (genre, seed) when the person wants the song in another style ("make it lofi", "what would this be
  as drum and bass", "try it as trip hop with idm drums": `trip_hop+idm`): the song stays (its form, chords, key, its
  lead's melody, its recordings and written notes), and the genre's drums, bass, parts, sounds and mix play it. Its
  reply says what it kept and the tempo it moved to; another seed is another take, and undo brings the song back.

Afterwards, tell the person what changed (the log says) and offer to undo it.

## Doing what the person asks

People say what they hear, not which setting to change. The usual requests, and what answers them:

| they say | do |
|---|---|
| "make me a ..." in a sentence | `make_song` with their words |
| a change in a sentence ("the drop longer and the hats quieter in it") | `arrange` with their words: it says what it read and makes it as one change; another reading is `pick`ed after `undo` |
| "how is a ... song made?", "show me 90s trip hop" | `examples`, then `open_example`: an original song in that style, with notes on how it is made |
| "make In the End", "a song like bad guy" | a song in that record's style: the genre, tempo, key and sound it is made of (`find_genre` names the scene), with melodies of its own, since a record's melody, hook and words are its writers'. `examples` lists the famous music ludwie may play as written, all of it in the public domain (Für Elise, the Moonlight Sonata, the Habanera ...); `open_example` opens one |
| "faster", "slower", "in a minor key" | `tempo()`, `key()` in a script, or `command` `set_tempo`, `set_key` |
| "the bass / vocals / hats are too loud (quiet)" | `mix(track, #{ level })` 2 to 3 dB at a time |
| "I don't like this bass (sound)" | `swap_sound` with the track; it lists what else it could play |
| "call it ...", "rename the song" | `command` `rename_song` (`{"cmd": "rename_song", "title": "Night Drive"}`): its saved folder moves with it |
| "make it longer / shorter" | sections: `command` `add_section` (a kind and bars after one), `remove_section`, or `form()` |
| "the drop should hit harder" | [Making a section hit harder](#making-a-section-hit-harder) |
| "more like reggae / trap / disco" | `generate_track` with that genre for the part, or a new song fused with it |
| "a different drum pattern", "another bass line" | `vary_track` (the same take, other details) or with `take` another take |
| "add chords under my melody" | `harmonize` |
| "my voice / my guitar on it" | `request_take`, then `wait_for_take` |
| "make it better" | `quick_fix` when the verdict has quick fixes, else its first fix, or `mutate`; say what changed and offer undo |
| "go back to before we added the whistles", "undo the last five changes" | `history` to find the change (its words say what each did: "added the whistle track ..."), then `go_back` to its id; say which change the song went back to before and how many were undone, and that `redo` brings them back |
| "what is it like now?" | `get_song`: it begins with the song in plain words |
| "I like it", "send it to me" | `save`, `export` (`mp3` to share) |

Everything the studio's controls do, the tools do too ([references/tools.md](references/tools.md#everything-the-studio-does)
pairs each control with its tool), so whatever they did in the studio you can do, and the other way round.

## Talking about the music

- `get_song`, `new_song` and `make_song` begin with the song in plain words (what it is, how it goes, what plays,
  what the critic would fix first, as the studio says it): pass that on rather than the numbers under it.
- Describe each change in musical terms: "the hats are 2 dB louder and sit a little right; the drop now opens with
  a crash".
- With beginners, explain a word the first time (a "drop" is where the full beat comes back in). With producers,
  use DAW terms.
- ludwie cannot sing or write lyrics. It plays recorded voices (`voice`, `choir`), chops of the person's own
  recordings, and takes: a vocal or a guitar they recorded for the song, added with `add_take` (see the
  ludwie-remix skill).

## Saving and sharing

`save` (or `ludwie script ... --out DIR`) writes `song.wav`, `song.mp3`, `song.rhai`,
`blueprint.json`, `verdict.json`, and `credits.txt` when the song uses sample packs that ask for credit. `save` with
`stems: true` also writes `stems/`, one file per track, as does `ludwie render --stems`: ask for them only when
someone wants to mix the song elsewhere, since a song's stems take a gigabyte or more. A save the disk has no room for
is refused before it writes the audio, saying what it takes and what is free. `export` (or `ludwie export SONG -f ...`)
writes the song in other formats, named after it: `wav:16` for a CD or a distributor, `flac` to archive, `mp3` to share,
`aac` for Apple Music, `opus` for the web.
Paths always mean the computer running ludwie, and a ludwie shared over a network only reads and writes its own
folders.

To release a song on Spotify, Apple Music and the other stores, which take music only from distributors, `publish`
(or `ludwie publish SONG`) checks the song as they do, and with `write`, writes a release kit: the WAV and the cover
a distributor takes, and `release.txt` with the answers its form asks for, the credits CC BY packs need among them.
The person can do the same in the studio's Publish dialog. Before you call it:

- Ask the person for the artist name, the songwriters' full legal names and the artwork (a square JPEG or PNG,
  3000 × 3000). Never make any of them up.
- Never answer `--made` for them. Say what you wrote, and let them choose: `written` when they wrote the music,
  `assisted` when you or ludwie's generator wrote some of it and they shaped it, `generated` when you wrote it.
- Fix the problems it marks `--`: swap sounds whose licence is unknown, and for the artwork, ask the person for a
  file that passes. Never enlarge or edit theirs.
- Publish only when they ask, one song at a time: stores remove songs uploaded in bulk.

## Reference files

- [references/script.md](references/script.md): the language, sounds, recipes and the mistakes to avoid
- [references/verdict.md](references/verdict.md): every issue the critic raises, and what to change
- [references/genres.md](references/genres.md): a starting point for each of the sixty-six genres
- [references/tools.md](references/tools.md): the MCP tools and the commands, side by side
