# The studio

```sh
ludwie studio
```

opens the studio in its own window. `ludwie serve` runs the same studio in your browser at
<http://127.0.0.1:7878>. Both are views of one session: you can have the window, a browser tab and an assistant
working on the same song at once, and each sees the others' changes as they happen.

Every change is rendered and judged in the background. The right end of the toolbar says what ludwie is doing
(**Rendering**, with how far it has got, and Cancel for a job that can stop), or whether what plays is the song as it
is now: **Up to date**, or **Changes not rendered yet** with a **Render** button. The score badge updates when the new
verdict arrives, a few seconds later.

## The first time

The first time it opens, a short tour points at the parts of the studio in five cards: making a song, listening, the
verdict, the editors, and connecting an assistant, with the Connect buttons right in the last card. The app then asks
once whether to send anonymous usage statistics, which stay off unless you say yes ([what they are](../guide/privacy.md)).
The tour never blocks the studio. **Skip the tour** or Esc ends it for good, and **?** in the bottom right corner,
**Take the tour**, starts it again.

The first time it starts, ludwie downloads its listening models (about 0.9 GB) in the background; the verdict
judges with meters and music theory until they are ready, and the log says when they are. The first time it remakes
or samples a recording, it downloads the nets that separate a recording's vocals, drums and bass (about 160 MB). If the default sample
packs are not installed, the studio says so and offers **Download the packs** (a 3.2 GB download): until then, the
sampled instruments are synthesized. Packs installed before ludwie gained instruments in them (a later ludwie adds
some) lack those instruments, and the studio offers **Download the instruments**, which fetches only them. The
**Sounds** tab lists every pack, with a button for each one that is not installed, or lacks instruments.

## Starting a song

