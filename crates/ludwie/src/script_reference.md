# ludwie script

A ludwie script is [Rhai](https://rhai.rs) (JavaScript-like: `let`, `if`, `for`, closures `|x| ...`, maps
`#{ k: v }`, arrays `[a, b]`) with two kinds of functions: **song edits** that change the current song, and
**patterns** in [Strudel](https://strudel.cc)-style mini-notation that become tracks. Every sound is real audio:
synthesized in code (drum voices, synth presets) or recorded (Apple Loops one-shots, your files). Notes are only the
score.

A script runs against the current song and changes only what it names. `get_song` (MCP) or `GET /api/script` prints
the whole song as a script; running that script on the song changes nothing, so it is also the way to read a song.

## Starting

| | |
|---|---|
| `song("house")`, `song("trap", 7)` | generate a new song (genre, seed) |
| `song("techno", #{ seed: 3, bpm: 130, key: "F minor", loops: true, short: true, samples: 0.5 })` | with options: `loops` builds it around a family of Apple Loops, `samples` (0..1, default 0.75) is the chance each drum lane is cut from a recording rather than synthesized |
| `song("house", #{ sampled: true, sample_search: "70s soul" })` | built on samples gathered from free libraries (a script downloads none: `new_song` or `ludwie samples gather` gathers them): a phrase it takes its key, tempo and chords from, played up or down by whole semitones as a sampler plays it, a break, a texture; `sampled: false` makes trip-hop of its own sounds; `sample_search` plays the phrases gathered for those words |
| `blank("house")` | an empty song: the genre's tempo, one 8-bar section, progression `A` = the tonic chord, no tracks |

Without either, edits apply to the current song (a blank house song when there is none). Option maps are checked:
an option a function does not know is an error, not ignored.

## Song edits

| | |
|---|---|
| `title("Night Drive")` | |
| `tempo(124)` | BPM 40..240 |
| `key("A minor")` | also `"F#m"`, `"Eb"`, `"D dorian"`, `"C# phrygian"`. Progressions are Roman numerals, so they follow (a slash bass moves with them). A change of mode moves diatonic chords to the new mode on their degree and keeps borrowed chords' sound (`bIII` in F major is `III` in F minor); tonal loops are re-pitched |
| `swing(0.56)` | 0.5 straight, 0.66 triplet feel |
| `humanize(0.3)` | how loosely it is played, 0..1: each hit drifts off the grid as a player's does (with the hits around it, a 1/f drift; about 15 ms at 1, the kick less, the hats more) and its velocity varies |
| `prog("A", "i7 VImaj7 iv7 v7")` | a progression, one chord per `bars_per_chord` bars. Roman numerals (`i ii° III bVII V/V iiø7`), slash chords (`VI/A`, `F/A`) or chord names (`Am7 Fmaj7 Dm7 Em7`, converted to numerals in the current key). Sections play progression `A` unless they say otherwise; breaks play `B`, or `A` when there is no `B` |
| `bars_per_chord(2)` | how many bars each chord of every progression lasts (1..8) |
| `drum("kick", "x...x...x...x...")` | a drum lane's `main` pattern: `X` accent, `x` hit, `o` ghost, `1`-`9` velocity 0.1-0.9, `.` rest, `\|` bar line (ignored); 16 steps per bar |
| `drum("hat", "sparse", "..x...x...x...x.")` | another variant (sections pick a variant: `main`, `sparse`, `alt`, `half`, ...) |
| `drum("hat", "main", "x.x.x.x.x.x.x.x.x.x.x.x.x.x.x.x.", 32)` | 32 (or 48 for triplets) steps per bar. A new lane needs a drum word as its name (`kick`, `bd`, `snare`, `hat`, `ohat`, `clap`, `perc` ...): the name gives its sound and its role |
| `trig("hat", 14, #{ ratchet: 3, ramp: -1, cond: "1:2" })`, `trig("snare", "main", 12, #{ flam: 18 })` | what a step does beyond striking (step: sixteenths from 0): `v`, `prob` 0-1 (drawn each time round), `cond` (`always`, `a:b` the a-th time round of every b in a section, `first`, `last`, `!first`, `!last`), `ratchet` 1-8 strokes in its sixteenth and `ramp` -1 fading to 1 swelling, `flam` ms, `nudge` -0.5-0.5 sixteenths, and the locks `pitch` (semitones), `decay` (x0.1-4), `tone` (-1-1), `pan`; an empty map clears it, a step without a hit gets one |
| `lane("hat", #{ length: 12, speed: 1.5, swing: 0.6, groove: "dilla", groove_amount: 0.7 })` | a drum lane's own time and feel: `length` in sixteenths before it starts again (up to its pattern's; 0: its pattern's; 12 against 16 is a polymeter), `speed` 0.125-4 (2: its steps as 32nds), `swing` 0.5-0.8 (0: the song's), `groove` (`straight`, `swing54` `swing58` `swing62` `swing66` `swing71`, `shuffle`, `dilla`, `push`, `lazy`, or one of the song's; `""` none) and `groove_amount` 0-1; a lane in a groove takes no swing from the song; `late` -80-80 ms behind the beat, every hit alike (ahead, below zero: `lane("snare", #{ late: 20 })` lays the backbeat back); `genre`, the genre whose drummer it plays as, which another take of it is written from (`""` the song's; a lane generated from another genre's drums has it) |
| `groove("funk", "loops/funk.wav")`, `groove("funk", "loops/funk.wav", 96)`, `groove("lean", #{ timing: [16 beats], accent: [16 factors] })` | a groove kept with the song for `lane()`: heard in a recording's drums (where each sixteenth lands and how hard; its tempo the one given, else one in the file's name such as `92bpm`, else heard, when a loop's can come out twice or half), or a table (`timing` -0.25-0.25 beats, `accent` 0-2) |
| `drums_from("beat.wav")`, `drums_from("beat.wav", #{ bars: 2, variant: "played", bpm: 92 })` | a beat in a recording, played or beatboxed, into the song's kick, snare (else clap) and hat lanes: each hit heard and named, set on the recording's grid (its tempo given, else in its name such as `92bpm`, else heard), folded into `bars` bars (1, 2 or 4), written as the lanes' `variant` (main); a step hit only some times round gets that `prob` |
| `drum_sound("kick", "tr909:bd")`, `drum_sound("snare", "cp")`, `drum_sound("kick", "bd", "tr808")`, `drum_sound("perc", "/Users/me/Samples/rim.wav")` | what a lane plays: a synthesized drum word, a kit sound from the packs (optionally with a bank), or a sample file; on a lane the song does not have, it adds one of any name, silent until `drum()` writes its steps |
| `notes("lead", "A", [[0, 0.5, 69], [0.5, 0.5, 72, 0.6]])`, `clear_notes("lead", "A")` | a part's notes over a progression written out, each `[start, length, pitch, velocity]` (beats from the cycle's start; velocity 0.8 when left out); an empty list rests; `clear_notes` hands it back to the theory engine |
| `part("bass", #{ style: "syncopated", preset: "reese", register: [28, 48], density: 0.6, seed: 5 })` | a part written by the theory engine: any subset of `role style preset register density seed rate late` (`late`: ms behind the beat, -80 to 80). `seed` rewrites it. On a song without that part (a blank one), any part the genre has is added first; with `role` (`bass chords pad keys lead arp`), a part of your own under any name: `part("lead2", #{ role: "lead" })`. `harmonizes: "lead"` makes a chords, pad or keys part play chords under that part's melody that fit it and the song's chords: `style: "block"`, a chord under each of its notes, or a chord style's rhythm |
| `rack("bass", [#{ sound: "sub_bass", band: [0, 100], duck: 0.8 }, #{ sound: "reese", band: [100, 1000], fx: [...] }, #{ sound: "saw_lead", band: [1000, 0], level: -8, transpose: 12 }])` | a track several sounds play at once, each its own layer of the track's notes: `sound` (as `drum_sound` or a part's `preset` names one, with `bank`), `band` it keeps (`[low, high]` in Hz, 0 for no edge; bands meeting at an edge add up to the whole), `level` in dB against the others (each first made as loud as the rest over its band), `pan`, `transpose` (semitones), `duck` under the kick on its own (0-1) and `fx` (its own chain, after its band: a `tremolo` or `gate` there pulses that band alone). The rack sums them before the track's own chain. A part, a drum lane, or a pattern track's sound (`"beat.kick"` when it plays several); 1 to 8 layers |
| `mix("lead", #{ level: -3, pan: 0.2, reverb: 0.3, delay: 0.15, duck: 0.4, mute: false, solo: false, bus: "music" })` | level in dB from the role's target; sends 0..1; `duck` = sidechain from the kick; `bus` the bus it plays into (`drums bass music fx`, or one of your own) |
| `mute("hat")`, `unmute("hat")`, `solo("lead")`, `unsolo("lead")`, `remove("perc")` | while any track is soloed, only soloed tracks play (and get judged) |
| `master(#{ lufs: -9, ceiling: -1, fx: [...] })` | loudness target of the master, and its chain of effects (below) |
| `track("hats", s("[~ hh]*4"))` | a pattern track (below); replaces any track of that name. A new track plays in every section with energy 0.6 or more, or in every section when no section lists any tracks yet |

