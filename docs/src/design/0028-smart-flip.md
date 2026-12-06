# 0028 The smart flip

Status: proposed

## Context

A remake built on a recording's sound comes two ways today (`remix`, [0021](0021-every-kind-of-sample.md)):

- a **rework** keeps the recording whole: it plays from its first downbeat to its end, its voice and chords as they
  are, its form bar for bar, and the genre plays its drums and bass under it;
- a **flip** makes a new song of the genre on pieces of it: its hook as the phrase, another passage, its drums as a
  break, a flip of its bars on the hook's chords, its sung phrases, in the genre's own form.

A producer remaking a song does neither all the way. They keep the parts that make the song itself (the chorus people
sing, the line everyone knows) and flip the rest; they add what the genre has and the song does not (a break before
the last chorus, a build into a drop, a drop where the chorus was); and they cut on the song's phrases, never inside a
word.

devlato, 24 November 2026, asked for "a smart flip option": one that understands how to flip a song, does "a mix of
flip into genre / remake as genre", and adds sections between the verses wherever the song allows it, each song read
for itself.

A rework of a song whose form is far from the genre's (a ballad as drum and bass) is the ballad with drums under it;
a flip of a song with a strong chorus can lose it. Neither reads the song first and decides.

## Decision

1. **A third way, the smart flip.** `remake` takes `how`: `rework`, `flip` or `smart` (the old `flip` flag still read
   as before: true is `flip`, false or none `rework`). The studio's remake offers the three, the smart flip first
   once it has passed its benchmark.
2. **It reads the recording's form first.** From the analysis it already makes: the sections and their kinds (verse,
   chorus, instrumental, intro, outro), which repeat (`structure`), where the voice sings and where it rests (the
   phrases `cuts::sung` finds, from the separated voice in the app), and how much each section stands for the song: how
   alike it is to the whole recording (CLAP, as the remake benchmark's recognizability), how loud, and how often it
   comes back.
3. **It decides section by section.** A section that stands for the song most (the chorus, the hook, the line that
   comes back) is **kept**: it plays as a rework plays it, whole, its voice and its chords, the genre's drums and bass
   under it. The others are **flipped**: the genre's parts on pieces of them, as a flip plays them. At least the first
   and the last of the sections that carry the song are kept: its choruses, its drops (the analysis's word for a dance
   track's peaks) and the section its hook is in, so that a song with no chorus keeps its peaks too, and the song stays
   recognizable; at most half of the song's bars are flipped, so that it stays the song.
4. **It adds the genre's sections where the form leaves room.** Between two sections, at a phrase's end where the
   voice rests, it may add what the genre's form has and the song does not: a break before a chorus, a build that lands
   on one, a drop after one, an intro and outro for the DJ in genres that have them. Each added section is the genre's
   own, played on pieces of the recording (its hook as the phrase, its drums as a break), as long as the genre plays
   it (8 or 16 bars) and on the recording's phrase length (a song in phrases of 6 bars gets 6 or 12). It never adds a
   section inside a verse or a chorus, and never more than the genre's form has.
5. **It cuts on phrases.** Every boundary it makes, kept or flipped or added, falls on a downbeat where the voice rests
   (`cuts::sung`'s gaps, as `sample_pieces` cuts), never inside a word; where a section's own boundary falls inside a
   word, the cut moves to the nearest gap within two bars.
6. **It is measured before it ships.** On the remake benchmark (real songs flipped into the benchmark's genres, the
   tuning half then the held-out half), against the rework and the flip of the same songs and seeds: the primary is
   the pair of recognizability (CLAP similarity to the source) and closeness to the genre (KAD against the genre's real
   songs), the smart flip to be no worse than the better of the two on each and better than each on one, with no slice
   (genre, language) worse; the guard is the words cut (none inside a word, on JamendoLyrics' sung songs, as `eval_cuts`
   counts them). The rule is written before the run, as every experiment's is.

The work comes in this order, each its own pull request: the form's reading (which sections stand for the song, where
the voice rests) as a measure with its own test on songs whose structure is known; the decisions and the cuts, behind
`how: smart`; the added sections; then the benchmark, and the studio's offer once it passes.

Rejected:

- **A slider between rework and flip** (how much of the song is flipped). It flips the wrong sections: a share does not
  know which section is the chorus. A person who wants more or less of either still has the rework and the flip.
- **The genre's form with the recording fitted into it.** That is the flip; it loses the song's own form, which is
  what a smart flip keeps where it matters.
- **Asking the person which sections to keep.** The studio already lets a person change any section's source after a
  remake; the smart flip is the remake that makes a good first choice without being told.

## Consequences

- A remake reads more of the recording before it starts: the voice's rests and how much each section stands for the
  song. The app has these from the analysis it already makes; the browser, which has no separated voice, finds the
  rests in the whole mix and says that its cuts are guesses there.
- The smart flip's sections each come from one of two ways, so a song made by it can be changed as either is: a kept
  section's source set to another stretch, a flipped one given another piece.
- Its decisions need the form read right: a chorus heard as a verse would be flipped. The first pull request measures
  that reading on songs whose structure is known, and the smart flip waits for it.
- The remake benchmark grows a third arm, and its runs take a third longer.