**New song** starts a song **From a genre**, **From a recording**, **From the microphone** or **From an example**: one of the
[example songs](../cookbook/examples.md), each in the style of a decade's hits or a classic remade, whose script says
how its style is made (hover a card for its notes, then **Open it**). From a genre, it asks for the genre, from cards
you can search ("rap", "90s", "west coast"), and in your own words too ("something to study to", "jamaican vibes"):
past what the words find, the genres near what they mean come under **near what you mean**, once the small model
that reads meaning is on your computer, as for the [command palette](#asking-in-your-own-words). Under **More
options**, which says what of it is set, it asks for a seed, tempo
and key and the rest below. The same genre and seed always give the same
song, so a seed is a way to come back to one you liked. **Fused with** fuses other genres into it, as many as you
like (a click on one takes it out): the first leads the song, the last fused plays the drums (**Drums from** chooses
which, once there are two), and each lends its sounds ([Fusions](../cookbook/fusions.md)). **Samples**,
**auto-sample from free libraries**, builds the song on recordings from free libraries, as records built on samples
are: a phrase it takes its key, tempo and chords from, a drum break, a texture. It starts ticked for the genres built
on samples (trip-hop, boom bap, lo-fi, jungle, big beat, filter house), and for any other genre you tick it. Its field
takes the kind of record to search the phrase for ("70s soul", "bossa nova guitar"); empty, it shows the records the
genre's producers dig for, and the song picks among them, and the dice puts one of them in the field
([Songs built on samples](../guide/online-samples.md#songs-built-on-samples)). **Layers** says how layered the song
is, from the genre's core to its harmony and lead doubled on second instruments, a counter-melody, a pad and more
percussion; ticked, it is as the genre writes it ([How layered a song is](../learn/producers/genres-and-evolution.md#how-layered-a-song-is)).
**From the microphone** records up to a minute of what you sing, hum, play or beatbox: **Record**, then **Stop**,
and it goes on as a recording chosen does, with the same choices below (in a browser, allow the page to use the
microphone when it asks). **From a recording**: **Choose a file**, then what to do with it, and the button under the
choices does it. **Remake
it as** the genre (chosen beside it, with any fused with it under **Fused with**) reworks it so that it stays the song
it is: all of it plays through, its voice
and its chords as they are without its drums and its bass, in its own sections and on its chords, with the genre's
drums and bass under it. **Flip it into** a song of the genre makes a new one on its sound instead: its hook and passage
after passage of it, each section on as many of its bars on end as it has, its voice in them, its drums and a flip cut
from all over it, at a tempo the genre plays. **Rebuild it
on** the genre's sounds makes the song itself again with every note yours to change: its drums, its bass and the rest
as the hits and notes it plays, in its own sections, its voice kept on a track of its own
([Rebuild it](../cookbook/remake.md#rebuild-it-every-note-yours-to-change)). In the web demo, which cannot take a
recording apart or hear the notes it plays yet, a rebuild is a song on its chords, with drums where its kick is and
without its voice, and the choice says so. A remake there plays all of the recording, its own drums and chords too,
with the genre's drums and bass under it, so remakes of one song sound alike: the choice says so too, and offers
**Rebuild it instead**. The song each of the three makes has a
title of its own with the recording's after it, and what it is of it: "Late Sunrise (Down Under, deep house flip)".
The recording's title is its file's name without what a download adds ("(Official HD Video)", "320 Kbps") and without
the artist before " - ". **Sample its
vocals into the song** puts its best sung phrases into the song that is open
([Sampling a song's vocals](../guide/samples.md#sampling-a-songs-vocals)), **Put the song's drums in its groove**
puts the open song's drum lanes in the feel of the recording's drums
([Grooves](../cookbook/drum-machine.md#a-groove-from-a-record)), and **See what is in it, as it plays** opens a window
of what ludwie hears in it and changes nothing. A choice that needs an open song, or one with drums, says so.
While ludwie works on the file, the dialog says what it is doing (taking it apart into its voice, drums, bass and
the rest, listening to it, sampling its voice, remaking it), with how far it has got when it knows, and so does the
line at the top right. What changed the song closes the dialog when it is done: the song shows with its new tracks
(`vox1`, `vox2` ... for sampled phrases), the toast says what came of it in a line ("sampled 2 phrases of song.mp3
into the song: vox1, vox2"), the render it starts is on the line at the top, and the dialog keeps the whole answer
for when you open it again, as the **Log** tab does. A file ludwie could not use leaves the dialog open with the
answer in it. **Cancel**, or closing the dialog, while it remakes, flips or rebuilds a recording stops it after the
step under way, and the song stays as it was.

**What ludwie hears** in a recording, the window **See what is in it** opens, shows its tempo (and whether it keeps
one, or moves with the band), its key and how sure ludwie is of it, its feel (straight or swung), its length and its
loudness. Under them is its form: each section a block as long as it plays, in its kind's colour, brighter the more
energy it has, with the chord of each bar under it as long as the chord lasts. Play plays the recording, and the
playhead goes through the form, the section and the chord playing are written large above it, and the chord after it
beside them; a press or a drag on the form plays from there. With the ears, **Voice**, **Drums**, **Bass** and **The
rest** play the parts ludwie took it apart into alone, so that you hear what it heard in each, and **All of it**
plays it whole again; the song pauses while the recording plays. **Its beat** is how often its kick, snare and hats
strike each sixteenth of a bar, **Its bass** how its bass plays, and **Its chords** its progressions in its key.
**Make a song like it** makes a new song in the genre beside it on its tempo, key, chords, form and swing, and none
of its sound; **Its tempo** gives the open song its tempo, and **Its key and chords** its key and progressions;
**Copy it as text** copies what ludwie heard in words, for a note or an assistant. ludwie keeps the recording, and
its parts, to play until it listens to another. The demo plays the file you chose, as it is, without its parts.
**Open** opens a song you saved: choose the `blueprint.json` in its folder,
or a `.rhai` script. The studio reads the file on its own computer, in a browser too, and nothing of it is kept but
the song it opens. It also opens a project the demo saved, a `.ludwie` file (or the `.zip` an earlier demo saved):
ludwie unpacks it into a song folder of its own
([Carrying on in ludwie](#carrying-on-in-ludwie)).

## The panels

A song has three views, three ways of seeing and changing the same song: **Arrangement**, **Signal flow** and
**Script**. The switcher over it shows one at a time (7 and 8 open the script and the signal flow, G the signal flow
too; the same key again, or Escape, comes back to the arrangement).

- **Arrangement.** The sections of the song from left to right (intro, build, drop and so on), each with its length
  and a meter of how intense it is, and below them one row per track, with an icon for what it is (drums, keys, a
  bass, a pad, a line, a voice, a sample, an effect) or that it is muted or soloed. A dot at the end of a track's name
  says the critic has something to say of it (its level, its part or its sound), in the colour of the worst of it:
  hover the name to read it, as the Verdict panel words it, with the fix. A track plays where it has a
  clip, one for each run of sections it plays in, shaded by how intense each is; a drum lane's shows how busy each
  bar is. Click a cell to select it, its track and its section: the right panel shows the section and, under it,
  the track (its sound and another, whether it plays in the section, mute, solo, level, pan, and where it is
  edited). Double-click a cell, or press Enter, to switch the track on or off there; Delete switches it off. With
  the **Paint** tool (beside **Select**, over the arrangement, or B), a click switches a cell and dragging along a row paints the
  rest the same. Drag a section to move it; right-click it to duplicate it, split it at the bar you clicked, insert
  one after it or remove it (the inspector's **Split** halves the section you have selected). A split section plays on
  as it played: the second part takes each recording from where the section had reached it, and keeps the build-up.
  **+ Add a track**, under the tracks (or **Add a track...** in the [command palette](#asking-in-your-own-words)), opens
  **Add a track**, a card for each kind of track: one
  [written the way a genre plays it](#writing-a-track-in-a-style) (**In a style**), a part (**A part**: a bass, chords, a
  pad, keys, a lead or an arpeggio the theory engine writes over the song's chords, written the way the genre writes
  that role) or a drum lane to fill in under Drums (**A drum lane**), its name, and its sound, from the synths made for the role, the
  installed instruments, or the drum voices and kits (searched by name and by what you mean: "warm and round" finds
  sounds no word of which says so, under **near what you mean**, as the styles and the script's sounds do too); a new
  track plays in the sections with energy 0.6 or more,
  ready for you to move. Its **A recording** card adds a song or a sound instead: **Choose a file on this computer...**,
  a search of the [free libraries](../guide/online-samples.md#choosing-one-in-the-studio) to hear and choose from, or
  **Record one...**, each in the window it goes in by (Add a recording, or Record), to add it whole as a take or
  sample its vocals. Its **Sampled** card finds one for you: choose **A break**, **A phrase**, **A texture**, **A
  voice** or **A stab**, and **Find one** searches the free libraries with the words the song's genre's producers dig
  with for that part (or yours, typed), and opens Add a recording on the first recording found, the way to sample it
  chosen (a break among its pieces, a phrase played through as a passage, a texture whole, a voice through the song, or
  its phrases in a browser, a stab struck as a drum), to hear before its button puts it in. Right-click a row to mute or solo it, [swap its sound](#swapping-a-sound), switch it on or
  off everywhere, or remove it (Undo brings it back). A part's row also offers **Add chords under it**: chords that fit its melody and the song's
  chords, a chord on each of its notes, a pad under it, stabs or offbeats, as a new part that
  [follows the melody](../language/song-functions.md#part) as it changes. Right-click a [take](../guide/samples.md#takes)'s row
  to hear [how it is sung](../guide/voice.md) (**How is it sung?**), to [tune it](../guide/voice.md#tuning-a-voice)
  (**Tune it**: naturally, tightly, hard, or not at all), to turn a beat you played or beatboxed into the song's
  drum lanes ([**Turn it into drums**](../guide/samples.md#turning-a-take-into-drums)), or to turn the melody you
  sang into notes an instrument plays, as you sang it or as harmony, octaves, chords, a bass line, an arpeggio or a
  pad. The waveform of the latest render is underneath; click it to jump.
- **Section.** The selected section's length, its intensity (how full and loud it plays), which chord progression
  it plays, its drum pattern, its transitions (a filter sweep, a build-up, a pause at the end, an impact, drum
  fills), and a switch for each track playing in it. A build-up has a row of its own: how it builds (everything, a
  drum roll, a filter sweep, a riser, or the drums dropping out) and how hard, from gentle to hard
  ([what each plays](../language/form.md#build)).
- **Verdict.** The score and its parts (Mix, Shape, Harmony, and with the ears Genre, Production and Records), the
  things to fix, each with how much it costs and where to fix it, and, folded under **What it measured**, what
  earshot hears and the meters. A thing one change fixes has a **Quick fix** button ([below](#quick-fixes)).

Under the arrangement, the tabs hold the editors: **Drums**, **Instruments**, **Notes**, **Chords**, **Mixer** and
**Sounds**, and at the right end **Log**.

- **Drums.** A step sequencer for every drum track. Click a step to toggle it, drag to paint, shift-drag to set how
  hard a hit is. Right-click a step and open **Trig** to set the chance it plays, when it plays (`1:2`, `last` ...),
  a ratchet of strokes inside it and how they swell or fade, a flam, a nudge off the grid, and its pitch, decay, tone
  and pan for that stroke ([The drum machine](../cookbook/drum-machine.md)). A step with a trig shows it: its chance
  as a number, its condition, a ratchet's strokes, a dot for a flam, a diamond for the sound it changes, and a nudged
  step sits off the grid. Right-click a lane for its own time and feel: a length of its own (steps past it are faint,
  showing the steps that come round again there), its speed, a swing of its own or the song's, and a groove and how
  much of it. The lane's name shows what it has.
- **Instruments.** The bass, chords, pad, lead and arpeggio parts: their writing style, their sound (a synth or a
  sampled instrument, with the swap button beside it), their range and how busy they are. **Reseed** rewrites a part.
- **Notes.** A part's notes over one of its progressions, as a piano roll: a grid of beats and pitches. The part, the
  progression and the grid are chosen at the top. Click an
  empty place to add a note, drag a note to move it, drag its right edge to make it longer or shorter, right-click it
  to take it out; the grid (1/16 to 1/2) is what notes snap to. The notes the theory engine writes are shown faint,
  and the first change writes them out for you to edit; **Back to the theory engine** lets it write them again. The
  notes come round every time the part plays that progression.
- **Chords.** The chord progressions, as chords in the song's key and as numerals, and which sections play which.
- **Mixer.** Level, pan, reverb, delay, how much each track ducks under the kick, and its drive, which overloads it
  (rougher at the same loudness); mute and solo; meters from the last render; the master's loudness and true peak.
- **Sounds.** The sample packs, with a button for each one that is not installed, and every sound a part or a script
  can play: the sampled instruments by pack, the synths and the drum voices. Click an instrument or a synth to put it
  on one of the song's parts.
- **Log.** What happened, and the song's history.

The switcher over the arrangement opens the song's other two views in its place:

- **Signal flow** (8 or G). The song as its sound flows, drawn as its lanes, the way a mixer's channel strips and
  device chains are. Each track is a lane, in the arrangement's order and colours, read left to right: its source (the
  instrument, kit or recording it plays), each of its effects as a block that shows what it does (an equalizer's or a
  filter's curve, a compressor's or a limiter's curve with its threshold, saturation's shape, a delay's repeats, a
  reverb's tail), its level and pan to drag with its meter, its sends into the reverb and delay returns, and the bus
  its sound goes into. The buses, the returns and the master are lanes of the same kind under the tracks, the master's
  with its loudness and ceiling to drag, ending in the finished song. While the song plays, each lane glows in its
  colour by how much of the sound it gives at that moment, its bands grow and shrink with how loud it plays there, and
  its meter shows its own level. Pinch, or scroll with Ctrl or Cmd held, to zoom
  around the pointer; scroll or drag the background to move about; **Fit** shows all of it. Click a block to change
  its settings in the inspector beside the lanes (numbers to drag, switches, modes, and everything else as the JSON the
  song keeps it as),
  drag it along its chain or into another lane's, switch it off and on again with its power button (it keeps its
  settings, so you can hear the track with and without it), take it out with ×, or add one with the + between two
  blocks. Click a lane's name to change everything about it in the inspector beside the lanes (duck, drive, bus, the
  sections it plays in, its sound), and right-click anything for what can be done to it. With the lanes focused, the
  arrows choose a block and open it in the inspector, Delete takes it out, B switches it off or on, F fits and + and − zoom. Every
  change undoes. The arranger's own filter moves, width and saturation are added at render and are not in the lanes.
- **Script** (7). The whole song as a script, beside the inspector and the verdict. Edit it and press Cmd+Enter (Ctrl+Enter on Windows and Linux) to run it.
  The sound browser lists every drum, synth and instrument name. At the end of each line, faint words say what its
  numbers set ("118 BPM · swing 56%", "16 bars", "-4 dB", "4.5 kHz"), and pointing at a number says it too (**Hints**
  hides them). With the cursor on a number, Alt+↑ and Alt+↓ change it by its last digit (1 for 118, 0.01 for 0.56;
  with Shift, ten times as much), and the script runs by itself a moment after the keys rest, so that you hear the
  change as you would turning a knob.

**Variations** tries a few versions of the song, with a change or two each, and keeps the best one if it beats the
current song (how many is in its menu); **Improve** runs rounds of that, each from the best version so far. Both run
in the background and can be stopped, and in the demo too, where its engine judges the variations one after another
without the ears, so they take a while longer.

### Changing the genre

The genre under the song's title, or **Change the genre…** at the foot of **Variations**, opens **Change the genre**:
choose a genre, and under **Fused with** any others to fuse with it (a fused song opens with its own), and **Play it
as …** plays the same song in it.
The song stays: its form (each section's name, length, intensity and transitions), its chords and key, its lead's
melody note for note, the recordings it plays (takes, sampled phrases, loops), the notes written on its parts, and the
tracks a script wrote. The genre plays it: its drums, bass, chords, pads and the rest, their sounds, its swing and its
mix, each section by the genre's tracks of the kinds that played there (a kick where a kick played, whatever its lane
was called, and the bass where the bass did), and the genre's own kinds the song had none of where a section is
intense enough for them. The tempo stays when recordings play in the song, since they keep time with it; otherwise it
moves to the nearest of the song's, its half and its double that the genre plays (118 BPM house as lofi is 70). At
half its tempo or less, two of its bars become one, each chord and each of its melody's notes as long as they were, so
the song keeps its length and its pace (where a chord holds a bar, each section plays its chords half as many times);
at twice its tempo or more, each bar becomes two. It is one change: **Undo** brings the song back in its genre, and
another seed is another take of it. Assistants do the same with `change_genre`, and the command line with
[`ludwie change-genre`](../guide/cli.md#ludwie-change-genre).

**Save**, after **Open**, hands you the song. In a browser it
downloads it: the demo (where it is **Download**) as a FLAC file, lossless at about half a WAV's size, and a ludwie
as an MP3, which also saves the song's folder on the computer ludwie runs on. In the app it saves the folder, under
`~/Music/ludwie`, and shows it. When the song changed since its last render, the download waits for the new render.
The song's folder is its project ([design 0026](../design/0026-projects.md)): while the song has changes the folder
does not have yet, a dot follows its title in the top bar and comes first in the window's title (`• Glass Garden —
ludwie`), and saving takes it away. **Save as...** (Shift+Cmd+S, in the app) asks where to keep the project and by
what name, and saves it in the folder named, which is the song's project from then on. The first screen, before a song
is open, lists the projects saved or opened most recently, and so does **Open**, under **Choose a file...**: a click
opens one. The list is `.recent.json` in the songs folder, and a project whose folder holds no song any more drops off
it. While a song has changes not saved, ludwie copies it every two minutes into `.recovery` in the songs folder,
never over its project, and takes the copy away once the song is saved. If ludwie stops before then (a crash, a
power cut), the next time it starts it offers the copy once: **Recover** opens the song as it was, in its project and
with its changes not saved; **Throw it away** lets it go. In the app, closing the window or quitting while the song has
changes not saved asks first: **Save** saves them in the song's folder and then closes, **Don't save** closes and lets
them go (its copy goes too, so the next start offers nothing), and **Cancel** keeps the window open.
The **Export** menu downloads the song as WAV, AIFF, FLAC, Apple Lossless, MP3, AAC, Opus or Ogg Vorbis
([Exporting](../guide/export.md)), and renders each track on its own as a WAV (stems): the app asks where to save the
file, and a browser downloads it. In the demo it offers WAV,
AIFF, FLAC, MP3 and Opus, which the demo's engine writes in the page; AAC and Apple Lossless need the system's
encoder, and Ogg Vorbis a library the demo leaves out. **Project file (.ludwie)** is the song itself, one file to
carry on with in ludwie anywhere or to send to someone ([Carrying on in ludwie](#carrying-on-in-ludwie)): the
app asks where to save it, and a browser downloads it. **Publish…**, at its foot, checks the
song as stores do and writes what a distributor takes ([Publishing](../guide/publish.md)).

**Record**, the red button after the loop button, records a [take](../guide/samples.md#takes) from a microphone or
an audio interface, in the studio app, in the browser studio that `ludwie serve` serves and in the demo, which
keeps it in the page with the song (and in the project it saves). The **+** after it opens **Add a recording**: a song
or a sound of your own, chosen or dropped anywhere on the studio. ludwie listens to it first and shows its tempo, key,
sections and the phrases its voice sings; then it goes in whole as a track that you trim and put effects on, or as its
sung phrases (heard and picked first), a passage, chops or a stab, in the sections you choose
([Takes](../guide/samples.md#takes), [What the window hears first](../guide/samples.md#what-the-window-hears-first)).

The phone button after it opens **Play from a phone**: a QR code for a phone on the same Wi-Fi, which opens drum pads,
keys and a turntable with the song's sounds there, and sends the takes played on them into the song
([Playing from a phone](../guide/phone.md)).

- **Setting it up.** Choose the input and its channel, the section the take starts with, a bar or two of count-in, and
  what it is (a vocal, a guitar playing chords ...). A MIDI keyboard's take is a part of the sound you choose, and a
  MIDI drum pad's, chosen as **drums**, plays the song's drum lanes
  ([Drums played on pads](../guide/samples.md#drums-played-on-pads)).
- **Recording.** The song plays from the count-in, and the take records from the section's first downbeat until you
  press Stop or the song ends. Then the take waits: **Play it back** plays it in the song, from a bar before it,
  **Record again** records it over, and **Keep it** sends it to ludwie, which plays it once from that section, mixed
  like any other track.
- **For an assistant.** When an assistant asks you for a take, the Record window opens set up for it, with a line
  saying what to record. **Send it** sends the take to ludwie and to the assistant, and **Not now** tells the
  assistant you will not record it ([A take an assistant asks for](../guide/samples.md#a-take-an-assistant-asks-for)).
- **Checking your pitch.** **Check my pitch** plays six short phrases for you to sing back, one at a time. ludwie
  learns from it how you sing, shows your voice under the button, and tunes your takes so
  ([Checking your pitch](../guide/voice.md#checking-your-pitch)). An assistant can ask for one too, and the window
  opens for it.
- **Monitoring.** Wear headphones, or the microphone records the song too. The studio does not play the input back,
  so to hear yourself without delay, use your interface's direct monitoring.
- **Timing.** Press **Measure** next to Latency once for each setup: ludwie plays eight clicks, listens for them
  and sets the latency from how late they come back, so that takes land in time. Turn the speakers up a little, or
  hold the headphones to the microphone, while it listens. A laptop's own speakers and microphone, for one, are
  late by more than they report: on a MacBook Pro, 45 ms. A MIDI keyboard has a Latency of its own, set by hand.
- **In a browser.** The browser asks whether the page may use the microphone the first time the Record window opens.
  It records on `localhost` or over https only, and reports less of its latency than the app does: measure there too.
  A MIDI keyboard records in Chrome, Edge and Firefox (Safari has no Web MIDI): choose **MIDI keyboards: let the page
  use them** in the input list once, and the browser asks.
- **A MIDI keyboard.** Choose it as the input, then what plays your notes (an instrument or a synth), the part they make
  (keys, a lead, chords, a pad, an arp or a bass), the grid they go to (or "as played") and a style, as for a take's
  melody. While you record, a soft
  guide tone plays what you play, for a keyboard with no sound of its own. When you stop, the notes become a new part
  ([Notes played on a keyboard](../guide/samples.md#notes-played-on-a-keyboard)).

### Quick fixes

Some of what the critic hears needs one change, not a search for it, and the verdict offers that change as a
**Quick fix** beside it, and first in the **Improve** menu:

- **A recording off the song's time.** "'sample' keeps a tempo of its own, about 140 BPM, against the song's 145":
  ludwie stretches a loop from the tempo it was said to keep to the song's, and this one keeps another. The fix
  says it keeps that one (here 140), so that it is stretched from there to 145, and keeps its length in bars.
- **A track mixed far from its level.** "pad is 4.0 dB quieter than the pad level: the rest covers it": the fix moves
  it to where its genre mixes it, 6 dB at most at once.
- **A band of the master out of its range.** "dull 4-8 kHz: hats, claps and snare lack bite": the fix moves the band
  into its range with an equalizer at the end of the master's chain, a bell in the middle of the spectrum and a shelf
  for the sub and the air, the same equalizer each time.

**Fix all** (in the Improve menu, **Fix them all**) makes every quick fix as one change. Every fix undoes, and none is
offered while the verdict is of the song before its latest change: it renders again by itself, and the fixes come
with its new verdict. An assistant has them as `quick_fix`.

## Writing a track in a style

**+ Add a track**, then **In a style**, writes a track the way a genre plays it, into the song as it is: its key, its
chords and its form. Choose what (drums, percussion, bass, chords, keys, pad, strings, lead or arp) and the genre,
the song's own or any other, and press **Generate**. A part is written as that genre's own part of the role is: in its
idiom (reggae's one drop, funk's slap, the dembow, a jazz walk, a trap 808 ...), on a sound from its palette, in its
register and with its mix; strings play the genre's strings, or a pad on strings. It goes in as a new track,
`<genre>_<what>`, where the song plays its part of that role, or with **in place of** ticked, it writes the song's
part again, keeping its name, mix and sections. Drums write the genre's lanes from its templates and kits in place
of the song's lanes of their names and add the others beside them; percussion adds the genre's shakers, rims and
percussion beside the song's drums. Each press is another take.

Right-click a part's or a drum lane's row for **Another take**, written again (a part with a new seed, a lane from
the template of the genre it was written as: the song's, or the one its drums were generated from), or **Vary it**:
the same take with other details. A part keeps its rhythm, the cells of its
idiom, and draws its dead notes, octaves, approaches and pushes again; a lane is varied a step or two, its hits on
the strong beats kept. The Instruments tab has **Vary** beside **Reseed**. Every one is an edit that undoes.

## Swapping a sound

A sound you do not like is a click from another. Hover a part's or a drum lane's name in the arrangement, or a lane's
under Drums, and click the swap button where its kind or its length is written: the track plays the next sound that fits
it. A part goes through its genre's own sounds first, then what the genre draws for its role (synths, and the
installed instruments that can play its range), then sounds further afield; a drum lane goes through the installed
kits, the genre's first, then its synthesized voice in four tunings. It never takes a sound another part plays, and
block chords under a part change with it. A part played by a [rack](../language/sounds.md#layered-sounds), as the
bass of a bass-heavy genre is, swaps the sound it is heard by and keeps the rest: the sub under it and the grit over
it stay. Click again for the next, and Undo to swap back. Right-click the row for
**Another sound**, and **Swap the sound to**: every sound it could play, by how near its genre each is, with the one it
plays ticked. The Instruments tab has the same button beside each part's sound.

**Sounds**, after Improve, swaps the whole song's. **Swap every sound** puts each part on its next sound and the drums
on the next kit, and **Swap the parts' sounds** leaves the drums as they are. **Another drum kit** and **Put the drums
on** move every drum lane onto a kit, or back to the synthesized voices, and leave the parts. Every note, pattern and
mix setting stays. A swap is an edit like any other: the song's script says it as `part("bass", #{ preset:
"moog_bass" })` and `drum_sound("kick", "tr808:bd")` (a rack's as its `rack()` with the new sound in it), and an
assistant swaps a sound with
[`swap_sound`](../guide/mcp.md).

## Carrying on in ludwie

A song begun in the [demo](https://ludwie.com/studio/?mock) goes on in ludwie. The demo's **Export** menu
downloads it as a **Project file (.ludwie)**, named after the song: a zip of its `blueprint.json` and `song.rhai`,
and under `samples/` every sample
it plays, cut from the free libraries' recordings, with the recording it came from beside each (its page, who made it
and its licence) in a `.json`, and their credits in `credits.txt`. A sample is kept as 24-bit FLAC, and a drum hit as
the 32-bit WAV the demo cut it as, so nothing of them is lost. What you gave in **Publish…** goes with it too, once
you have given anything: the details in `release.json` and the cover beside it, as `artwork.jpg` or `artwork.png`.

[Install ludwie](install.md), then double-click the file, **Open** it in the studio, or have an assistant `open` it:
the installed app is the one to open a `.ludwie` file, in the Finder, in Explorer, and on a Linux desktop the .deb or
the .rpm installed it on, whose file manager shows a project that carries a cover by its cover. ludwie unpacks
it into a song folder of its own under `~/Music/ludwie`, named after the file, and opens the song there, playing
the samples the file brought, and with the release it carries in Publish. From then on it is a song like any other: it
saves into that folder, and credits the
recordings it plays in the folder's `credits.txt`
([Where they go, and credits](../guide/online-samples.md#where-they-go-and-credits)). A zip with a file that would
land outside its folder is not opened, nor one that would unpack to more than 2 GB or 10,000 files.

The app saves a song the same way: **Export**, then **Project file (.ludwie)**, and choose where. The file holds the
song, every recording it plays (its takes, the recordings it sampled with their credits, your own samples) and what
you gave in Publish, so it opens the same on another computer. On a Mac the Finder shows a project the app saved by the
cover you gave in Publish, as its icon, and by its name without `.ludwie`. Two kinds of sound stay out of it, as their licences
ask: Apple loops, which Apple lets songs use but not hand on as files, and the sounds of ludwie's packs, which
ludwie finds in the packs installed where it is opened. ludwie says when a song plays any, since a computer
without them plays the song without those sounds. The file holds the recordings themselves, so share it as you would
share them. `ludwie export SONG -f project` writes one from a song folder, and an assistant asks `export` for
`project`.

The file is a zip by a name of its own so that a browser keeps it whole: Safari unpacks a `.zip` it downloads into a
folder. ludwie opens the `.zip` projects earlier demos saved all the same, and a project's folder zipped again, as
Finder or Explorer zips one. A folder Safari unpacked opens too: choose the `blueprint.json` in it, and the studio app
brings the samples beside it along, as the file would have.

The demo opens its projects too: **Open**, then **Choose a file...** and the `.ludwie` file, and the song is open in the page
again with the samples and takes it plays, each crediting the recording it came from, so that you can carry on where
you left off without installing anything. The page keeps nothing once it is closed, so download the project again
when you have changed the song. A project that holds no `blueprint.json`, or plays a file it does not hold, is not
opened.

The demo opens on the song its address names, which its engine writes again from the same genre and seed:
[Infinite Radio](radio.md)'s **Open in the studio** links a song it plays that way
(`/studio/?mock&genre=deep_house&seed=812&bpm=121.5&key=F+minor&sampled=0`, each as
[`new_song`](../guide/mcp.md) takes it). Without a genre it opens its own first song.

## Help and assistants

A small **(?)** beside a setting whose name is not plain (Intensity, Transitions, Swing, Register, a bus, the
master's loudness) says in plain words what it does when you point at it, and opens the page of these docs that says
more when you click it. Buttons and menu items say what they do when you point at them too.

**?** in the bottom right corner opens the help menu: **Take the tour**, **Connect an assistant**, **Send feedback…**,
**Look**, **Check for updates** and **Update automatically** and the switch for anonymous usage statistics (in the
app), the documentation, and a form to report a problem.

**Send feedback…** (or "feedback" in the command palette) opens a window to tell the people who make ludwie what
works, what doesn't and what you wish it did, in your words, with your email if you'd like an answer. ludwie's
version, your system and the song's genre go with it unless you untick them, and nothing else
([what is kept](../guide/privacy.md#feedback)). An assistant can pass something on for you too, once you say yes.

**Look** picks how the studio looks: **Dark**, the studio's own, **Light**, or **As the system is**, which follows your
computer's appearance (in a browser, the browser's) and changes with it, at night for one. The look's name at the right
end of the transport bar, beside the score, picks it too, and the command palette has all three ("light mode", "dark
theme"). The studio wears the dark look until you pick another, and keeps the one you pick. The light look draws the
music on white, with grey panels around it, and its LCD is a pale display with dark figures. Both looks keep text
readable on every panel, at least 4.5:1, and every track and section keeps its colour in both. **Add a theme…** wears a
look of your own or one someone shared, and **Copy this look as a theme** writes out the look you wear to make one from
([Themes](../guide/themes.md)). When a new release has been downloaded, a bar under the toolbar offers **Restart to
update** ([Updates](../guide/updates.md)). Connect an assistant lists Claude Desktop, Claude Code, Cursor and Codex, says which are connected,
and connects one with a click, the way `ludwie connect` does ([Working with an assistant](assistants.md)). The
assistant then makes and edits the song open here, and you hear every change.

### Talking to your assistant from the studio

An assistant connected to ludwie can listen for what you write in the studio: ask it to ("wait for my messages in
the ludwie chat"). While it listens, the status bar says so ("● Claude Code is listening"), and a click there
opens the **Chat** window: write, Enter sends (Shift+Enter starts a new line), and its answers come in below, each
saying which of your messages it answers. The window opens by itself when the assistant writes, and the app notifies
you when its window is not in front. With no assistant listening, the field says how to have one listen. The chat is
kept between runs in ludwie's settings folder (`chat.jsonl`, beside your voice) until **Clear the chat** clears it.

The assistant listens with the `wait_for_message` tool, which waits until you write (or a minute passes, when it
calls it again), and answers with `send_message`; each message has a higher id than the one before, a cleared chat's
too, so neither of you misses one or reads them out of order ([the MCP tools](../guide/mcp.md#the-tools)).

Or have ludwie start one: **chat** in the status bar, or **Chat with an assistant** in the command palette, opens
the window, which offers **Claude Code**, **Gemini CLI** and **Codex** while no assistant listens. ludwie runs the one you pick on this computer and talks to it over the
[Agent Client Protocol](https://agentclientprotocol.com). It comes through `npx`, which needs Node.js, and has to be
signed in, as it is once you have used it on its own. What you write is its prompt, and its answer comes in
as it writes it, with a line for each tool it uses. It works in your songs folder with ludwie's tools and may use
nothing else: a permission it asks for anything else is refused, and the chat says so. **Stop** at the top of the
window stops it. Started again, after ludwie restarts too, it picks up the conversation where it left off when the
agent can (ACP's `session/load`; ludwie keeps each agent's session beside the chat, in `chat-sessions.json`), and
**Clear the chat** starts the conversation afresh with the agents too. A ludwie others reach, with `--public` or a
token, starts none ([security](../engineering/security.md#the-chats-agents)).

## Finding an action

**Cmd+K** (Ctrl+K on Windows and Linux), or **Cmd+K all actions** in the bottom right corner, opens the command
palette: every action of the studio, each with where it lives (the transport, the toolbar, a tab, the status bar) and
the key that does it too. Type a few letters of its name, or say what you want in your own words: "volume" finds the
Mixer, "whiteboard" the Signal flow, "make it sound better" Improve the song, "sing over it" Record a take, "go back"
Undo. Pick one with the arrows and press Enter, or click it. Escape closes the palette. A word typed with a slip
("genrate", "revreb", "the whistel") is read as the word meant, one the studio's actions, the requests it reads or
your song's tracks have, and the palette says so under the field: **Read as “generate”**. An English word is never
taken for a slip: "centre the hats" stays as you typed it.

The palette also finds what you did to the song. "Go back to before we added the whistles" offers **Go back to
before** the change that added them, under the actions, with what that change did. Picking it takes the song back to
how it was before it, which undoes it and everything since. Redo brings them back one at a time. It finds the changes
Undo can still take back, by what they changed: tracks added or taken out and what they play, a tempo made faster, a
track made louder, a key change, a section added.

### Asking in your own words

The palette also does what you ask of the song, in plain words: "more reverb on the snare", "lets increase overload
for guitar track to 95%", "swap all toms for snares", "cut the guitar from 1:02", "undo the last 5 changes", "mute
everything except the vocals", "make it 128", "put it in D minor". What ludwie read your words to ask comes first,
under **What your words ask**, as a button that says what it changes from what to what: "Increase guitar's drive from
20% to 95%". Nothing changes until you pick one. When your words could mean more than one thing (two toms for "the
tom"), each reading is a button of its own. Pick one with the arrows and Enter, or click it, and undo takes it back in
one step, however many tracks it changed. Words that ask nothing ludwie can do, or name nothing in the song, find
actions as before.

It reads requests to change a track's volume, drive, reverb, delay or pan, by an amount ("by 3 dB"), to a value ("to
-6 dB", "to 60%"), or by your feel ("the bass is a bit loud", "the vocals sound too dry"). It changes the tempo or the
key, swaps a track's sound ("make the bass a reese"), cuts tracks from a time to the end, mutes, unmutes, solos or
removes them, and undoes, redoes or goes back to before a change ("go back to before we added the whistles"). A
request that asks two things at once ("louder, with more reverb") is read as one of them. Ask for the other next.

Ask it about the song, too, and it answers from the song as it is, under **The song now**: "what's the bass volume"
(**Bass is at -3 dB**, and how loud it played in the last render), "how much reverb is on the snare", "where is the hat
panned", "what sound is the lead", "is the organ muted", "where does the bass play", "what plays in the drop", "what
key is it in", "what tempo is it at", "how long is the song", "how many tracks are there", "which track is the
loudest". An answer changes nothing: Enter on it closes the palette. A question that says something is too much or
too little ("is the bass too loud?") comes with the change it asks for, as a button under it.

Words ludwie cannot make out ("bring the choir in again") go to a second small model on your computer, Cactus's
Needle 3, which ludwie has taught to read requests and questions. A question asked in words of your own ("bass
level?", "how quick is this one") goes to it too, and the answer still comes from the song as it is: the model only
says what is asked. While it reads, about half a second, the palette says **Reading your words…**. What it reads is a button like any other, which says it was the small model's
reading when you point at it, and nothing changes until you pick it. When it cannot tell what you ask, it offers
nothing. It is 35 MB, which ludwie downloads from Hugging Face the first time it is needed. It reads in the app, and
not yet in the demo in the browser.

### Saying it

Click the microphone at the end of the palette's field and say what you want: "mute the drums", "undo the last two
changes", "turn the bass down by three decibels". The palette listens until you pause, then puts your words in the
field, read as if you had typed them, with the buttons they find. Nothing changes until you pick one. Click the
microphone again to stop it sooner, and if it heard you wrong, type over what it heard.

ludwie hears English, on your computer, with Cactus's Whistle, 17 MB, which it downloads from Hugging Face the first
time you speak. What you say is heard there and kept nowhere. A word it hears near one ludwie knows is taken as that
one: "undu" as undo, "the base" as the bass when the song has one. The first time, the system asks whether ludwie may
use the microphone, and if the palette hears nothing at all, allow it in the system's privacy settings. The microphone
is there in the app and in the web studio a ludwie serves, not in the demo on the website.

Names are found at once. What your words mean is found by a small model that runs on your computer, on any processor
and without a graphics card, in a fraction of a millisecond: Model2Vec's potion-base-8M, 8 MB as ludwie keeps it,
which ludwie downloads from Hugging Face the first time you type in the palette (the demo fetches it from the site).
Until it is there, and without a network, the palette finds actions by name and reads requests by their words, and says
so in its last line. An action
found by what your words mean, rather than by its name, says so when you point at it. What you type in the palette
stays on your computer.

A track's menu and a section's menu (right-click either in the arrangement) start with what they act on and group
their items under small headers: a track's under Hear, Sound, Write (Recording, for a take) and Sections, a
section's under Hear and Arrange, with the item that removes it in red at the end.

## Keys

The studio can be worked from the keyboard alone. **?** opens the list of every key (also **?** > **Keyboard
shortcuts**), and every action is in the command palette, with its key. Cmd is Ctrl on Windows and Linux.

| key | |
|---|---|
| Cmd+K, Cmd+P | the command palette: every action, by its name or in your own words, what you ask of the song, and the answers to questions about it |
| ? | the keys, in a window |
| Space | play or pause |
| Home | back to the start |
| L | loop the song or the selected section |
| N | a new song |
| Cmd+O, Cmd+S | open a song; save it (download it in the demo) |
| Shift+Cmd+S | save the project as another, under a name and in a folder you choose (in the app) |
| R | record a take |
| I | add a recording, or sample one |
| T | add a track |
| Shift+R | Infinite Radio |
| P | play from a phone |
| C | the chat with an assistant |
| Shift+N | open an example song |
| Shift+Space | stop |
| Cmd+Enter | render the song (in the script editor: run the script) |
| Shift+V, Shift+E | try variations; improve the song (both start a job, which Shift keeps from a stray key) |
| Shift+F | fix what the critic found |
| Shift+Cmd+E | release the song |
| 1 to 6, 9 | the tabs: Drums, Instruments, Notes, Chords, Mixer, Sounds; Log |
| 7, 8 | the Script view, the Signal flow view; the same key again, back to the arrangement |
| G | the Signal flow view, and back to the arrangement |
| B | the arrangement's paint tool: a click switches a cell, dragging along a row paints the rest |
| Cmd+Z, Shift+Cmd+Z | undo, redo |
| Tab, Shift+Tab | the next control, or the one before |
| Space, Enter | press the control that has the keyboard |
| arrows | a knob or a fader that has the keyboard up or down (Shift: finer) |
| ← → | select the previous or next section |
| ↑ ↓ | select the track above or below: with the section, a cell of the arrangement |
| Enter, Delete | switch the selected cell's track on or off in its section; off |
| Escape | let go of the control that has the keyboard; then close the window on top; then back to the arrangement from another view; then let go of the selected track |
| Alt+↑ Alt+↓ | in the script editor: the number at the cursor up or down by its last digit (Shift: ten times as much), and the script runs |

A control that has the keyboard has an orange ring, and keeps Space, Enter and the arrows for itself: the keys of the
studio's actions work again once Escape lets go of it. The keys work while no field is being typed in.

The app's window speaks to your system's screen reader (VoiceOver, Narrator, Orca): each control says what it is,
what it is called and its state, a knob or a fader its value. In a browser, **?** > **Speak what has the keyboard**
has the page say aloud the control Tab moves to, and is kept for the next time.

## The app on your computer

The app's window is there as your other apps are. Its title is the song's. On a Mac, the studio's top bar is the
window's title bar, with the window's buttons at its left: drag the bar by any empty part of it to move the window,
and double-click it to zoom the window (or to minimize it, if that is what your Mac does with a title bar). The
keyboard's media keys, and the system's Now Playing (Control Center on a Mac, the media overlay on Windows, a Linux
desktop's media controls), play and pause the song, Stop takes it back to the start, Next and Previous go to the
section after or the start of this one (or the one before, in its first two seconds), and they show its title, genre
and length, and where it is as it plays and as you seek. When something takes the studio a while (Improve, a remake, listening to a recording) and it
is done after another window came in front of it, a notification says so, with what the log said of it, and the Dock
or the taskbar asks for your attention; so does an assistant that asks for a take. A render after an edit, a few
seconds, says nothing, and a job that follows another (the render after Improve) is one of its own.

## When something does not work

`ludwie doctor` checks the installation. If the studio window opens but stays empty, the engine may not have
started: `ludwie serve` prints why. [Troubleshooting](../guide/troubleshooting.md) has more.