Part styles, by the part's role: bass `sustain pulse root8 offbeat octave rolling syncopated acid reese`, the 808s
`kick_follow glide drill`, and the genres' idioms `one_drop steppers slap funk disco garage dembow afro log_drum walking
neo_soul soul rnb gfunk boom_bap lofi two_step jungle_dub halftime dub house_organ deep tech new_jack grime trip_hop
big_beat rock drive` (each played as that genre's bassists play, in phrases that end on a turnaround; `seed` gives
another take) · chords, keys and pads `sustain half stabs offbeat pump syncopated charleston`, and the genres' comping
idioms `house_piano gospel lofi_comp trap_keys rnb_keys ballad bubble skank scratch strum palm chug highlife arpeggio
legato ostinato pizzicato disco_strings tremolo brass_stabs` · arps `up down updown random pinky` (with `rate`, the note length in beats: 0.25 is sixteenths) · leads `motif`, and the genres' lead idioms `gfunk_whine trap_bells drill_melody afro_flute dembow_hook synth_lead trance_lead organ_riff disco_hook horn_riff reggae_horns riff garage_chop lofi_melody rnb_runs rock_lead ambient_line techno_stab phonk_cowbell piano_riff`. A preset is any synth preset
or sampled instrument (below).

### Form

```js
form([
  sec("intro", 8, "kick hat pad").filter_in(),
  sec("build", 8, "kick hat bass").build(),           // riser, snare roll, highpass sweep
  sec("drop", 16, "*").impact(),                       // "*" = every track; crash + impact on the downbeat
  sec("break", 8, "pad chords").prog("B").gap(),       // a beat of silence before the next section
  sec("drop", 16, "*").energy(1.0).variant("alt"),     // repeated names become drop2, drop3 ...
  sec("outro", 8, "kick hat"),
]);
section("drop", #{ energy: 0.9, layers: "kick bass lead", fills: true });   // edit one section by name or index
layer("break", "lead", true);                                               // switch one track on/off in a section
```

Section kinds: `intro verse build drop break hook groove outro bridge` (a bridge plays chords of its own, written for
it, that lead into the next section). Section methods: `.name(s) .energy(0..1) .prog(name)
.variant(name) .build() .gap() .impact() .fills() .filter_in()` (each flag also takes `true`/`false`); `.build("roll+riser")`
stacks build-up styles, `.build_bars(4)` builds over the section's last 4 bars, and `.gap(2)` holds 2 beats of silence.

### Effects

Every track, bus and the master has a chain of effects, which a script sets whole; each effect is a map named by `fx`,
as `blueprint.json` keeps it:

```js
fx("lead", [#{ fx: "saturate", kind: "tape", drive_db: 6 }, #{ fx: "delay", beats: 0.75, feedback: 0.4, mix: 0.25 }]);
bus("keys", [#{ fx: "compressor", threshold_db: -20, ratio: 3, attack_ms: 10, release_ms: 120 }]);  // a bus of your own
mix("pad", #{ bus: "keys" });
master(#{ fx: [#{ fx: "eq", bands: [#{ kind: "highpass", freq: 30 }] }, #{ fx: "limiter", ceiling_db: -1, release_ms: 50 }] });
send_fx(#{ reverb: #{ fx: "reverb", decay: 5, predelay_ms: 30, mix: 1 } });          // what the reverb send feeds
fx("bass", [#{ fx: "parallel", dry: 1, chains: [                                    // side by side, each as loud as its amount
  #{ amount: 0.5, fx: [#{ fx: "compressor", threshold_db: -30, ratio: 10, attack_ms: 1, release_ms: 60 }] },
  #{ amount: 0.3, fx: [#{ fx: "saturate", kind: "fold", drive_db: 18 }, #{ fx: "filter", mode: "hp", cutoff: 700 }] },
] }]);
fx("pad", [#{ fx: "reverb", decay: 4, mix: sections(0.15, #{ build: [0.15, 0.6], "break": 0.5 }) }]);
```

Effects and their settings (default): `gain db` · `eq bands: [#{ kind, freq, gain_db, q }]` · `filter mode (lp hp bp
notch ladder) cutoff res (0) drive (1) mix (1)` · `band low_hz high_hz` (only those frequencies, 0 for no edge, through
crossovers that let bands meeting at an edge add up to the whole: in a `parallel`'s chains, each band of one sound
treated on its own) · `compressor threshold_db ratio attack_ms release_ms knee_db makeup_db
mix` · `limiter ceiling_db release_ms` · `saturate kind (tanh tube tape hard fold) drive_db mix` · `bitcrush bits
downsample (1) mix` · `reverb decay damping predelay_ms width (1) mix lowcut (250)` · `delay beats feedback damping
pingpong mix` (the repeats' level on top) · `chorus rate_hz depth_ms delay_ms mix` · `flanger` and `phaser` (with
`feedback`, a phaser's `stages depth`) · `width width mono_below_hz` · `tremolo` and `auto_pan beats depth` · `gate steps
step_beats depth smooth_ms` · `transient attack_db sustain_db` · `tape wow flutter drive_db lowpass_hz` · `vinyl crackle
hiss_db` · `tape_stop`, `reverse start len` and `stutter start len slice` (beats) · `parallel chains: [#{ fx: [...],
amount }] dry` · `tune strength (1) speed_ms (40) humanize (10) vibrato (1) scale ("chords" "key" "chromatic" or
#{ notes: [...] })`, a voice moved onto the notes it means · `off effect`: an effect switched off, kept in its place with
its settings and not heard (`#{ fx: "off", effect: #{ fx: "gain", db: 3 } }`).

These settings can move: `gain db`, `filter cutoff res`, `saturate drive_db`, `bitcrush bits`, `delay feedback`,
`width width`, a `parallel`'s `amount` and `dry`, a `tune`'s `strength`, and every `mix`. A setting that moves is a curve of `[beat, value]`
points from the song's start (`[[0, 400], [32, 8000]]`), or `sections(rest, #{ section: value })`: a value held
through each section named (by name, or every section of a kind), several moved through across it (`[0, 1]`,
`[0, 1, 0]`), `rest` elsewhere; it follows the form when sections move. Quote `"break"` as a key (or write
`breakdown`). The printed song lists every chain.

## Patterns

A pattern is a cycle of events; **one cycle is one bar**. Each section starts its patterns from their first cycle.

| constructor | events are |
|---|---|
| `s("bd sd [~ bd] sd")`, `sound(...)` | sounds by name |
| `note("c3 e3 g3")`, `note("<a1 f1 c2 g1>")`, `note("60 64 67")` | pitches (names with octave, default octave 3, or MIDI numbers) |
| `n("0 2 4 7")` | scale degrees (scale from `.scale()`, default: the song's key) |
| `chord("<Am7 Fmaj7 C G>")`, `chord("<i VI III VII>")`, `chord("prog")` | chords: names, Roman numerals, or `prog` / `prog:B` = the song's progression at that moment |
| `seq("1 0 1 1")` | plain values (for `.struct`, `.mask`, `.gain` ...) |
| `stack([a, b])`, `cat([a, b])`, `silence()` | layer patterns / one per cycle |

### Mini-notation (inside the strings)

| | |
|---|---|
| `a b c` | a sequence dividing the cycle |
| `~` or `-` | rest |
| `[a b]` | a group in one step |
| `<a b c>` | one per cycle (alternation) |
| `a, b` | play together (at the top level or inside `[ ]` / `< >`) |
| `a \| b` | pick one at random per cycle |
| `a*4`, `[a b]/2` | faster / slower |
| `a@3` | weight (takes 3 steps) |
| `a!3`, `a !` | repeat |
| `a?`, `a?0.3` | drop at random (50 % / 30 %) |
| `a(3,8)`, `a(3,8,2)` | euclidean rhythm (pulses, steps, rotation) |
| `a _ _` | hold over the next steps |
| `bd:3` | sample / variation 3 of `bd`; `tr808:sd` (a kit sound) and `F/A` (a slash chord) are single words |

### Pattern methods

| | |
|---|---|
| `.fast(2) .slow(2) .late(0.25) .early(0.125) .rev() .ply(2)` | time |
| `.every(4, \|x\| x.fast(2))`, `.lastOf(4, \|x\| x.rev())` | transform every n-th cycle (first / last of n) |
| `.sometimes(f) .often(f) .rarely(f) .almostNever(f) .almostAlways(f) .sometimesBy(0.3, f)` | transform random events |
| `.off(0.125, \|x\| x.add(12))` | a shifted, transformed copy on top |
| `.superimpose(\|x\| x.add(7))` | a transformed copy on top |
| `.degrade() .degradeBy(0.3)` | drop random events |
| `.struct("x ~ x x")`, `.mask("1 0 1 1")`, `.euclid(3, 8)`, `.euclidRot(3, 8, 2)` | rhythm from another pattern |
| `.gain(0.8) .velocity("1 0.6") .legato(0.5) .add(2) .transpose(-12)` | per event; numbers or patterns (`.gain("1 0.7 0.9 0.7")`). `add` adds to the value (scale degrees on `n()`, semitones on `note()`); `transpose` is always semitones |
| `.n("0 1 2")` | on sound patterns: which variation (`bd:0 bd:1 ...`) |

### Track settings (on the pattern a track plays)

| | |
|---|---|
| `.s("808")`, `.sound("pluck")` | the instrument for note / degree / chord patterns |
| `.bank("apple")` | drum names cut from Apple Loops recordings instead of synthesized |
| `.scale("A:minor")`, `"D:dorian"`, `"E:minor:pentatonic"`, `"C:blues"` | scale for `n()` |
| `.octave(4)` | octave for `n()` |
| `.voicing()`, `.voicing(48, 72)` | voice chords with voice leading in a range (MIDI) |
| `.arp("up")`, `"down"`, `"updown"` | arpeggiate chords over each event |
| `.root()` | chords play only their root (or slash bass) in octave 2 (`.octave(n)` moves it): a bass line that follows `chord("prog")` |
| `.level(-3) .pan(-0.4) .room(0.3) .delay(0.2) .duck(0.5) .lpf(1200) .hpf(200) .crush(8) .distort(6) .amp(30) .cab("sm57")` | mix and inserts |
| `.role("lead")` | mixing role when it is not obvious (kick, snare, clap, hat, perc, bass, chords, pad, lead, arp, keys). Without it: a drum word anywhere in the sound's name gives its drum role (`tr808:sd` is a snare), percussion from the packs is `perc`, bass presets and low notes are `bass`, chord patterns are `chords`, the rest `lead` |

### Sounds

- Drums (synthesized; `.bank("apple")` cuts them from recordings): `bd kick sd snare cp clap hh ch hat oh ohat rd ride
  cr crash lt mt ht tom rim rs sh shaker cb cowbell snap perc`.
- Real drum machines and kits from the sample packs: `s("bd*4, [~ sd]*2, hh*8").bank("tr909")`. Banks: `tr909`
  (`909`), `tr808` (`808`), `tr707` (`707`), `acoustic` (a recorded rock kit), `uzu`; `bd:2` picks a variation.
- Synth presets: see `catalog` / `GET /api/sounds` (e.g. `808 sub_bass reese acid moog_bass fm_bass pluck supersaw
  saw_lead pwm_lead whistle brass_lead pad solina glass_pad vowel_pad epiano tine_piano clav keys organ rock_organ bell
  fm_marimba mallet`).
- Sampled instruments, when their packs are installed (`ludwie-packs install --defaults`): `piano upright rhodes
  wurlitzer cp80 hammond church_organ` · `string_ensemble violins violas cellos contrabass pizzicato spiccato brass
  brass_stabs trumpet horn trombone tuba woodwinds flute oboe clarinet bassoon piccolo harp timpani` · `marimba vibes
  xylophone glock bells kalimba` · `upright_bass electric_bass synth_bass guitar nylon_guitar electric_guitar
  jazz_guitar` · `choir voice sax harmonica` · percussion `bongo conga cajon tambourine shaker claves cowbell woodblock
  triangle gong`. `pack:instrument` picks one exactly (`vsco2:violins`). Names that are also synth presets (`epiano
  organ strings keys pad warm_pad`) or drum words (`shaker cowbell`) play the synthesized sound: ask for the recording
  by another name (`rhodes`, `hammond`, `string_ensemble`) or as `pack:instrument` (`ludwie-packs instruments` lists
  them). `lead` is the sampled square lead; the synth leads are `square_lead`, `supersaw` and the others above. Parts take them too: `part("chords", #{ preset: "piano" })`.
- An audio file plays as a sampler through `.s(path)`: `note("c4 ~ c4 [c4 c4]").s("/Users/me/Samples/vox.wav")`
  (`c4` plays it as recorded, other notes re-pitch it). Paths cannot go inside mini-notation strings.
- Words a pattern cannot read are errors: `note("c3 zz")`, `chord("H7")`, `n("0 e")` say what they expected.

## Examples

```js
// a beat from nothing
blank("house"); tempo(122); key("A minor");
track("drums", s("bd*4, [~ cp]*2, [~ hh]*4, hh*16?0.2").gain("1 0.8"));
track("bass",  note("<a1 a1 f1 g1>").struct("~ x ~ x ~ x ~ [x x]").s("808").legato(0.8));
track("keys",  chord("<Am9 Fmaj7 Dm9 Em7>").struct("x ~ ~ x ~ ~ x ~").voicing().s("epiano").room(0.25));
track("lead",  n("<[0 2 4 7] [4 7 9 7]>").scale("A:minor").octave(4).s("pluck").delay(0.3).every(4, |x| x.rev()));
form([sec("intro", 8, "drums keys"), sec("drop", 16, "*").impact(), sec("break", 8, "keys lead"), sec("drop", 16, "*")]);
```

```js packs
// real instruments (needs the sample packs)
blank("lofi"); tempo(84); key("D minor"); swing(0.58);
track("drums", s("bd ~ ~ bd, ~ sd, hh*8?0.15").bank("tr808").gain("1 0.7"));
track("keys",  chord("<Dm9 Gm9 Bbmaj7 A7>").voicing(50, 72).s("rhodes").room(0.3).late(0.02));
track("bass",  note("<d2 g1 bb1 a1>").struct("x ~ ~ x ~ x ~ ~").s("upright_bass"));
track("lead",  n("<[4 ~ 2 0] [~ 4 5 4]>").scale("D:minor:pentatonic").octave(4).s("vibes").delay(0.25).sometimes(|x| x.ply(2)));
track("pad",   chord("<Dm Gm Bb A>").voicing(48, 70).s("string_ensemble").level(-6));
form([sec("intro", 4, "keys pad"), sec("groove", 16, "*"), sec("break", 8, "keys lead pad"), sec("groove", 16, "*")]);
```

```js
// edit a generated song
tempo(126); key("F minor");
drum("kick", "x...x...x...x..x");
part("lead", #{ style: "motif", preset: "supersaw", seed: 42 });
mix("pad", #{ level: -4, reverb: 0.45 });
section("drop", #{ energy: 1.0 });
```
