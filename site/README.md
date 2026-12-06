# site

The landing page, for wherever the site is served: plain HTML, CSS and a little JavaScript, with no
framework and no build step beyond filling in three placeholders. `cargo xtask site` assembles the whole website in
`target/site`: this folder with its placeholders filled in, the book at `/docs/`, the web studio at `/studio/`, and
`/install.sh` and `/install.ps1`.

## Preview

```sh
python3 -m http.server -d site 8000     # http://localhost:8000, placeholders left as they are
node site/tests/serve.mjs --port 8000   # the same with the placeholders filled in, and _headers and _redirects applied
```

`/docs/`, `/studio/` and the install scripts exist only in the assembled site. To see everything:

```sh
cargo xtask site
node site/tests/serve.mjs --port 8000   # serves target/site when it exists
```

`cargo xtask site --sounds`, as the deploy builds it, also makes the instruments the studio demo plays into
`/studio/packs/`: web editions of the sample packs' pianos, strings, guitars, basses and drum machines, some 70 in
24 MB, with their credits in `/studio/packs/CREDITS.txt` ([how](../docs/src/engineering/ui.md#the-demos-instruments)),
and beside them in `/studio/packs-more/` the fuller editions of the same packs, which the engine fetches once its first
song has rendered. Without them the demo plays synthesized sounds.

The players fetch `audio/*.json`, so open the page through a server, not as a file.

## Placeholders

| placeholder | becomes |
|---|---|
| `{{version}}` | the workspace version in `Cargo.toml`, e.g. `0.1.0` |
| `{{site_url}}` | where the site is served, without a trailing slash (the repository variable `SITE_URL`) |
| `{{repo_url}}` | `https://github.com/devlato/claudius` |

`cargo xtask site` replaces them in every text file it copies, `_headers` and `_redirects` included. They appear in
the HTML (install commands, links, Open Graph tags, the `?v={{version}}` on the CSS and JS), in `_redirects`, and in
a comment in `_headers`.

## What is here

- `index.html` and `404.html`. No inline scripts or styles, so the page runs under `script-src 'self'` and
  `style-src 'self'`.
- `radio/index.html`, `assets/radio.js` and `assets/radio.css`: the radio, songs the studio demo's engine writes as
  they play, mixed into each other as a DJ would ([The radio](../docs/src/getting-started/radio.md)). It starts the
  engine (`/studio/ludwie-engine_loader.js`, so it needs the assembled site) through its own Trusted Types policy.
- `assets/`: `site.css`, `site.js` (players, the hero's step grid, install tabs, copy buttons, code colours),
  `noscript.css` (native audio controls and every panel open when JavaScript is off), the logo and the mark, and the
  studio screenshots in `img/`.
- `assets/fonts/`: a subset of Hack, the studio's monospace face (MIT and Bitstream Vera licences, in
  `hack-license.txt`), for code and the LCD readouts. Everything else uses the system's fonts.
- `audio/`: the four demos. Each has the excerpt (`.mp3`), its waveform (`.json`) and the script or the printed song
  that made it (`.rhai`).
- `favicon.svg`, `favicon-32.png`, `apple-touch-icon.png`, `icon-512.png`, `site.webmanifest`, and `og.png`
  (1200×630, the preview image for links). `cargo xtask icons` draws the logo, the mark and the icons; `og.png` has
  the logo at (72, 64), at its own size.
- `_headers` and `_redirects`: what Cloudflare adds to responses and where it redirects, described below.
- `03c41e1284a55508a997e4a91619b032.txt`: the site's IndexNow key. After each deploy, `site.yml` sends the pages of
  the sitemap to IndexNow, which passes them on to Bing, Yandex, Seznam and Naver. The file at the site's root, of
  the key's name and holding it, shows them that the site sent the list. The key is public by design.
- `wrangler.toml`: the Worker that serves the built site on ludwie.com, and sends ludwie.com and www.ludwie.com
  there (not published itself).
- `tests/`, `package.json`, `playwright.config.mjs`: the smoke test. None of
  these belong on the website, and the smoke test checks that the build leaves them out.

The palette, the LCD, the step grid and the section colours come from the studio
(`crates/ludwie-ui/src/theme.rs`); the wordmark is the studio's, outlined from egui's Ubuntu Light.

## Headers and redirects

`_headers` sets a strict Content-Security-Policy on every page: nothing but this site's own scripts, styles, images,
fonts, audio and JSON, no frames, no inline code, and Trusted Types for the DOM. Two paths replace it, because
Cloudflare joins two values of the same header with a comma and a browser then enforces both policies:

- `/docs/*`: mdBook writes inline scripts into every page, and one of them names the content-hashed search index,
  so the policy allows `'unsafe-inline'` scripts and styles there.
- `/studio/*`: `'wasm-unsafe-eval'` to compile the WebAssembly; `'unsafe-inline'` because trunk starts the app from
  an inline module script that names the hashed files of each build; `blob:` audio for the demo's previews.

It also sets `nosniff`, `frame-ancestors 'none'` and `X-Frame-Options: DENY`, a strict referrer policy, a
Permissions-Policy that turns off sensors, camera, microphone and the rest (but for the studio and the phone page,
which may ask for the microphone and MIDI, since they record takes and play keyboards), HSTS, and cache lifetimes: a year for
the files trunk and mdBook name by content hash and for the font, a month for screenshots and audio, a day for this
folder's CSS and JS (their URLs carry `?v={{version}}`). Rename an image or a song to replace it.

`_redirects` gives short links: `/github`, `/issues`, `/releases`, `/license`, `/changelog`, `/docs` to `/docs/`,
`/studio` to `/studio/?mock` (the studio needs `?mock` on a static host, since there is no engine behind it), and
`/install` to the install section.

## Smoke test

```sh
cd site
npm ci
npx playwright install chromium   # once per machine
npx playwright test
```

It serves `target/site` when `cargo xtask site` has built it, otherwise this folder with the placeholders filled in
(`SITE_DIR` picks another folder). The server applies `_headers` and `_redirects` the way Pages does, so a broken
Content-Security-Policy shows up as a console error. It checks that the page loads with no console errors, no CSP
violations, no failed requests and no requests to other sites; that it stays under 300 KB without the audio; that
the players play, pause, play one at a time and seek with the mouse and the keyboard; that every link inside the site
resolves; that the short links redirect; that there is no horizontal scroll at 375 px; and that unknown paths get the
404 page. Against the assembled site it also checks that the tooling is left out, that the docs and the studio demo
start under their own policies, and that the installers are served as text.

To look at the page, `SCREENSHOT_DIR=/tmp/shots npx playwright test screens` writes full-page screenshots at
1440 and 390 px.

## The Worker

The site is static except for one Worker, `worker/index.js`, which answers the studio demo's samples and the relay
between the demo and a phone (`/studio/samples/*` and `/relay/*`; `run_worker_first` in `wrangler.toml` sends only
those paths to it):

| path | what |
|---|---|
| `/studio/samples/search?q=<words>` | Openverse's recordings on Freesound, Jamendo and Wikimedia Commons under CC0 or CC BY, of 12 MB at most, for a few words of letters and digits (`WORDS`), as the demo reads them; a visitor may ask for 30 a minute that the edge has not kept (the `SEARCHES` rate limit in `wrangler.toml`) |
| `/studio/samples/audio/<folder>/<sound>_<user>.ogg` | a Freesound preview, from Freesound's servers |
| `/studio/samples/audio/jamendo/<track>.mp3` | a Jamendo song, from Jamendo's servers |
| `/studio/samples/audio/commons/<a>/<ab>/<file>` | a Wikimedia Commons recording (MP3 or Ogg), from Wikimedia's servers |
| `/relay/<room>?as=host` or `?as=phone` | a WebSocket into a room of the relay (`worker/room.js`, a Durable Object), for pages of the site's own origin: the demo's tab as its host, and the phones playing along with it on `/phone/` |

`cargo xtask site` copies the phone's page into `/phone/` from `crates/ludwie-server/src/phone`, the page
`ludwie serve` serves to a phone on the same Wi-Fi. `tests/serve.mjs` runs the relay's rooms too (`tests/rooms.mjs`
gives them WebSockets), `tests/relay.spec.mjs` tests them, and `tests/demo-phone.spec.mjs` plays from a phone-sized
page along with the demo through one.

It caches both at the edge (searches for a day, audio for a year) and passes on nothing about the visitor. What each
search found it also keeps in a store of its own (the `KEPT` Workers KV namespace in `wrangler.toml`), under the
search's words, for 90 days: a search kept for less than 14 days (a day, when it found nothing) is answered from there
without asking Openverse, and when Openverse is busy, or a visitor has asked too often, a search kept however long ago
is answered from there rather than with no recordings (`x-kept` says so). It searches Openverse as the site's registered
application when the Worker has its id and secret (`wrangler secret put OPENVERSE_CLIENT_ID`, then
`OPENVERSE_CLIENT_SECRET`): a token it asks for and keeps until shortly before it expires, so the site's searches have a
rate of their own rather than the small one anonymous searches share behind the edge, which answered "too many
requests" and left the radio without samples. Openverse grants that rate only once the email address the application
was registered with is verified, by the link in the email Openverse sends it; until then the application searches at
the anonymous rate. Without the id and secret it searches anonymously, as a copy of the site does. `wrangler deploy` publishes it with the assets. `tests/serve.mjs` runs it too, asking Openverse and the libraries
live, and `tests/worker.spec.mjs` tests it with them stood in for. A test in `ludwie-ui` checks that every search a
genre digs with is words the Worker takes.

## The demos

| file | genre | made with |
|---|---|---|
| `golden-pulse` | deep house, 120 BPM, A dorian | `ludwie evolve --genre deep_house --seed 5 --generations 4 --no-library` |
| `paper-lanterns` | lofi, 82 BPM, D minor | `ludwie script paper-lanterns.rhai` |
| `night-shift` | techno, 130 BPM, F minor | `ludwie script night-shift.rhai` |
| `low-light` | drum and bass, 174 BPM, C minor | `ludwie script low-light.rhai` |

Renders are deterministic, so running a script again gives the same song. `golden-pulse.rhai` is the evolved song
printed as a script (`ludwie script - --on <song folder> --print < /dev/null`). The scripts use the sample packs
and no Apple Loops; the page credits the packs whose licences ask for it, from each song's `credits.txt`.

To cut an excerpt and its waveform from a song folder (ludwie's own decoder and encoder, an example of the engine):

```sh
cargo run --release -p ludwie --example excerpt -- analyze out/lofi-paper-lanterns-1   # loudness of every bar
cargo run --release -p ludwie --example excerpt -- cut out/lofi-paper-lanterns-1 paper-lanterns 10 15 site/audio \
  --key "D minor"
```

The waveform JSON holds `peaks` and `rms` (600 values each, 0 to 255, read back from the MP3), the `sections` inside
the excerpt in seconds, and `bpm`, `startBar` and `songBars`, which the players use for their bar readout and the hero
for its step grid. If a demo changes, update its card in `index.html`: the length, the score, the bar readout, the
script and the output.
