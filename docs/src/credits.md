# Credits

ludwie is built on other people's work: the libraries it is made of, the code it ports, the models it listens with,
the fonts it draws with, the sounds it plays and the research its engine follows. This page names them, each under
its licence. Every library is on [Libraries](credits/libraries.md), which the book writes from Cargo.lock.

## Models

ludwie runs these on the computer itself, on [ONNX Runtime](https://onnxruntime.ai) or, for Cactus's models,
[needle-infer](https://crates.io/crates/needle-infer). Each is downloaded from Hugging Face the first time something
needs it, and none of them writes music: they listen, tag and read
([design 0011](design/0011-meaning-on-device.md), [0014](design/0014-request-model.md),
[0015](design/0015-spoken-requests.md)).

| Model | What ludwie does with it | From | Licence |
|---|---|---|---|
| [CLAP, larger general](https://huggingface.co/laion/larger_clap_general) | the ears: how much a sound, a phrase or a song is like words ("a person singing"), and finding sounds by meaning | LAION ([Wu et al., ICASSP 2023](https://arxiv.org/abs/2211.06687)); the [ONNX export](https://huggingface.co/Xenova/larger_clap_general) is Xenova's | Apache-2.0 |
| [AST, fine-tuned on AudioSet](https://huggingface.co/MIT/ast-finetuned-audioset-10-10-0.4593) | the ears: which of AudioSet's sounds a recording holds | MIT ([Gong, Chung & Glass, Interspeech 2021](https://arxiv.org/abs/2104.01778)); the [ONNX export](https://huggingface.co/Xenova/ast-finetuned-audioset-10-10-0.4593) is Xenova's | BSD-3-Clause |
| [CED-Tiny](https://huggingface.co/mispeech/ced-tiny) | the ears: whether a voice sings in a recording's separated vocals or an instrument the separation left there | Dinkel et al. ([CED, ICASSP 2024](https://arxiv.org/abs/2308.11957)), as its authors export it to ONNX | Apache-2.0 |
| [Basic Pitch](https://huggingface.co/spotify/basic-pitch) | the notes played or sung in a take or a recording | Spotify ([Bittner et al., ICASSP 2022](https://arxiv.org/abs/2203.09893)) | Apache-2.0 |
| [Spleeter, four stems](https://huggingface.co/Best-Practice/spleeter-4stems-onnx) | a recording taken apart into its voice, drums, bass and the rest | Deezer ([Hennequin et al., JOSS 2020](https://doi.org/10.21105/joss.02154)), MIT; the ONNX export is Best-Practice's, Apache-2.0 | MIT, Apache-2.0 |
| [Audiobox Aesthetics](https://huggingface.co/facebook/audiobox-aesthetics) | the critic: how much listeners would enjoy a song, and how well it is made | Meta ([Tjandra et al., 2025](https://arxiv.org/abs/2502.05139)); the [ONNX export](https://huggingface.co/Microck/audiobox-aesthetics-onnx) is Microck's | CC BY 4.0 |
| [potion-base-8M](https://huggingface.co/minishlab/potion-base-8M) | finding a command, a sound or a genre by the meaning of the words for it | Minish Lab ([Model2Vec](https://github.com/MinishLab/model2vec)) | MIT |
| [Needle](https://huggingface.co/Cactus-Compute/needle3) | reading a request in plain words, in the palette | [Cactus Compute](https://github.com/cactus-compute/cactus) | Apache-2.0 |
| [Whistle](https://huggingface.co/Cactus-Compute/whistle) | hearing a request said aloud | [Cactus Compute](https://github.com/cactus-compute/cactus) | Apache-2.0 |

## Code it ports

| Crate | A port of | Licence |
|---|---|---|
| `earshot` | [earshot](https://github.com/Leonxlnx/earshot), the Python library of "ears" for code: its models run on ONNX Runtime, its signal processing (mel front ends, loudness, onsets, the beat grid) written again in Rust | MIT |
| `ludwie` (`dsp::stretch`) | [Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch) 1.3.1 and the STFT of its linear library, by Geraint Luff / Signalsmith Audio: the time-stretch and pitch-shift every recording plays through, in the app and the browser | MIT |
| `whistle` | Cactus's JAX reference for Whistle ([cactus-compute/cactus](https://github.com/cactus-compute/cactus) at `bafcf73`: `whistle.py`, `architecture.py`, `export.py`, `quantize.py`) and the engine's behaviour Cactus documents | Apache-2.0 |
| `earshot`'s stems | [norbert](https://github.com/sigsep/norbert)'s `wiener` and its expectation-maximization, the multichannel Wiener filter Spleeter's MWF option runs | MIT |

ludwie's patterns follow [TidalCycles](https://tidalcycles.org)' and [Strudel](https://strudel.cc)'s mini-notation
and spread Euclidean rhythms with Bjorklund's algorithm as they run it ([design 0004](design/0004-script-language.md)):
the notation is theirs, the implementation ludwie's own, with none of their code.

## Encoders, decoders and the programs it may call

MP3, FLAC and Opus are written by [rusty_mp3](https://crates.io/crates/rusty_mp3),
[flacenc](https://crates.io/crates/flacenc) and [opus-pure](https://crates.io/crates/opus-pure), and Ogg Vorbis by
[libvorbis](https://xiph.org/vorbis/) with [aoTuV](https://ao-yumi.github.io/aotuv_web/)'s and Lancer's tuning
(`aotuv_lancer_vorbis_sys`, BSD-3-Clause), built in ([Exporting](guide/export.md)).
[symphonia](https://github.com/pdeljanov/Symphonia) reads the recordings ludwie opens, and opus-pure decodes the Opus
among them. AAC and Apple Lossless come
from the system's encoder, Core Audio's `afconvert` on macOS, and [ffmpeg](https://ffmpeg.org) elsewhere and for a file
symphonia cannot read, when it is installed: ludwie runs them as programs and ships neither.

## Fonts and icons

| Font | Where | Licence |
|---|---|---|
| [Inter](https://rsms.me/inter/) | the studio's text, and Infinite Radio's page | SIL Open Font License 1.1 |
| [Lucide](https://lucide.dev) | the studio's icons, and Infinite Radio's page's | ISC |
| the fonts egui ships ([epaint_default_fonts](https://crates.io/crates/epaint_default_fonts): Hack, Noto Emoji, Ubuntu, and emoji-icon-font) | the studio, for what Inter does not cover | each its own, as that crate lists them |

## Words

The command palette never takes an English word for a slip of another. The English words it knows
(`crates/ludwie-intent/data/english.txt`) are [SCOWL](https://wordlist.aspell.net)'s list of size 35, in American
and British spelling, from Kevin Atkinson's English Speller Database, whose words come mostly from Alan Beale's 12dicts
and ENABLE2K, both in the public domain. Its notice:

> Copyright 2000-2026 by Kevin Atkinson
>
> Permission to use, copy, modify, distribute, and sell any part of the English Speller Database (ESDB, previously
> known as SCOWLv2), or word lists created from it, is hereby granted without fee, provided that the above copyright
> notice appears in all copies and that both the above copyright notice and this notice appear in supporting
> documentation. Kevin Atkinson makes no representations about the suitability of this database for any purpose. It
> is provided "as is" without express or implied warranty.

## Sounds

The [sample packs](guide/packs.md#the-packs) are public domain, CC0 and CC BY recordings, each credited as its licence
asks ([their credits](guide/packs.md#credits), [design 0007](design/0007-sample-licensing.md)). A song that samples a
recording from [Freesound, Wikimedia Commons, Openverse, ccMixter or Jamendo](guide/online-samples.md#the-libraries)
keeps that recording's credit with what plays it ([credits](guide/online-samples.md#where-they-go-and-credits)).

Karoryfer Samples' Emilyguitar (CC0), an electric guitar that D. Smolken recorded direct, is the guitar for the guitar
amp and cabinet (`emilyguitar:di_guitar`).

The guitar cabinet's responses (`fx::Cab`, `crates/ludwie/data/cabs/`) were measured from
[EG-IPT](https://zenodo.org/records/15205644), the Electric Guitar Instrument Playing Techniques dataset (CC BY 4.0),
which recorded a guitar's direct signal and the mics on its amplifier's 4x12 cabinet at the same moments.

## Research

What the engine draws on, by the part of it that does. A paper new to the engine goes here in the pull request that
uses it.

### Listening to a recording

- Ellis (2007), "Beat tracking by dynamic programming", *Journal of New Music Research* 36(1):
  [doi:10.1080/09298210701653344](https://doi.org/10.1080/09298210701653344). The beats.
- Krumhansl & Kessler (1982), "Tracing the dynamic changes in perceived tonal organization in a spatial representation
  of musical keys", *Psychological Review* 89(4):
  [doi:10.1037/0033-295X.89.4.334](https://doi.org/10.1037/0033-295X.89.4.334). The key.
- de Cheveigné & Kawahara (2002), "YIN, a fundamental frequency estimator for speech and music", *JASA* 111(4):
  [doi:10.1121/1.1458024](https://doi.org/10.1121/1.1458024). The pitch of a voice.
- Mauch et al. (2015), "Computer-aided melody note transcription using the Tony software: accuracy and efficiency",
  TENOR 2015: [paper](https://www.tenor-conference.org/proceedings/2015/04-Mauch-Tony.pdf). The notes a voice sings.
- Moulines & Charpentier (1990), "Pitch-synchronous waveform processing techniques for text-to-speech synthesis using
  diphones", *Speech Communication* 9(5-6):
  [doi:10.1016/0167-6393(90)90021-Z](https://doi.org/10.1016/0167-6393(90)90021-Z). TD-PSOLA, which moves a voice to
  the song's key with its formants kept.
- ITU-R BS.1770, "Algorithms to measure audio programme loudness and true-peak audio level":
  [recommendation](https://www.itu.int/rec/R-REC-BS.1770). Loudness.
- Foote (2000), "Automatic audio segmentation using a measure of audio novelty", ICME 2000:
  [doi:10.1109/ICME.2000.869637](https://doi.org/10.1109/ICME.2000.869637). Where a section starts: the novelty of how
  alike the bars either side are.
- Paulus, Müller & Klapuri (2010), "Audio-based music structure analysis", ISMIR 2010:
  [paper](https://www.audiolabs-erlangen.com/content/05_fau/professor/00_mueller/03_publications/2010_PaulusMuellerKlapuri_STAR-MusicStructure_ISMIR.pdf).
  Sections by novelty, by what repeats, and by what holds alike.
- Goto (2006), "A chorus section detection method for musical audio signals and its application to a music listening
  station", *IEEE Transactions on Audio, Speech, and Language Processing* 14(5):
  [doi:10.1109/TSA.2005.863204](https://doi.org/10.1109/TSA.2005.863204). A chorus is what comes back.
- Smith, Burgoyne, Fujinaga, De Roure & Downie (2011), "Design and creation of a large-scale database of structural
  annotations", ISMIR 2011, and its annotations, SALAMI ([CC0](https://github.com/DDMAL/salami-data-public)), which
  measure where the analysis hears sections start and what they are.

- Nugraha, Liutkus & Vincent (2016), "Multichannel audio source separation with deep neural networks", *IEEE/ACM
  Transactions on Audio, Speech, and Language Processing* 24(9):
  [doi:10.1109/TASLP.2016.2580946](https://doi.org/10.1109/TASLP.2016.2580946). The Wiener filter the stems share a
  recording by.
- Wilkins, Seetharaman, Wahl & Pardo (2018), "VocalSet: A Singing Voice Dataset", ISMIR 2018:
  [doi:10.5281/zenodo.1442513](https://doi.org/10.5281/zenodo.1442513), CC BY 4.0. Its singers' sung excerpts, over
  instrumentals of the Free Music Archive (Defferrard, Benzi, Vandergheynst & Bresson (2017), "FMA: A Dataset for Music
  Analysis", ISMIR 2017: [arXiv:1612.01840](https://arxiv.org/abs/1612.01840)), measure how cleanly the stems take a
  voice apart ([Benchmarks](contributing/benchmarks.md)).

### Sampling a recording

- Bohak & Marolt (2012), ISMIR 2012: [paper](https://ismir2012.ismir.net/event/papers/451_ISMIR_2012.pdf). A singer's
  rests part the phrases.
- Nakano, Ogata, Goto & Hiraga (2008), "Analysis and automatic detection of breath sounds in unaccompanied singing
  voice", ICMPC 2008: [paper](https://staff.aist.go.jp/t.nakano/PAPER/ICMPC2008nakano.pdf). And so do their breaths.
- Jehan (2005), "Creating music by listening", PhD thesis, MIT:
  [thesis](https://dspace.mit.edu/handle/1721.1/42172). A cut goes back to the quiet before an onset.
- Kool, van Hoof & Welling (2019), "Stochastic beams and where to find them: the Gumbel-top-k trick for sampling
  sequences without replacement", ICML 2019: [arXiv:1903.06059](https://arxiv.org/abs/1903.06059). Another take of the
  pieces, and of a flip, drawn among the good ones.
- Stoller, Durand & Ewert (2019), "End-to-end lyrics alignment for polyphonic music using an audio-to-character
  recognition model", ICASSP 2019: [arXiv:1902.06797](https://arxiv.org/abs/1902.06797). JamendoLyrics, the songs whose
  every word is timed, which measure how often a cut falls inside one, and, by their stanzas, where sung sections start
  and which come back.

### Rhythm and feel

- Toussaint (2005), "The Euclidean algorithm generates traditional musical rhythms", Bridges 2005:
  [paper](https://cgm.cs.mcgill.ca/~godfried/publications/banff.pdf). Euclidean rhythms.
- Longuet-Higgins & Lee (1984), "The rhythmic interpretation of monophonic music", *Music Perception* 1(4):
  [doi:10.2307/40285271](https://doi.org/10.2307/40285271). Syncopation.
- Hennig et al. (2011), "The nature and perception of fluctuations in human musical rhythms", *PLOS ONE* 6(10):
  [doi:10.1371/journal.pone.0026457](https://doi.org/10.1371/journal.pone.0026457). The drift a player's timing
  wanders with.

### Effects and the mix

- Bristow-Johnson, "Cookbook formulae for audio equalizer biquad filter coefficients", published by the W3C as the
  [Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/). An equalizer's and a filter's bands, as the renderer
  runs them and the signal flow draws their curves.

### The critic

- Chmiel & Schubert (2017), [doi:10.1177/0305735617697507](https://doi.org/10.1177/0305735617697507); Askin &
  Mauskapf (2017), [doi:10.1177/0003122417728662](https://doi.org/10.1177/0003122417728662). Liking follows an
  inverted U over how familiar and how complex a song is.
- Rolison & Edworthy (2012), [doi:10.1525/mp.2012.29.3.269](https://doi.org/10.1525/mp.2012.29.3.269); Karno & Konečni
  (1992), [doi:10.2307/40285538](https://doi.org/10.2307/40285538); Deliège (1987),
  [doi:10.2307/40285378](https://doi.org/10.2307/40285378). Form and the grouping a listener hears.
- Montecchio, Roy & Pachet (2020), [doi:10.1371/journal.pone.0239418](https://doi.org/10.1371/journal.pone.0239418).
  Where listeners skip.
- Solberg & Jensenius (2016), [doi:10.18061/emr.v11i3-4.5023](https://doi.org/10.18061/emr.v11i3-4.5023); Solberg &
  Dibben (2019), [doi:10.1525/mp.2019.36.4.371](https://doi.org/10.1525/mp.2019.36.4.371). The build and the drop.
- Cheung et al. (2019), [doi:10.1016/j.cub.2019.09.067](https://doi.org/10.1016/j.cub.2019.09.067). Uncertainty and
  surprise.
- Tjandra et al. (2025), [arXiv:2502.05139](https://arxiv.org/abs/2502.05139). Audiobox Aesthetics, above.
- Bogdanov, Won, Tovstogan, Porter & Serra (2019), "The MTG-Jamendo dataset for automatic music tagging", Machine
  Learning for Music Discovery Workshop, ICML 2019: [hdl:10230/42015](http://hdl.handle.net/10230/42015). Its songs,
  released on Jamendo under Creative Commons licences, measure how the critic judges real music, as it is and with a
  flaw put into it, and how ludwie hears their beats and bars ([Benchmarks](contributing/benchmarks.md)).
- Ramires, Font, Bogdanov et al. (2020), "The Freesound Loop Dataset and annotation tool", ISMIR 2020:
  [doi:10.5281/zenodo.3967852](https://doi.org/10.5281/zenodo.3967852). Its loops, under the licences their makers chose,
  with the tempos people annotated, measure how ludwie hears a loop's tempo and where its bars fall.
- McFee et al. (2015), "librosa: Audio and Music Signal Analysis in Python", SciPy 2015:
  [doi:10.25080/Majora-7b98e3ed-003](https://doi.org/10.25080/Majora-7b98e3ed-003). Its beat tracker hears the songs of
  MTG-Jamendo apart from ludwie, as the reference the beat benchmark measures ludwie's bars against.

The [critic's page](engineering/critic.md) says what each of them does in it.
