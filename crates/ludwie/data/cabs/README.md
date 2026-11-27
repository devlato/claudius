# Guitar cabinet responses

`4x12.json` holds three impulse responses of a guitar cabinet: a Mesa 4x12 with Celestion Vintage 30 speakers, played by
an EVH 5150 III valve amp with its controls flat, as three mics heard it. `sm57` is a Shure SM57 2.5 cm from a speaker
cone, `c414` an AKG C414 2.5 cm from it, and `ribbon` a Peluso R14 ribbon 24 cm back. Each is 25 ms (1,200 taps) at 48
kHz, scaled to unit energy. `fx::Cab` convolves a guitar with one of them (`tone::cab`), and `fx::Amp` comes before it.

They were measured from EG-IPT, the Electric Guitar Instrument Playing Techniques dataset (Zenodo record 15205644,
CC BY 4.0), which recorded the guitar's direct signal and the mics at the same moments. From the bridge pickup's
recordings of 30 picked notes and 10 scratches (drawn by a fixed seed; 32 pairs measure, 8 are held out to check),
each mic's response is the Welch cross-spectral estimate H = sum(conj(X) Y) / (sum(|X|^2) + eps) of the mic signal Y
on the direct signal X: 8192-point Hann frames at 48 kHz, half overlapped, eps a thousandth of the median sum(|X|^2).
It is brought back to time from a millisecond before its peak, faded out from 40 to 80 ms, tapered above 7 kHz,
cut to 25 ms with a fade over its second half, and scaled to unit energy.

Measured with the responses as they ship:

| mic | coherence 80-200 Hz | 200 Hz-1 kHz | 1-3 kHz | 3-5 kHz | 5-8 kHz | held-out error |
|---|---|---|---|---|---|---|
| sm57 | 0.991 | 0.995 | 0.989 | 0.952 | 0.695 | -19.6 dB |
| c414 | 0.996 | 0.995 | 0.990 | 0.954 | 0.687 | -15.6 dB |
| ribbon | 0.994 | 0.991 | 0.975 | 0.949 | 0.253 | -12.2 dB |

The held-out error is the median, over the 8 held-out notes, of the power of the mic signal less its prediction from
the direct signal, under the mic signal's power. The coherence falls above 5 kHz, where the guitar gives little to
measure and the speakers roll off, so the responses are tapered there.

`cargo run --release -p ludwie --example cab_responses -- DIR --out crates/ludwie/data/cabs/4x12.json` measures
them again: it fetches the 160 recordings it needs from the dataset's archive on Zenodo by byte ranges into DIR (files
already in DIR are not fetched again) and prints the table's numbers.
