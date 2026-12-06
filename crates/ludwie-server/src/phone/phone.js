// ludwie on a phone: pads, keys and a turntable that play the song's own sounds here (so a tap sounds at once,
// whatever the Wi-Fi does), follow the studio's transport, and send what was played back into the song as a take. The
// page reaches its ludwie over HTTP when ludwie serves it, or, with `?room=`, the studio demo in a browser tab,
// through a room of the site's relay (site/worker/room.js), where each request is a message with an answer back.
"use strict";

const $ = (id) => document.getElementById(id);

/** the seconds of the record one turn of the platter plays: 33⅓ turns a minute */
const TURN = 1.8;
/** how many bars of a track a record is, at most (a shorter section gives a shorter one) */
const RECORD_BARS = 2;

let ctx = null;
let song = null;
let mode = "pads";
const hits = new Map();

/** what is said of the studio being out of reach: cleared once it answers again */
const LOST = "no lost";

/** how a failure is said: as the studio out of reach (the link's own failures, and a network's), or as what it is */
function trouble(e) {
  return e.lost || e instanceof TypeError ? LOST : "no";
}

/** a failure of the link to the demo: none of the demo's own answers; a quiet one is only to be asked again */
function unreachable(why, quiet = false) {
  return Object.assign(new Error(why), { lost: true, quiet });
}

/** clears what was said of the studio being out of reach */
function found() {
  if ($("said").classList.contains("lost")) say("");
}

function say(text, kind) {
  const f = $("said");
  f.textContent = text || "";
  f.className = kind || "";
}

/** says what is loading, unless what a take did is being said; the function it returns takes the words back, unless
 * something else has been said since */
function loading(text) {
  if (!$("said").className) say(text);
  return () => {
    if ($("said").textContent === text) say("");
  };
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const ROOM = new URLSearchParams(location.search).get("room");
const link = ROOM
  ? relay(ROOM)
  : {
      get: (path) => fetch(path, { cache: "no-store" }),
      post: (path, body) =>
        fetch(path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }),
    };

/** an answer that came through the relay, read as fetch's are */
function answer(status, body) {
  return {
    ok: status < 400,
    status,
    json: async () => (typeof body === "string" ? JSON.parse(body) : body),
    text: async () => (typeof body === "string" ? body : JSON.stringify(body)),
    arrayBuffer: async () => body,
  };
}

/**
 * Requests to the demo in room `room`, as messages `{id, method, path, body}`; it answers each with `{id, status,
 * body}`, or a sound with the request's id (4 bytes, little-endian) before it. While the room says the demo is gone,
 * a request waits a few seconds, in case the tab comes back.
 */
function relay(room) {
  const waiting = new Map();
  /** what failed waiting for the demo, by id: a take the demo answers after all is still news */
  const failed = new Map();
  let ws = null;
  let opening = null;
  let next = 1;
  /** the room has no demo: it says so, and says when one is back, and what is asked meanwhile goes nowhere */
  let gone = false;
  const fail = (id, why, quiet = false) => {
    const w = waiting.get(id);
    if (!w) return;
    waiting.delete(id);
    clearTimeout(w.timer);
    failed.set(id, w.path);
    if (failed.size > 64) failed.delete(failed.keys().next().value);
    w.no(unreachable(why, quiet));
  };
  const settle = (id, status, body) => {
    const w = waiting.get(id);
    if (!w) {
      // the demo kept its answer while it was away: a take it made after all is said
      if (failed.get(id) === "api/take" && body && typeof body.message === "string") say(`the demo got the take: ${body.message}`, body.ok ? "ok" : "no");
      failed.delete(id);
      return;
    }
    waiting.delete(id);
    clearTimeout(w.timer);
    w.ok(answer(status, body));
  };
  const open = () =>
    new Promise((ok, no) => {
      const s = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/relay/${room}?as=phone`);
      s.binaryType = "arraybuffer";
      s.onopen = () => {
        // a room with no demo says so at once
        ws = s;
        gone = false;
        ok();
      };
      s.onerror = () => no(unreachable("the site's relay cannot be reached"));
      s.onclose = () => {
        ws = null;
        for (const id of [...waiting.keys()]) fail(id, "the connection to the demo closed");
      };
      s.onmessage = (e) => {
        if (typeof e.data !== "string") return settle(new DataView(e.data).getUint32(0, true), 200, e.data.slice(4));
        const m = JSON.parse(e.data);
        if (m.event === "gone") {
          gone = true;
          for (const id of [...waiting.keys()]) fail(id, "the demo is not open");
          say("the demo is not open: open it again and scan its code", LOST);
        } else if (m.event === "back") {
          // a demo joined the room, in place of one gone or of one still there (opened again elsewhere): what was
          // asked of the one before is asked again of it
          gone = false;
          for (const id of [...waiting.keys()]) fail(id, "the demo was opened again", true);
          back();
        } else if (m.id) settle(m.id, m.status, m.body);
      };
    });
  async function ask(method, path, body) {
    if (!ws) {
      opening ??= open().finally(() => (opening = null));
      await opening;
    }
    if (gone) throw unreachable("the demo is not open");
    const id = next++;
    return new Promise((ok, no) => {
      waiting.set(id, { ok, no, path: path.split("?")[0] });
      ws.send(JSON.stringify({ id, method, path, body }));
      // the demo's engine renders a whole song at a time, and what a phone asks for meanwhile waits for it
      waiting.get(id).timer = setTimeout(() => fail(id, "the demo did not answer"), 120_000);
    });
  }
  return { get: (path) => ask("GET", path), post: (path, body) => ask("POST", path, body) };
}

/** the demo answers again: what did not load while it was away is asked for again */
function back() {
  found();
  if (!ctx || !song) return;
  if (!keys.buf) keys.name = "";
  if (!deck.buf) deck.name = "";
  loadSounds();
}

async function sound(url) {
  const r = await link.get(url);
  if (!r.ok) throw new Error(await r.text());
  return ctx.decodeAudioData(await r.arrayBuffer());
}

/** plays `buf` (from `from` seconds, for `secs`) at `v`, `rate` times as fast; returns what stops it */
function play(buf, v, rate = 1, from = 0, secs = undefined) {
  const src = ctx.createBufferSource();
  src.buffer = buf;
  src.playbackRate.value = rate;
  const g = ctx.createGain();
  g.gain.value = v;
  src.connect(g).connect(ctx.destination);
  src.start(0, from, secs);
  return { src, g };
}

// The clock. The server's time in this page's (performance.now()), from the quickest of the last few round trips, and
// the studio's transport: where the song was at a time on the server's clock.

const trips = [];
let offset = 0;
let transport = { playing: false, at: 0, since: 0 };
/** since when the clock has not been reached (the page's time), while it has not */
let lost = null;
/** when the clock last answered (the page's time) */
let reached = 0;

async function tick() {
  const t0 = performance.now();
  try {
    const r = await link.get("api/clock");
    if (!r.ok) throw new Error(await r.text());
    const c = await r.json();
    const t1 = performance.now();
    const trip = { rtt: t1 - t0, offset: c.now - (t0 + t1) / 2 };
    // a studio reloaded, or the demo opened again in another tab, answers for the room with a clock of its own: the
    // last one's round trips say nothing of it, and the quickest of them would set this page's clock seconds off
    if (trips.length && Math.abs(trip.offset - offset) > 1000 + trip.rtt) trips.length = 0;
    trips.push(trip);
    if (trips.length > 12) trips.shift();
    offset = trips.reduce((a, b) => (b.rtt < a.rtt ? b : a)).offset;
    transport = c;
    lost = null;
    reached = t1;
    found();
  } catch (e) {
    // what failed after an answer came for something asked since says nothing of the studio now
    if (t0 < reached || e.quiet) return;
    // a blip on the Wi-Fi keeps the song going as it was; only a studio gone for a while stops it here
    lost ??= performance.now();
    if (performance.now() - lost > 5000) transport = { playing: false, at: 0, since: 0 };
    say(`cannot reach the studio: ${e.message}`, LOST);
  }
}

/** where the song is, in seconds, at `t` on this page's clock; null while the studio is stopped */
function songAt(t) {
  if (!transport.playing) return null;
  return transport.at + (t + offset - transport.since) / 1000;
}

/** how long after a tap its sound is heard, in milliseconds */
function latency() {
  return ctx ? ((ctx.baseLatency || 0) + (ctx.outputLatency || 0)) * 1000 : 0;
}

/** an event's time on this page's clock: as the browser stamps it, or (some web views) stamped with the time of day and
 *  brought onto the page's clock, so that moments a busy page hears of in a burst keep their own times; never later
 *  than now, and now where it says none */
function when(e) {
  const now = performance.now();
  if (!(e.timeStamp > 0)) return now;
  const t = e.timeStamp < 1e11 ? e.timeStamp : e.timeStamp - performance.timeOrigin;
  return Math.min(now, Math.max(0, t));
}

/** the section the song is in at `secs` */
function sectionAt(secs) {
  // a bar's own start, worked out from its seconds, comes back a hair short of it at most tempos
  const bar = Math.floor((secs * song.bpm) / 240 + 1e-9);
  let at = song.sections[0];
  for (const s of song.sections) if (s.start_bar <= bar) at = s;
  return at;
}

// The song: what it has to play, and its sounds, fetched again whenever it changes.

async function watch() {
  for (;;) {
    try {
      const r = await link.get(`api/song?after=${song ? song.version : 0}`);
      if (r.status === 404) {
        song = null;
        $("title").textContent = "No song yet";
        $("where").textContent = "start one in the studio";
        $("rec").disabled = true;
        $("play").disabled = true;
        await sleep(2000);
        continue;
      }
      if (!r.ok) throw new Error(await r.text());
      const s = await r.json();
      if (!song || s.version !== song.version) open(s);
    } catch (e) {
      if (!e.quiet) say(`cannot reach the studio: ${e.message}`, LOST);
      await sleep(e.quiet ? 0 : 3000);
    }
  }
}

function open(s) {
  song = s;
  $("title").textContent = s.title;
  $("rec").disabled = false;
  $("play").disabled = false;
  buildPads();
  fillSounds(s);
  fillRecords(s);
  fillFrom();
  hits.clear();
  keys.name = "";
  deck.name = "";
  if (ctx) loadSounds();
  loadLibrary();
}

/** the samples of the library the turntable can put on (`GET api/library`): `{track, label, kind, bpm, bars, speed}` */
let library = [];

/** the track the record recorded off the microphone goes by: no name of a song's track, which has no ":" */
const MIC = "mic:";
/** the longest a record recorded off the microphone is, in seconds (`ludwie::scratch::MAX_RECORDING` and less) */
const MIC_SECS = 8;
/** where a recording's peak goes: the master's ceiling, 1 dB under full scale (`ludwie::scratch::recorded`) */
const CEILING = 10 ** (-1 / 20);
/** recording a record off the microphone: whether the microphone is opening, what it has heard, and once stopped, the
 * record, its name and the WAV a take of it sends */
const mic = { stream: null, node: null, chunks: [], on: false, opening: false, buf: null, name: "", wav: "" };

/** the library's samples for the song as it is now; a studio without a library (the demo), or older than one, has none */
async function loadLibrary() {
  const version = song.version;
  let got = null;
  try {
    const r = await link.get("api/library");
    // a studio older than the library has no such route: it offers none
    got = r.ok ? await r.json() : r.status === 404 ? [] : null;
  } catch {
    // the studio did not answer: the turntable keeps what it offered
  }
  if (!song || song.version !== version || !Array.isArray(got)) return;
  library = got;
  fillRecords(song);
  fillFrom();
  // the record on the platter goes with the list: a sample turns at the speed the song's tempo needs now, and one the
  // song no longer offers makes way for the record the menu holds
  const sample = fromLibrary(deck.track);
  if (sample) deck.base = sample.speed;
  if (deck.track && $("track").value !== deck.track) {
    deck.name = "";
    if (mode === "deck") loadRecord();
  }
}

/** the sounds the keys can play: the song's parts' own first, then the synths and the instruments */
function fillSounds(s) {
  const select = $("sound");
  const had = select.value;
  select.textContent = "";
  const group = (label, items) => {
    const g = document.createElement("optgroup");
    g.label = label;
    for (const [value, text] of items) {
      const o = document.createElement("option");
      o.value = value;
      o.textContent = text;
      g.append(o);
    }
    select.append(g);
  };
  group("In the song", s.parts.map(([part, sound]) => [sound, `${part}: ${sound}`]));
  group("Synths", s.synths.map((x) => [x, x]));
  group("Instruments", s.instruments.map((x) => [x, x]));
  const all = [...s.parts.map(([, x]) => x), ...s.synths, ...s.instruments];
  const keysPart = s.parts.find(([part]) => /keys|piano|chords/.test(part));
  const pick = [had, keysPart && keysPart[1], "epiano", all[0]].find((x) => x && all.includes(x));
  if (pick) select.value = pick;
}

/** The records the turntable can cut, by what they are: the song's samples and voices first, its parts, its beats,
 * then the whole mix (`ludwie_api::records`), and then samples from the library (`library`); never a drum lane alone.
 * A studio older than that sends only its tracks, which go in as parts, the drum lanes left out. */
function fillRecords(s) {
  const select = $("track");
  const had = select.value;
  const records = s.records || s.tracks.filter((t) => !s.lanes.includes(t)).map((t) => [t, "part"]);
  const label = { sample: "Samples", voice: "Voices", part: "Parts", beat: "Beats", mix: "The mix" };
  select.textContent = "";
  for (const kind of Object.keys(label)) {
    const these = records.filter(([, k]) => k === kind);
    if (!these.length) continue;
    const g = document.createElement("optgroup");
    g.label = label[kind];
    for (const [track] of these) {
      const o = document.createElement("option");
      o.value = track;
      o.textContent = track === "*" ? "the whole song" : track;
      g.append(o);
    }
    select.append(g);
  }
  const own = [
    ["Recorded", mic.buf ? [[MIC, "your recording"]] : []],
    ["From the library", library.map((r) => [r.track, r.bpm ? `${r.label} · ${Math.round(r.bpm)} BPM` : r.label])],
  ];
  for (const [heading, these] of own.filter(([, these]) => these.length)) {
    const g = document.createElement("optgroup");
    g.label = heading;
    for (const [track, text] of these) {
      const o = document.createElement("option");
      o.value = track;
      o.textContent = text;
      g.append(o);
    }
    select.append(g);
  }
  const names = [...records.map(([t]) => t), ...own.flatMap(([, these]) => these.map(([t]) => t))];
  if (names.includes(had)) select.value = had;
  else if (names.length) select.value = names[0];
}

/** the sample of the library record `track` is, if it is one */
function fromLibrary(track) {
  return library.find((r) => r.track === track);
}

/** the sections a record can be cut from: those the chosen track plays in; a sample from the library, or a recording,
 * from its start */
function fillFrom() {
  const track = $("track").value;
  const from = $("from");
  from.disabled = track === MIC || !!fromLibrary(track);
  if (from.disabled) return fill(from, [0], () => [0, "from its start"], []);
  const playing = song.sections.filter((x) => x.layers.includes(track));
  fill(from, playing.length ? playing : song.sections, (x) => [x.start_bar, `${x.name}, bar ${x.start_bar + 1}`], []);
}

/** `select` offering `items` (as [value, label]), keeping what it had, or else the first of `liked` there is */
function fill(select, items, entry, liked) {
  const had = select.value;
  select.textContent = "";
  for (const x of items) {
    const [value, label] = entry(x);
    const o = document.createElement("option");
    o.value = value;
    o.textContent = label;
    select.append(o);
  }
  const values = items.map((x) => String(entry(x)[0]));
  const pick = values.includes(had) ? had : liked.map(String).find((v) => values.includes(v));
  if (pick !== undefined) select.value = pick;
}

async function loadSounds() {
  if (!song) return;
  const v = song.version;
  await Promise.all(
    song.lanes
      .filter((lane) => !hits.has(lane))
      .map(async (lane) => {
        try {
          const b = await sound(`api/hits/${encodeURIComponent(lane)}`);
          if (song && song.version === v) hits.set(lane, b);
        } catch (e) {
          if (!e.quiet) say(`no sound for ${lane}: ${e.message}`, trouble(e));
        }
      }),
  );
  if (mode === "keys") loadKeys();
  if (mode === "deck") loadRecord();
}

// Pads: a lane each, struck harder nearer the top.

const HUES = [
  ["kick", 8],
  ["808", 8],
  ["snare", 205],
  ["clap", 285],
  ["rim", 250],
  ["hat", 48],
  ["hh", 48],
  ["oh", 60],
  ["ride", 70],
  ["crash", 80],
  ["tom", 160],
  ["perc", 130],
  ["shaker", 100],
];

/** each pad as drawn: its lane, its hue, how lit a hit has left it, and its place on the canvas (CSS pixels) */
let pads = [];

function buildPads() {
  pads = song.lanes.map((lane) => {
    const hue = HUES.find(([k]) => lane.toLowerCase().includes(k));
    return { lane, hue: hue ? hue[1] : 30, lit: 0, x: 0, y: 0, w: 0, h: 0 };
  });
  layPads();
}

/** the pads in a grid on their canvas: two, three or four across, as many as fit the lanes, 8 pixels apart */
function layPads() {
  const c = $("padgrid");
  const n = pads.length;
  const cols = n <= 4 ? 2 : n <= 9 ? 3 : 4;
  const rows = Math.max(1, Math.ceil(n / cols));
  const gap = 8;
  const w = (c.clientWidth - gap * (cols - 1)) / cols;
  const h = (c.clientHeight - gap * (rows - 1)) / rows;
  pads.forEach((p, i) => Object.assign(p, { x: (i % cols) * (w + gap), y: Math.floor(i / cols) * (h + gap), w, h }));
}

/** the pad under the pointer of `e`, and how hard it is struck there: harder nearer its top */
function padAt(e) {
  const r = $("padgrid").getBoundingClientRect();
  const [x, y] = [e.clientX - r.left, e.clientY - r.top];
  const pad = pads.find((p) => x >= p.x && x <= p.x + p.w && y >= p.y && y <= p.y + p.h);
  return pad && { pad, v: Math.min(1, Math.max(0.3, 1 - (0.7 * (y - pad.y)) / pad.h)) };
}

/** where pad `lane` is on the screen (a test strikes it there) */
function padRect(lane) {
  const p = pads.find((p) => p.lane === lane);
  const r = $("padgrid").getBoundingClientRect();
  return p && { left: r.left + p.x, top: r.top + p.y, width: p.w, height: p.h };
}

function padsTouched() {
  $("padgrid").addEventListener("pointerdown", (e) => {
    e.preventDefault();
    const at = padAt(e);
    if (at) hit(at.pad.lane, at.v, when(e));
  });
}

/** a canvas sized to the pixels it covers, with its drawing in CSS pixels */
function sized(c) {
  const [w, h] = [Math.round(c.clientWidth * devicePixelRatio), Math.round(c.clientHeight * devicePixelRatio)];
  if (c.width !== w || c.height !== h) Object.assign(c, { width: w, height: h });
  const g = c.getContext("2d");
  g.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0);
  g.clearRect(0, 0, c.clientWidth, c.clientHeight);
  return g;
}

function rounded(g, x, y, w, h, r) {
  g.beginPath();
  if (g.roundRect) g.roundRect(x, y, w, h, r);
  else g.rect(x, y, w, h);
}

function drawPads() {
  const g = sized($("padgrid"));
  layPads();
  for (const p of pads) {
    const grad = g.createLinearGradient(0, p.y, 0, p.y + p.h);
    grad.addColorStop(0, `hsl(${p.hue} 45% ${30 + 35 * p.lit}%)`);
    grad.addColorStop(1, `hsl(${p.hue} 35% ${17 + 25 * p.lit}%)`);
    g.fillStyle = grad;
    rounded(g, p.x + 0.5, p.y + 0.5, p.w - 1, p.h - 1, 12);
    g.fill();
    g.strokeStyle = "#2b2f3a";
    g.stroke();
    g.fillStyle = "#e8e8ec";
    g.font = "600 15px -apple-system, BlinkMacSystemFont, sans-serif";
    g.textBaseline = "bottom";
    g.fillText(p.lane, p.x + 9, p.y + p.h - 8);
    p.lit = Math.max(0, p.lit - 0.12);
  }
}

/** lane `lane` struck `v` hard at `t` on this page's clock: heard, shown, and kept in a take */
function hit(lane, v, t) {
  if (!ctx) return;
  const b = hits.get(lane);
  if (b) play(b, v);
  const pad = pads.find((p) => p.lane === lane);
  if (pad) pad.lit = 1;
  const at = songAt(t + latency());
  if (take && take.mode === "pads" && at !== null) take.hits.push({ lane, at, v });
}

// Keys: two octaves of the sound chosen, rendered a note every three semitones and pitched to the keys between.

let octave = 3;
const keys = { name: "", low: 0, buf: null };
const held = new Map();
const BLACK = [1, 3, 6, 8, 10];
/** the keys as drawn, the whites then the blacks over them: each its note and its place (CSS pixels) */
let keyRects = [];
/** the notes held down, and by how many fingers (or MIDI notes), which are drawn down */
const down = new Map();

function buildKeys() {
  layKeys();
  $("octave").textContent = `C${octave}`;
}

function layKeys() {
  const c = $("keyboard");
  const [w, h] = [c.clientWidth, c.clientHeight];
  const low = 12 * (octave + 1);
  const whites = [];
  for (let p = low; p <= low + 24; p++) if (!BLACK.includes(p % 12)) whites.push(p);
  const ww = w / whites.length;
  const rects = whites.map((p, i) => ({ p, black: false, x: i * ww, y: 0, w: ww, h }));
  whites.forEach((p, i) => {
    if (i < whites.length - 1 && BLACK.includes((p + 1) % 12)) {
      rects.push({ p: p + 1, black: true, x: (i + 0.68) * ww, y: 0, w: ww * 0.64, h: h * 0.58 });
    }
  });
  keyRects = rects;
}

function drawKeys() {
  const g = sized($("keyboard"));
  layKeys();
  for (const k of keyRects.filter((k) => !k.black)) {
    g.fillStyle = down.has(k.p) ? "#f0a83a" : "#ecebe7";
    rounded(g, k.x + 1, -8, k.w - 2, k.h + 7, 8);
    g.fill();
    if (k.p % 12 === 0) {
      g.fillStyle = "#555";
      g.font = "11px -apple-system, BlinkMacSystemFont, sans-serif";
      g.textAlign = "center";
      g.textBaseline = "bottom";
      g.fillText(`C${k.p / 12 - 1}`, k.x + k.w / 2, k.h - 6);
      g.textAlign = "start";
    }
  }
  for (const k of keyRects.filter((k) => k.black)) {
    g.fillStyle = down.has(k.p) ? "#a26b1c" : "#1c1c1f";
    rounded(g, k.x, -6, k.w, k.h + 5, 6);
    g.fill();
    g.strokeStyle = "#000";
    g.stroke();
  }
}

async function loadKeys() {
  const s = $("sound").value;
  if (!s || !song || !ctx) return;
  const low = 12 * (octave + 1) - 1;
  const name = `${s}:${low}:${song.version}`;
  if (keys.name === name) return;
  Object.assign(keys, { name, low, buf: null });
  const done = loading(`getting ${s} ready…`);
  try {
    const b = await sound(`api/keys?sound=${encodeURIComponent(s)}&low=${low}&high=${low + 27}&step=3`);
    if (keys.name === name) keys.buf = b;
  } catch (e) {
    if (!e.quiet) say(e.message, trouble(e));
  } finally {
    done();
  }
}

/** the pointer's moves go to `el` until it lets go, where the browser allows it */
function capture(el, e) {
  try {
    el.setPointerCapture(e.pointerId);
  } catch {
    // a pointer the browser no longer tracks: its moves go where they fall
  }
}

/** the key under the pointer of `e`: a black one where it lies over the whites */
function keyAt(e) {
  const r = $("keyboard").getBoundingClientRect();
  const [x, y] = [e.clientX - r.left, e.clientY - r.top];
  const inside = (k) => x >= k.x && x <= k.x + k.w && y >= k.y && y <= k.y + k.h;
  return keyRects.find((k) => k.black && inside(k)) || keyRects.find((k) => !k.black && inside(k)) || null;
}

/** key `k` pressed where the pointer of `e` is: harder nearer its bottom */
function noteOn(id, k, e) {
  const r = $("keyboard").getBoundingClientRect();
  press(id, k.p, Math.min(1, 0.45 + (0.55 * (e.clientY - r.top - k.y)) / k.h), when(e));
}

/** MIDI note `p` held down from `t` on this page's clock, `v` hard, as `id` until it is let go */
function press(id, p, v, t) {
  if (!keys.buf || !ctx || held.has(id)) return;
  const i = Math.min(9, Math.max(0, Math.round((p - keys.low) / 3)));
  const voice = play(keys.buf, v, Math.pow(2, (p - (keys.low + 3 * i)) / 12), i * song.slot, song.slot);
  const at = songAt(t + latency());
  const note = take && take.mode === "keys" && at !== null ? { at, d: null, p, v } : null;
  if (note) take.notes.push(note);
  held.set(id, { p, voice, note });
  down.set(p, (down.get(p) || 0) + 1);
}

function noteOff(id, t) {
  const n = held.get(id);
  if (!n) return;
  held.delete(id);
  const left = (down.get(n.p) || 1) - 1;
  if (left > 0) down.set(n.p, left);
  else down.delete(n.p);
  const now = ctx.currentTime;
  n.voice.g.gain.setTargetAtTime(0, now, 0.05);
  n.voice.src.stop(now + 0.4);
  if (n.note) {
    const end = songAt(t + latency());
    n.note.d = end === null ? 0.25 : Math.max(0.03, end - n.note.at);
  }
}

function keyboard() {
  const kb = $("keyboard");
  kb.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    capture(kb, e);
    const k = keyAt(e);
    if (k) noteOn(e.pointerId, k, e);
  });
  kb.addEventListener("pointermove", (e) => {
    const n = held.get(e.pointerId);
    const k = keyAt(e);
    if (n && k && k.p !== n.p) {
      noteOff(e.pointerId, when(e));
      noteOn(e.pointerId, k, e);
    }
  });
  for (const up of ["pointerup", "pointercancel"]) kb.addEventListener(up, (e) => noteOff(e.pointerId, when(e)));
  $("down").onclick = () => shift(-1);
  $("up").onclick = () => shift(1);
  $("sound").onchange = loadKeys;
}

function shift(by) {
  octave = Math.min(6, Math.max(1, octave + by));
  buildKeys();
  loadKeys();
}

// The turntable: a record of two bars of a track, moved by the finger (one turn is 1.8 s of it), let go to run on with
// the motor (or come to rest without it), heard through the crossfader. The sound is read along the record as it
// moves, as `ludwie::scratch::render` reads it again for the take.

const deck = {
  name: "",
  buf: null,
  /** the record at the bandwidths the needle reads it at (`levels`), its rate, and where its first sound is */
  levels: null,
  rate: 48000,
  cue: 0,
  track: "",
  bar: 0,
  bars: RECORD_BARS,
  pos: 0,
  vel: 0,
  /** what the label says, and the speed the record plays in time with the song at (a sample's from the library) */
  label: "",
  base: 1,
  /** how fast the platter under the record turns, in seconds of record a second */
  platter: 0,
  target: 0,
  /** how far behind the hand the record follows it, in ms (`hand`), or null until a grab's first block */
  late: null,
  /** the record's own clock, in ms on the page's, a block further each block (`spin`) */
  clock: null,
  touching: false,
  angle: 0,
  turned: 0,
  start: 0,
  gain: 1,
  dc: [0, 0, 0, 0],
  /** the playback equalizer of each side, at the rate it was made for */
  eq: null,
  eqRate: 0,
  node: null,
};

/** How a finger holds the record, as a DJ's does. Resting on it without moving, it drags as hard as it presses: the
 * record slows under it, and stops under a firm finger. Moving, it grabs, and the record goes with it until it lifts
 * (a scratch, a spin by hand; still between moves, it holds the record still). Let go while moving, the record runs on
 * at the speed it had, so a swipe spins it faster, until the slipmat brings it back to the platter's. A phone measures
 * no force, so the press is read from how large the finger's touch is against the smallest and largest seen (pressing
 * flattens a fingertip), where the screen says how large; where it says neither, from how long the finger has rested. */
const hold = {
  grab: false,
  /** how hard the finger presses, 0 to 1, when the screen tells it (`measured`) */
  grip: 0,
  measured: false,
  /** when it touched or last moved, how far round it has gone since it touched (radians, back and forth cancelling),
   * and its speed along the record */
  rested: 0,
  moved: 0,
  turned: 0,
  speed: 0,
  /** how far apart the screen saw its last few places, in seconds on its own clock (`when`), however late a busy page
   * heard of them; and whether a move since the touch has started that count (`paced`) */
  steps: [],
  paced: false,
  /** the smallest and largest touches seen, in square pixels */
  lo: Infinity,
  hi: 0,
  /** whether a finger (not a jog wheel) holds it, and where it touches, in the canvas' pixels */
  finger: false,
  x: 0,
  y: 0,
};
/** how far along the record, in CSS pixels, a resting finger goes before it grabs: about 3 mm on a phone, more than a
 * fingertip's middle shifts as it flattens under a firmer press */
const GRAB = 16;
/** how fast the slipmat brings the record to the platter's speed, in seconds of record a second, each second: up to
 * it at once from slower (a DJ lets go with a push), and down to it from a swipe, or from a spin backwards, slower */
const CATCH_UP = 12;
const SLOW_DOWN = 4;
/** how fast the motor brings the platter up to speed, and its brake brings it to rest: in a third of a second, as a
 * DJ's turntable does */
const TORQUE = 3;
const BRAKE = 3;
/** the fastest a swipe spins the record, in seconds of record a second: about as fast as a finger turns one */
const FLING = 4;

/** The hand on the record: where it had the record, and when (ms on the page's clock), over the last second, and how
 * long the page goes without hearing of a newer place (`gap`): a phone's screen says where 60 or 120
 * times a second, but the page hears of those moments only as each audio block begins, and a slow or busy page hears of
 * them late and in bursts. A record sent to the newest place would jump there and rest until the next, starting and
 * stopping 47 times a second, a buzz; and one that runs past the newest place it knows of would rest there. It follows the
 * hand's path instead, a block and one such time late (`deck.late`), between places it knows: as smoothly as the hand
 * moved it, on a slow phone as on a fast one. */
const hand = { path: [], gap: 1 / 60, gaps: [] };

/** a grab, or a jog wheel's first turn: the hand's path begins where the record is, at `time` (ms), and how late the
 * page hears of the hand is learnt anew, so that one slow burst in a scratch does not hold the next one back */
function handFrom(pos, time) {
  hand.path = [{ t: time, x: pos }];
  hand.gaps = [];
  hand.gap = 1 / 60;
  deck.target = pos;
  deck.late = null;
}

/** the hand has the record at `target` at `time` (ms) */
function handTo(target, time) {
  const path = hand.path;
  const last = path[path.length - 1];
  if (!last || time > last.t) {
    if (last) {
      // how long the page went without a newer place than the last: until now, when it hears of this one (the screen's
      // moments, stamped when it saw them, can reach a busy page in bursts long after)
      hand.gaps.push((Math.max(time, performance.now()) - last.t) / 1000);
      if (hand.gaps.length > 8) hand.gaps.shift();
      hand.gap = Math.min(0.15, Math.max(0.004, ...hand.gaps));
    }
    path.push({ t: time, x: target });
  } else last.x = target;
  while (path.length > 2 && path[1].t < time - 1000) path.shift();
  deck.target = target;
}

/** how long past the newest place it knows of the record goes on as the hand was moving it, in ms, slowing to a stop: a
 * moment can reach a busy page a frame or two later than the ones before it, and a record held at the newest place
 * would rest there until it came, a stutter; a hand that has stopped is passed by at most half this time of its pace */
const COAST_MS = 50;

/** where the hand had the record at `t` (ms), and how fast it moved it then (seconds of record a second), from the place
 * at or before `t` that `k` points at (moved on as `t` goes): between two places it knows, along the line between them;
 * before the first, held there; past the newest, on at the pace between the last two, slowing to a stop over
 * `COAST_MS`, and held there */
function handAt(t, k) {
  const path = hand.path;
  while (k.i + 1 < path.length && path[k.i + 1].t <= t) k.i++;
  const a = path[Math.min(k.i, path.length - 1)];
  const b = path[k.i + 1];
  if (t < a.t) return [a.x, 0];
  if (!b) {
    const p = path[path.length - 2];
    if (!p || a.t <= p.t) return [a.x, 0];
    const v = (a.x - p.x) / ((a.t - p.t) / 1000);
    // the pace falls from v to nothing across the coast, and the record goes the area under it
    const s = Math.min(t - a.t, COAST_MS);
    return [a.x + (v * (s - (s * s) / (2 * COAST_MS))) / 1000, v * (1 - s / COAST_MS)];
  }
  const v = (b.x - a.x) / ((b.t - a.t) / 1000);
  return [a.x + (v * (t - a.t)) / 1000, v];
}

/** `v` moved toward `to` by at most `by` */
function toward(v, to, by) {
  return Math.abs(to - v) <= by ? to : v + Math.sign(to - v) * by;
}

/** how hard a touch presses, 0 to 1, or null when the screen tells nothing of it */
function firmness(e) {
  // a screen that measures force says so; one that cannot says 0.5 (or 0, or 1) for a finger
  if (e.pressure > 0 && e.pressure < 1 && Math.abs(e.pressure - 0.5) > 1e-3) return e.pressure;
  const area = (e.width || 0) * (e.height || 0);
  if (area <= 1) return null;
  hold.lo = Math.min(hold.lo, area);
  hold.hi = Math.max(hold.hi, area);
  // a light touch and a firm one are told apart once two touches differ enough
  if (hold.hi < hold.lo * 1.25) return null;
  return Math.min(1, Math.max(0, (area - hold.lo) / (hold.hi - hold.lo)));
}

/** what a touch tells of the finger: where it is, and how hard it presses */
function feel(e, c) {
  const r = c.getBoundingClientRect();
  hold.x = (e.clientX - r.left) * devicePixelRatio;
  hold.y = (e.clientY - r.top) * devicePixelRatio;
  const f = firmness(e);
  hold.measured = f !== null;
  if (hold.measured) hold.grip = 0.25 + 0.75 * f;
}

/** how hard a resting finger brakes now: as it presses, or the longer it rests the harder, stopping it in half a second */
function gripNow(now) {
  return hold.measured ? hold.grip : Math.min(1, 0.3 + (1.4 * (now - hold.rested)) / 1000);
}

/** the speed the platter turns at, in seconds of record a second: the song's tempo (a record cut from the song plays in
 * time at its own speed, a sample from the library at the speed its tempo needs) moved by the pitch fader, or none with
 * the motor off */
function platterSpeed() {
  return $("motor").checked ? deck.base * (1 + Number($("pitch").value) / 100) : 0;
}

/** the crossfader's travel over which it opens, as a scratch DJ's does (`ludwie::scratch::CUT_IN`) */
const CUT_IN = 0.08;
/** how fast the platter catches the hand: a spring, critically damped, about 4 ms behind it */
const SPRING = 2 * Math.PI * 40;

/** how much of the record a crossfader at `f` lets through: all of it past a hair of travel (`scratch::opening`) */
function opening(f) {
  const x = Math.min(1, Math.max(0, f / CUT_IN));
  return x * x * (3 - 2 * x);
}

/** `x` through a low-pass at `hz`: four biquads, as an eighth-order Butterworth filter is (`dsp::filter::butter`; a
 * record as cut carries its treble some 30 dB up, which a gentler slope would let fold back) */
function lowpass(x, hz, rate) {
  let y = x;
  for (const q of [0.5098, 0.6013, 0.9, 2.5629]) {
    const w = (2 * Math.PI * hz) / rate;
    const alpha = Math.sin(w) / (2 * q);
    const cos = Math.cos(w);
    const a0 = 1 + alpha;
    const [b0, b1, a1, a2] = [(1 - cos) / 2 / a0, (1 - cos) / a0, (-2 * cos) / a0, (1 - alpha) / a0];
    const out = new Float32Array(y.length);
    let [x1, x2, y1, y2] = [0, 0, 0, 0];
    for (let i = 0; i < y.length; i++) {
      const v = b0 * y[i] + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
      [x2, x1, y2, y1] = [x1, y[i], y1, v];
      out[i] = v;
    }
    y = out;
  }
  return y;
}

/** how long the record's first sound takes to come in out of the lead-in groove's silence, in seconds
 * (`ludwie::scratch::LEAD_IN`) */
const LEAD_IN = 0.002;

/** The RIAA curve records are cut and played back with (`ludwie::scratch::RIAA`): its time constants (3180, 318 and
 * 75 µs), and the 3.18 µs one a cutting lathe adds, which keeps the cut's treble boost finite. */
const RIAA = [3180e-6, 318e-6, 75e-6, 3.18e-6];

/** The RIAA playback equalizer at `rate`, or with `cutting` the one a record is cut with, its inverse
 * (`scratch::riaa`): `{b, a, z}`, run a sample at a time by `eq` */
function riaa(cutting, rate) {
  const k = 2 * rate;
  const [t1, t2, t3, t4] = RIAA;
  const term = (t) => [1 + k * t, 1 - k * t];
  const [[n0, n1], [m0, m1], [d0, d1], [e0, e1]] = [term(t2), term(t4), term(t1), term(t3)];
  let num = [n0 * m0, n0 * m1 + n1 * m0, n1 * m1];
  let den = [d0 * e0, d0 * e1 + d1 * e0, d1 * e1];
  if (cutting) [num, den] = [den, num];
  return { b: num.map((c) => c / den[0]), a: [den[1] / den[0], den[2] / den[0]], z: [0, 0] };
}

/** `x` through the equalizer `f` (transposed direct form II) */
function eq(f, x) {
  const y = f.b[0] * x + f.z[0];
  f.z[0] = f.b[1] * x - f.a[0] * y + f.z[1];
  f.z[1] = f.b[2] * x - f.a[1] * y;
  return y;
}

/** a channel as its groove holds it: through the cutting equalizer, which playback undoes, the equalizer first hearing
 * the record's last tenth of a second, as the needle comes round to its start (`scratch::cut`) */
function cut(x, rate) {
  const f = riaa(true, rate);
  const warm = Math.min(x.length, Math.round(0.1 * rate));
  for (let i = x.length - warm; i < x.length; i++) eq(f, x[i]);
  const y = new Float32Array(x.length);
  for (let i = 0; i < x.length; i++) y[i] = eq(f, x[i]);
  return y;
}

/** past `MISTRACK_FROM` times the record's speed the needle mistracks, more and more squashed up to `MISTRACK_FULL`
 * (`scratch::mistrack`) */
const MISTRACK_FROM = 1.5;
const MISTRACK_FULL = 4.5;
function mistrack(y, speed) {
  const e = Math.min(1, Math.max(0, (Math.abs(speed) - MISTRACK_FROM) / (MISTRACK_FULL - MISTRACK_FROM)));
  return e === 0 ? y : y + e * (Math.tanh(1.5 * y) / 1.5 - y);
}

/** the deepest judder of a record dragged slowly under a firm finger, in seconds of it, none at `JUDDER_UNDER` of its
 * speed or faster; and how loud the needle scrapes under a full press at the record's speed (`scratch::JUDDER`, ...) */
const JUDDER = 0.0006;
const JUDDER_UNDER = 0.6;
const SCRAPE = 0.05;

/** What a hand on the record adds to what the needle reads (`scratch::Hand`): a slow drag under a pressing finger
 * judders (the finger sticks and slips), and the needle forced along the groove scrapes, louder the harder the press and
 * the faster the record. `judder` gives how far it moves the record (seconds of it) and how fast; `scrape`, the sound. */
const touch = {
  seed: 0x9e3779b9,
  j: [0, 0],
  was: 0,
  // the press as the finger brings it: the phone gives one value a block, and a step in it would move the record tens of
  // times faster for one sample (a thump through the cartridge and the equalizer), so it glides there in about 5 ms, as
  // the take's press does between the hand's moves
  p: 0,
  band: null,
  rate: 0,
  noise() {
    // xorshift32, -1 to 1
    let x = this.seed;
    x ^= x << 13;
    x ^= x >>> 17;
    x ^= x << 5;
    this.seed = x >>> 0;
    return (this.seed / 4294967296) * 2 - 1;
  },
  judder(press, speed, rate) {
    this.p += (press - this.p) * (1 - Math.exp(-1 / (0.005 * rate)));
    press = this.p;
    const g = 1 - Math.exp((-2 * Math.PI * 35) / rate);
    const n = this.noise();
    this.j[0] += (n - this.j[0]) * g;
    this.j[1] += (this.j[0] - this.j[1]) * g;
    const depth = JUDDER * press * Math.max(0, 1 - Math.abs(speed) / JUDDER_UNDER);
    const off = depth * this.j[1] / Math.sqrt(g / 12);
    const moved = (off - this.was) * rate;
    this.was = off;
    return [off, moved];
  },
  scrape(_press, speed, rate) {
    // the press as `judder` has just brought it this sample
    const press = this.p;
    if (!this.band || this.rate !== rate) {
      // a band-pass round 2.8 kHz (RBJ's, Q 0.7), as `dsp::filter::Biquad`'s
      const w = (2 * Math.PI * 2800) / rate;
      const alpha = Math.sin(w) / (2 * 0.7);
      const a0 = 1 + alpha;
      this.band = { b: [alpha / a0, 0, -alpha / a0], a: [(-2 * Math.cos(w)) / a0, (1 - alpha) / a0], z: [0, 0] };
      this.rate = rate;
    }
    const level = SCRAPE * Math.pow(press, 1.3) * Math.pow(Math.min(Math.abs(speed), 4), 0.7);
    return level * eq(this.band, this.noise());
  },
};

/** The record at the bandwidths a needle reads it at (`scratch::levels`): the whole of it as its groove holds it
 * (`cut`), and that low-passed under a quarter, an eighth and a sixteenth of its rate, so that a record moved fast
 * whistles no highs folded back. Its first `LEAD_IN` comes in out of silence. */
function levels(b) {
  const sides = [b.getChannelData(0), b.getChannelData(b.numberOfChannels > 1 ? 1 : 0)].map((x) => {
    const y = cut(x, b.sampleRate);
    const fade = Math.min(y.length, Math.round(LEAD_IN * b.sampleRate));
    for (let i = 0; i < fade; i++) y[i] *= i / fade;
    return y;
  });
  const out = [sides];
  for (let k = 2; k <= 4; k++) out.push(out[out.length - 1].map((x) => lowpass(x, (0.8 * b.sampleRate) / 2 ** k, b.sampleRate)));
  return out;
}

/** the record under the needle at `pos` seconds, read at `speed` times its own, into `out` (`scratch::needle`): past
 * its end it goes round to its start; before its start the needle is in the lead-in groove, which is silent */
function needle(lv, rate, pos, speed, out) {
  if (pos < 0) {
    out[0] = out[1] = 0;
    return;
  }
  const len = lv[0][0].length;
  const at = (((pos * rate) % len) + len) % len;
  const j = Math.floor(at);
  const [f, k] = [at - j, (j + 1) % len];
  const level = Math.min(lv.length - 1, Math.log2(Math.max(1, speed)));
  const lo = Math.floor(level);
  const [mix, hi] = [level - lo, Math.min(lo + 1, lv.length - 1)];
  for (let c = 0; c < 2; c++) {
    const [a, b] = [lv[lo][c], lv[hi][c]];
    const x = a[j] + (a[k] - a[j]) * f;
    out[c] = x + (b[j] + (b[k] - b[j]) * f - x) * mix;
  }
}

/** where the record's first sound begins, as a DJ marks a record: a little before it first plays a third as loud as
 * its loudest */
function cueOf(b) {
  const x = b.getChannelData(0);
  let peak = 0;
  for (const v of x) peak = Math.max(peak, Math.abs(v));
  const i = x.findIndex((v) => Math.abs(v) > peak / 3);
  return Math.max(0, i / b.sampleRate - 0.005);
}

/** Records a record off the microphone, up to `MIC_SECS` seconds. A browser lets only a page it trusts use one: one
 * served over https (the demo's), or from the computer itself; the studio's page on the network is not, so there the
 * studio's Record window records it, and the take comes to the turntable as a record of the song's. */
async function micStart() {
  // a tap while the microphone opens starts no second recording
  if (mic.opening) return;
  if (!window.isSecureContext || !navigator.mediaDevices?.getUserMedia) {
    const there = "record it in the studio's Record window, and the take comes here as a record";
    return say(`this page is not one the browser lets use the microphone: ${there}`, "no");
  }
  mic.opening = true;
  $("mic").classList.add("taking");
  // Safari records only in a session that plays and records, and may suspend the context as the microphone opens
  if (navigator.audioSession) navigator.audioSession.type = "play-and-record";
  let stream;
  try {
    const raw = { echoCancellation: false, noiseSuppression: false, autoGainControl: false };
    stream = await navigator.mediaDevices.getUserMedia({ audio: raw });
    await ctx.resume();
  } catch (e) {
    $("mic").classList.remove("taking");
    if (navigator.audioSession) navigator.audioSession.type = "playback";
    return say(`the microphone did not open: ${e.message}`, "no");
  } finally {
    mic.opening = false;
  }
  const node = ctx.createScriptProcessor(4096, 1, 1);
  Object.assign(mic, { stream, node, chunks: [], on: true });
  node.onaudioprocess = (e) => {
    if (!mic.on) return;
    mic.chunks.push(new Float32Array(e.inputBuffer.getChannelData(0)));
    if (mic.chunks.length * 4096 >= MIC_SECS * ctx.sampleRate) micStop();
  };
  ctx.createMediaStreamSource(stream).connect(node).connect(ctx.destination);
  say(`recording a record off the microphone: tap ● mic again to stop (${MIC_SECS} s at most)`);
}

/** stops recording off the microphone, and puts what it heard on the turntable as the record */
function micStop() {
  if (!mic.on) return;
  mic.on = false;
  $("mic").classList.remove("taking");
  mic.node.disconnect();
  for (const t of mic.stream.getTracks()) t.stop();
  // the sound goes on through the speaker, the ring switch on silent or not, as `start` has it
  if (navigator.audioSession) navigator.audioSession.type = "playback";
  const n = Math.min(
    mic.chunks.reduce((a, c) => a + c.length, 0),
    Math.floor(MIC_SECS * ctx.sampleRate),
  );
  const x = new Float32Array(n);
  for (let i = 0, o = 0; o < n; o += mic.chunks[i++].length) x.set(mic.chunks[i].subarray(0, n - o), o);
  const peak = x.reduce((m, v) => Math.max(m, Math.abs(v)), 0);
  if (peak < 1e-3) return say("the microphone heard nothing", "no");
  for (let i = 0; i < n; i++) x[i] *= CEILING / peak;
  const b = ctx.createBuffer(2, n, ctx.sampleRate);
  b.copyToChannel(x, 0);
  b.copyToChannel(x, 1);
  Object.assign(mic, { buf: b, name: `${MIC}:${performance.now()}`, wav: wavBase64(x, ctx.sampleRate) });
  fillRecords(song);
  $("track").value = MIC;
  fillFrom();
  loadRecord();
  say(`your recording, ${(n / ctx.sampleRate).toFixed(1)} s, is on the turntable`, "ok");
}

/** `x`, at `rate`, as a mono 16-bit WAV at half the rate (each pair of samples averaged), in base64: what a take of a
 * scratch on it sends, a quarter of the floats' size */
function wavBase64(x, rate) {
  const n = Math.floor(x.length / 2);
  const b = new DataView(new ArrayBuffer(44 + n * 2));
  const text = (at, s) => [...s].forEach((c, i) => b.setUint8(at + i, c.charCodeAt(0)));
  text(0, "RIFF");
  b.setUint32(4, 36 + n * 2, true);
  text(8, "WAVEfmt ");
  b.setUint32(16, 16, true);
  b.setUint16(20, 1, true);
  b.setUint16(22, 1, true);
  b.setUint32(24, rate / 2, true);
  b.setUint32(28, rate, true);
  b.setUint16(32, 2, true);
  b.setUint16(34, 16, true);
  text(36, "data");
  b.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) {
    const v = Math.max(-1, Math.min(1, (x[2 * i] + x[2 * i + 1]) / 2));
    b.setInt16(44 + i * 2, Math.round(v * 32767), true);
  }
  const bytes = new Uint8Array(b.buffer);
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** A record of `track`, cut by the studio: a sample from the library is one of its own bars from its start, which
 * turns at the speed that plays it in time with the song; one of the song's own is cut from the song, in time at its
 * own speed. */
async function cutRecord(track) {
  const sample = fromLibrary(track);
  const bar = sample ? 0 : Number($("from").value || 0);
  const section = song.sections.find((s) => s.start_bar === bar);
  const bars = sample ? sample.bars : Math.min(RECORD_BARS, section ? section.bars : RECORD_BARS);
  const label = sample ? sample.label : track === "*" ? "the whole song" : track;
  const name = `${track}:${bar}:${bars}:${song.version}`;
  if (deck.name === name) return;
  Object.assign(deck, { name, buf: null, levels: null, pos: 0, vel: 0 });
  const done = loading(`cutting a record of ${label}…`);
  try {
    const b = await sound(`api/record?track=${encodeURIComponent(track)}&bar=${bar}&bars=${bars}`);
    // at the speed the list says now, which may have come while the record was cut
    if (deck.name === name) putOn(b, { track, label, base: fromLibrary(track)?.speed ?? 1, bar, bars });
  } catch (e) {
    if (!e.quiet) say(e.message, trouble(e));
  } finally {
    done();
  }
}

/** `b` on the platter as the record (`what`: its track, label, speed and bars), waiting at its cue, its first sound,
 * under the needle */
function putOn(b, what) {
  const cue = cueOf(b);
  Object.assign(deck, { buf: b, levels: levels(b), rate: b.sampleRate, cue, pos: cue, ...what });
}

async function loadRecord() {
  const track = $("track").value;
  if (!track || !song || !ctx) return;
  if (track === MIC) {
    // the recording is on the phone already, and turns at its own speed
    if (mic.buf && deck.name !== mic.name) {
      deck.name = mic.name;
      putOn(mic.buf, { track, label: "your recording", base: 1, bar: 0, bars: 1 });
    }
  } else {
    await cutRecord(track);
  }
  if (!deck.node) {
    deck.node = ctx.createScriptProcessor(1024, 0, 2);
    deck.node.onaudioprocess = spin;
    deck.node.connect(ctx.destination);
  }
}

/** An audio block of the turntable, a sample at a time: a grabbing finger moves the record as a hand moves one (a
 * spring, about 4 ms behind it), a resting one drags it toward a stop as hard as it presses, and let go, the slipmat
 * brings it to the platter's speed (`hold`), which the motor brings up to its own, and the brake to rest, in a third of
 * a second; the needle reads the groove where it is, from the bandwidth its speed leaves unaliased, and its cartridge
 * sends as much as it moves, through the playback equalizer (so a slow record is quiet and dull, a still one silent);
 * a pressing finger judders a slow drag and scrapes the groove, a fast record mistracks; and the crossfader opens
 * within a hair of its travel, in about 2 ms. `ludwie::scratch::render` reads a take again as this plays it. */
function spin(e) {
  const L = e.outputBuffer.getChannelData(0);
  const R = e.outputBuffer.getChannelData(1);
  const lv = deck.levels;
  if (!lv) {
    L.fill(0);
    R.fill(0);
    return;
  }
  const n = L.length;
  const dt = 1 / ctx.sampleRate;
  const motor = platterSpeed();
  const now = performance.now();
  const grip = gripNow(now);
  const fader = Number($("fader").value);
  const slew = 1 - Math.exp(-1 / (0.002 * ctx.sampleRate));
  const dc = deck.dc;
  const s = [0, 0];
  // where the song is as each sample is heard, for a take's moves
  const songStart = take && take.mode === "deck" ? songAt(heardAt(e.playbackTime)) : null;
  // the record's clock: a block further each block, as its sound is heard, drawn toward the page's clock by at most a
  // fifth of a block each block, and set to it after a long stall: a page that runs its audio late and in bursts would
  // otherwise send the record ahead and back
  const blockMs = (n / ctx.sampleRate) * 1000;
  const drift = deck.clock == null ? Infinity : now - (deck.clock + blockMs);
  const clock = (deck.clock =
    Math.abs(drift) > 250 ? now : deck.clock + blockMs + Math.max(-0.2 * blockMs, Math.min(0.2 * blockMs, drift)));
  // the hand's path, a block and the time between its moments late, so that where it was is known (`hand`); when that
  // time grows or shrinks, the record moves to it at a fifth of the pace of time at most, so that it slows or hurries a
  // little rather than jumping back or ahead
  const want = blockMs + hand.gap * 1000;
  const late = (deck.late = deck.late == null ? want : toward(deck.late, want, blockMs * 0.2));
  const k = { i: 0 };
  // how hard a finger presses on the record: as it grips when it rests, the screen's press (else firm) when it grabs,
  // none when no finger is on it
  const press = !deck.touching ? 0 : hold.grab ? (hold.measured ? hold.grip : 0.7) : grip;
  if (!deck.eq || deck.eqRate !== ctx.sampleRate) {
    deck.eq = [riaa(false, ctx.sampleRate), riaa(false, ctx.sampleRate)];
    deck.eqRate = ctx.sampleRate;
  }
  for (let i = 0; i < n; i++) {
    const speed = (deck.platter = toward(deck.platter, motor, (motor > 0 ? TORQUE : BRAKE) * dt));
    if (deck.touching && hold.grab && hand.path.length) {
      // toward where the hand had the record, and as fast: a spring that keeps up with a hand moving it
      const [aim, v] = handAt(clock + i * dt * 1000 - late, k);
      deck.vel += (SPRING * SPRING * (aim - deck.pos) + 2 * SPRING * (v - deck.vel)) * dt;
    } else if (deck.touching) deck.vel += (speed * (1 - grip) - deck.vel) * Math.min(1, dt / 0.04);
    else deck.vel = toward(deck.vel, speed, (deck.vel >= 0 && deck.vel < speed ? CATCH_UP : SLOW_DOWN) * dt);
    deck.pos += deck.vel * dt;
    // the needle's cartridge sends as much as it moves: the groove read at the record's speed times that speed, then
    // the playback equalizer; a pressing finger judders a slow drag and scrapes the groove; a fast record mistracks
    const [off, moved] = touch.judder(press, deck.vel, ctx.sampleRate);
    const v = Math.abs(deck.vel + moved);
    needle(lv, deck.rate, deck.pos + off, v, s);
    const scrape = touch.scrape(press, deck.vel, ctx.sampleRate);
    s[0] = mistrack(eq(deck.eq[0], s[0] * v), v) + scrape;
    s[1] = mistrack(eq(deck.eq[1], s[1] * v), v) + scrape;
    deck.gain += (opening(fader) - deck.gain) * slew;
    const [x, y] = [s[0] * deck.gain, s[1] * deck.gain];
    // a still record is silent: no direct current from a sample held
    L[i] = dc[1] = x - dc[0] + 0.9987 * dc[1];
    dc[0] = x;
    R[i] = dc[3] = y - dc[2] + 0.9987 * dc[3];
    dc[2] = y;
    if (songStart !== null && i % MOVE_EVERY === 0) keepMove(songStart + i * dt, deck.pos, fader, press);
  }
}

/** how often a take keeps where the record is, in samples: about every 3 ms, so that a scratch of eight strokes a
 * second is played back as it was played (`ludwie::scratch` reads the take along a curve through them) */
const MOVE_EVERY = 128;

/** how far a take's moves may stray from where the record was, in seconds of it: a move is left out while the line from
 * the last one kept to the newest passes within this of every one left out (the motor playing the record on, a hand
 * holding it still), so a take is as dense as its scratching and no longer than that */
const MOVE_SLACK = 0.0002;

/** A take's move: the newest stands for those since the last one kept as long as they lie on the line to it (within
 * `MOVE_SLACK`), its fader has not moved, and a tenth of a second has not gone by; else the one before it is kept. */
function keepMove(at, pos, fader, press = 0) {
  const m = take.moves;
  const last = m[m.length - 1];
  if (last && at <= last.at) return;
  const move = { at, pos, fader, press };
  // the last move kept, and the moves since it that the newest stands for
  const kept = last && last.thin ? m[m.length - 2] : last;
  const left = take.left || (take.left = []);
  const onLine = (p) => Math.abs(p.pos - (kept.pos + ((pos - kept.pos) * (p.at - kept.at)) / (at - kept.at))) < MOVE_SLACK;
  const pressed = Math.abs(press - (kept?.press ?? 0)) < 0.05;
  if (kept && fader === kept.fader && pressed && at - kept.at < 0.1 && (!last.thin || onLine(last)) && left.every(onLine)) {
    if (last.thin) left.push(m.pop());
    m.push({ ...move, thin: true });
    return;
  }
  // the newest no longer stands for them: the one before it is kept, and the newest stands for what comes after
  if (last && last.thin) delete last.thin;
  take.left = [];
  m.push(last && last !== kept ? { ...move, thin: true } : move);
}
/** the time on this page's clock at which the audio context's `t` is heard */
function heardAt(t) {
  if (ctx.getOutputTimestamp) {
    const s = ctx.getOutputTimestamp();
    if (s.performanceTime > 0) return s.performanceTime + (t - s.contextTime) * 1000;
  }
  return performance.now() + (t - ctx.currentTime) * 1000 + latency();
}

function angleOf(e, c) {
  const r = c.getBoundingClientRect();
  return Math.atan2(e.clientY - r.top - r.height / 2, e.clientX - r.left - r.width / 2);
}

/** how far from the record's middle a touch is, in CSS pixels */
function radiusOf(e, c) {
  const r = c.getBoundingClientRect();
  return Math.hypot(e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height / 2);
}

/** the finger at `e` on the record `c`: round it by how far it turned since, at the time the screen saw it there, on the
 * page's clock as the record's turning reads it (`when`: a browser that stamps events with the time of day has it
 * replaced by the page's) */
function fingerAt(e, c) {
  const now = when(e);
  const a = angleOf(e, c);
  let d = a - deck.angle;
  if (d > Math.PI) d -= 2 * Math.PI;
  if (d < -Math.PI) d += 2 * Math.PI;
  deck.angle = a;
  const secs = Math.max(0.004, (now - hold.moved) / 1000);
  hold.speed += ((d / (2 * Math.PI)) * TURN / secs - hold.speed) * 0.5;
  hold.moved = now;
  // the screen's pace between its reports of a moving finger: not the wait from the touch to the first move, nor a rest
  // longer than the sparsest pace a screen keeps (150 ms), which would widen the window a lift flings the record in
  if (hold.paced && secs <= 0.15) {
    hold.steps.push(secs);
    if (hold.steps.length > 8) hold.steps.shift();
  }
  hold.paced = true;
  if (hold.grab) {
    deck.turned += d;
    handTo(deck.start + (deck.turned / (2 * Math.PI)) * TURN, now);
  } else if (Math.abs((hold.turned += d)) * radiusOf(e, c) > GRAB) {
    // it grabs the record where it is now
    Object.assign(hold, { grab: true });
    Object.assign(deck, { start: deck.pos, turned: 0 });
    handFrom(deck.pos, now);
  }
}

function platter() {
  const c = $("platter");
  c.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    capture(c, e);
    const now = performance.now();
    Object.assign(deck, { touching: true, angle: angleOf(e, c), turned: 0, start: deck.pos, target: deck.pos });
    Object.assign(hold, { grab: false, finger: true, rested: now, moved: now, turned: 0, speed: 0, steps: [], paced: false });
    feel(e, c);
  });
  c.addEventListener("pointermove", (e) => {
    if (!deck.touching) return;
    // every place the finger passed since the last event, where the browser keeps them: a screen samples a moving finger
    // more often than a page hears of it
    const passed = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
    for (const p of passed.length ? passed : [e]) fingerAt(p, c);
    feel(e, c);
  });
  for (const up of ["pointerup", "pointercancel"]) {
    c.addEventListener(up, (e) => {
      // let go while moving, the record runs on at the finger's speed: lifted within 60 ms of its last move, or within
      // two of the usual gaps between its moves where the screen reports them that sparsely, both as the screen saw
      // them (`when`). A finger that rested before it lifted leaves the record held, however late a busy page hears of
      // the lift: its speed is of its last moves, which a rest does not change.
      const steps = [...hold.steps].sort((a, b) => a - b);
      const usual = Math.min(0.15, steps.length ? steps[steps.length >> 1] : 0);
      if (hold.grab && when(e) - hold.moved < Math.max(60, 2000 * usual)) {
        deck.vel = Math.max(-FLING, Math.min(FLING, hold.speed));
      }
      deck.touching = false;
      Object.assign(hold, { grab: false, finger: false });
    });
  }
  $("sync").onclick = () => ($("pitch").value = "0");
  $("mic").onclick = () => (mic.on ? micStop() : micStart());
  $("track").onchange = () => {
    fillFrom();
    loadRecord();
  };
  $("learn").onclick = () => {
    midi.learning = midi.learning ? null : "jog";
    showMidi();
  };
  $("from").onchange = loadRecord;
}

function drawPlatter() {
  const c = $("platter");
  const w = c.clientWidth * devicePixelRatio;
  const h = c.clientHeight * devicePixelRatio;
  if (c.width !== w || c.height !== h) Object.assign(c, { width: w, height: h });
  const g = c.getContext("2d");
  g.clearRect(0, 0, w, h);
  const rad = Math.min(w, h) / 2 - 6;
  g.save();
  g.translate(w / 2, h / 2);
  g.rotate((deck.pos / TURN) * 2 * Math.PI);
  g.fillStyle = "#08090b";
  g.beginPath();
  g.arc(0, 0, rad, 0, 2 * Math.PI);
  g.fill();
  g.strokeStyle = "#1d2027";
  for (let k = 0.42; k < 0.98; k += 0.045) {
    g.beginPath();
    g.arc(0, 0, rad * k, 0, 2 * Math.PI);
    g.stroke();
  }
  g.fillStyle = "#f0a83a";
  g.beginPath();
  g.arc(0, 0, rad * 0.34, 0, 2 * Math.PI);
  g.fill();
  g.fillStyle = "#101217";
  g.font = `600 ${Math.round(rad * 0.09)}px -apple-system, sans-serif`;
  g.textAlign = "center";
  g.fillText(deck.label || "no record", 0, -rad * 0.12);
  // the cue's sticker, which comes round under the needle as the record reaches its first sound
  g.rotate((-(deck.cue || 0) / TURN) * 2 * Math.PI);
  g.fillStyle = "#e8e8ec";
  g.fillRect(-3, -rad * 0.97, 6, rad * 0.5);
  g.restore();
  // the finger on the record: a ring where it grabs, a spot as dark as it presses where it rests
  if (deck.touching && hold.finger) {
    g.beginPath();
    g.arc(hold.x, hold.y, 22 * devicePixelRatio, 0, 2 * Math.PI);
    if (hold.grab) {
      g.strokeStyle = "#f0a83a";
      g.lineWidth = 3 * devicePixelRatio;
      g.stroke();
    } else {
      g.fillStyle = `rgba(240, 168, 58, ${0.15 + 0.5 * gripNow(performance.now())})`;
      g.fill();
    }
  }
  // the needle, which stays where it is over the record
  g.fillStyle = "#f0a83a";
  g.beginPath();
  g.moveTo(w / 2 - 8, h / 2 - rad - 4);
  g.lineTo(w / 2 + 8, h / 2 - rad - 4);
  g.lineTo(w / 2, h / 2 - rad + 14);
  g.fill();
}

// The studio's transport from here: ▶ plays the song in the studio (from where it is), ■ stops it.

/** asks the studio to play the song (from `at` seconds) or to stop it; whether the ask got there */
async function ask(play) {
  try {
    const r = await link.post("api/play", play);
    if (r.ok) return true;
    say(await r.text(), "no");
  } catch (e) {
    say(`the studio did not hear: ${e.message}`, trouble(e));
  }
  return false;
}

/** where the song is once the studio plays it, asked for a few times a second; null when it has not in 6 s */
async function started() {
  for (let i = 0; i < 40; i++) {
    await tick();
    const at = songAt(performance.now() + latency());
    if (at !== null) return at;
    await sleep(150);
  }
  return null;
}

async function playStop() {
  const playing = songAt(performance.now()) !== null;
  if (await ask({ playing: !playing })) await tick();
}

// Takes: ● starts one along with the song, and stops it and sends it as the command it makes.

let take = null;

async function record() {
  if (take) return send();
  if (!song) return say("no song yet: start one in the studio", "no");
  let at = songAt(performance.now() + latency());
  let from = at;
  let sec = null;
  if (at === null) {
    // stopped: the studio plays the song a bar before the section it is at, and the take starts with that section
    sec = sectionAt(transport.at || 0);
    const bar = (s) => (s * 240) / song.bpm;
    from = bar(sec.start_bar);
    say("starting the song in the studio…");
    if (!(await ask({ playing: true, at: bar(Math.max(0, sec.start_bar - 1)) }))) return;
    at = await started();
    if (at === null) return say("the studio did not start the song: play it there, then tap ● again", "no");
  }
  take = { mode, from, sec, hits: [], notes: [], moves: [], track: deck.track, bar: deck.bar, bars: deck.bars };
  if (deck.track === MIC) take.recording = mic.wav;
  take.sound = $("sound").value;
  take.role = $("role").value;
  $("rec").classList.add("taking");
  say("recording: tap ● again to send the take");
}

async function send() {
  const t = take;
  take = null;
  $("rec").classList.remove("taking");
  for (const [id] of held) noteOff(id, performance.now());
  const end = songAt(performance.now() + latency());
  const sec = t.sec || sectionAt(t.from);
  const start = (sec.start_bar * 240) / song.bpm;
  const beats = (s) => ((s - start) * song.bpm) / 60;
  const round = (x, by = 1e4) => Math.round(x * by) / by;
  let cmd;
  if (t.mode === "pads") {
    // in the song's order: the song's clock the page follows can step back a little when the demo's transport comes in
    // late, so a hit can be kept after one struck later
    const played = t.hits
      .filter((h) => h.at >= start)
      .map((h) => ({ lane: h.lane, t: round(beats(h.at)), v: round(h.v, 100) }))
      .sort((a, b) => a.t - b.t);
    if (!played.length) return say("nothing was played", "no");
    const [first, last] = [played[0].t, played[played.length - 1].t];
    const until = round(Math.max(end === null ? 0 : beats(end), last + 0.25));
    cmd = { cmd: "add_hits", from: sec.name, hits: played, start: round(Math.min(Math.max(0, beats(t.from)), first)), beats: until };
  } else if (t.mode === "keys") {
    const notes = t.notes
      .filter((n) => n.at >= start)
      .map((n) => ({ t: round(beats(n.at)), d: round(Math.max(1 / 16, (n.d * song.bpm) / 60)), p: n.p, v: round(n.v, 100) }));
    if (!notes.length) return say("nothing was played", "no");
    cmd = { cmd: "add_notes", from: sec.name, notes, sounds: [t.sound], role: t.role };
  } else {
    const moves = t.moves
      .filter((m) => m.at >= start)
      .map((m) => ({ t: round(m.at - start), at: round(m.pos), fader: round(m.fader, 1000), press: round(m.press ?? 0, 100) }));
    if (moves.length < 2) return say("the record did not move", "no");
    if (moves[0].t > 0) moves.unshift({ t: 0, at: moves[0].at, fader: 0, press: 0 });
    cmd = { cmd: "add_scratch", from: sec.name, track: t.track, bar: t.bar, bars: t.bars, moves };
    // a recording is the phone's own, so the take carries it
    if (t.recording) cmd.recording = t.recording;
  }
  say("sending the take…");
  try {
    const r = await link.post("api/take", cmd);
    const reply = r.ok ? await r.json() : { ok: false, message: await r.text() };
    say(reply.message, reply.ok ? "ok" : "no");
  } catch (e) {
    say(`the take did not get to the studio: ${e.message}`, "no");
  }
}

// MIDI: a controller plugged into whatever opens this page (a computer, an Android phone; an iPhone's Safari has no
// MIDI) plays what is on the screen: the drum pads by the General MIDI drum map, on the lanes of those drums (as the
// studio's Record window maps drum pads), the keys by their notes, and the turntable by its jog wheel and crossfader,
// which the page learns once (Learn MIDI, then turn the wheel, then move the fader) and keeps.

/** the ticks of a jog wheel that turn the record once */
const TICKS = 128;
/** where the page keeps what it learned of a controller */
const LEARNT = "ludwie-phone-midi";
const midi = { inputs: [], jog: null, fader: null, learning: null, still: null };

/** the drum a General MIDI note plays, as a lane's role */
function gmDrum(p) {
  if (p === 35 || p === 36) return "kick";
  if (p === 38 || p === 40) return "snare";
  if (p === 39) return "clap";
  if (p === 42 || p === 44) return "hat";
  if (p === 46) return "ohat";
  if ([41, 43, 45, 47, 48, 50].includes(p)) return "tom";
  if ([49, 52, 55, 57].includes(p)) return "crash";
  if ([51, 53, 59].includes(p)) return "ride";
  if ([54, 69, 70, 82].includes(p)) return "shaker";
  if (p === 37 || p === 56 || p === 58 || (p >= 60 && p <= 81)) return "perc";
  return null;
}

/** the roles of lanes that play a drum when the song has no lane of its own role */
const STAND_INS = {
  snare: ["clap"],
  clap: ["snare"],
  ohat: ["hat"],
  hat: ["shaker", "ohat"],
  ride: ["hat", "ohat"],
  crash: ["ride", "ohat"],
  tom: ["perc"],
  shaker: ["hat", "perc"],
  perc: ["shaker"],
};

/** the song's lane that General MIDI drum note `p` plays, if it has one for it */
function laneFor(p) {
  const drum = gmDrum(p);
  for (const role of drum ? [drum, ...(STAND_INS[drum] || [])] : []) {
    const i = (song.roles || song.lanes).indexOf(role);
    if (i >= 0) return song.lanes[i];
  }
  return null;
}

async function startMidi() {
  if (!navigator.requestMIDIAccess) return;
  let access;
  try {
    access = await navigator.requestMIDIAccess();
  } catch {
    return;
  }
  try {
    Object.assign(midi, JSON.parse(localStorage.getItem(LEARNT)) || {});
  } catch {
    // nothing learnt, or not kept
  }
  const listen = () => {
    midi.inputs = [...access.inputs.values()];
    for (const input of midi.inputs) input.onmidimessage = heard;
    showMidi();
  };
  access.onstatechange = listen;
  listen();
}

function showMidi() {
  const b = $("learn");
  b.hidden = !midi.inputs.length;
  b.classList.toggle("on", !!midi.learning);
  b.textContent =
    midi.learning === "jog" ? "turn the jog wheel" : midi.learning === "fader" ? "move the crossfader" : midi.jog ? "learnt" : "Learn MIDI";
}

/** a MIDI message: a note on or off, or a control change */
function heard(e) {
  const [status, a, b] = e.data;
  const kind = status & 0xf0;
  const ch = status & 0x0f;
  const t = when(e);
  if (kind === 0x90 && b > 0) {
    if (mode === "pads") {
      const lane = laneFor(a);
      if (lane) hit(lane, Math.max(0.3, b / 127), t);
    } else if (mode === "keys") press(`midi${a}`, a, b / 127, t);
  } else if (kind === 0x80 || kind === 0x90) {
    // a key let go sounds no more, whatever is on the screen now
    noteOff(`midi${a}`, t);
  } else if (kind === 0xb0) control(ch, a, b);
}

/** a control change: learnt as the jog wheel or the crossfader, or turning or moving it */
function control(ch, cc, v) {
  const is = (c) => c && c.ch === ch && c.cc === cc;
  if (midi.learning === "jog") {
    // a wheel that says each turn as a step from 64 (63, 65), or as a step from 0 (127, 1)
    Object.assign(midi, { jog: { ch, cc, offset: v >= 32 && v <= 96 }, learning: "fader" });
  } else if (midi.learning === "fader" && !is(midi.jog)) {
    Object.assign(midi, { fader: { ch, cc }, learning: null });
    localStorage.setItem(LEARNT, JSON.stringify({ jog: midi.jog, fader: midi.fader }));
  } else if (is(midi.jog)) {
    const ticks = midi.jog.offset ? v - 64 : v < 64 ? v : v - 128;
    // the wheel holds the record as it turns, and lets go of it once it rests
    const now = performance.now();
    if (!deck.touching) {
      deck.touching = true;
      handFrom(deck.pos, now);
    }
    hold.grab = true;
    handTo(deck.target + (ticks / TICKS) * TURN, now);
    clearTimeout(midi.still);
    midi.still = setTimeout(() => (deck.touching = false), 150);
    return;
  } else if (is(midi.fader)) {
    $("fader").value = String(v / 127);
    return;
  } else return;
  showMidi();
}

// What the page shows as the song goes: the section and bar, the beat, the record turning.

function frame() {
  if (song) {
    const at = songAt(performance.now() + latency());
    const dots = $("beat").children;
    $("play").classList.toggle("playing", at !== null);
    if (at === null) {
      $("where").textContent = "stopped: tap ▶ to play it in the studio";
      for (const d of dots) d.classList.remove("on");
    } else {
      const beat = (at * song.bpm) / 60;
      $("where").textContent = `${sectionAt(at).name}, bar ${Math.floor(beat / 4) + 1}`;
      [...dots].forEach((d, i) => d.classList.toggle("on", i === ((Math.floor(beat) % 4) + 4) % 4));
    }
  }
  if (mode === "pads") drawPads();
  if (mode === "keys") drawKeys();
  if (mode === "deck") {
    drawPlatter();
    const pitch = Number($("pitch").value);
    const sign = pitch > 0 ? "+" : "";
    $("speed").textContent = song ? `${(song.bpm * (1 + pitch / 100)).toFixed(1)} BPM${pitch ? ` ${sign}${pitch.toFixed(1)}%` : ""}` : "";
  }
  requestAnimationFrame(frame);
}

function choose(m) {
  mode = m;
  for (const b of document.querySelectorAll("nav button")) b.classList.toggle("on", b.dataset.mode === m);
  for (const s of document.querySelectorAll(".mode")) s.classList.toggle("on", s.id === m);
  if (m === "keys") {
    buildKeys();
    loadKeys();
  }
  if (m === "deck") loadRecord();
}

async function start() {
  const Ctx = window.AudioContext || window.webkitAudioContext;
  // the sound goes on with the ring switch on silent (Safari)
  if (navigator.audioSession) navigator.audioSession.type = "playback";
  ctx = new Ctx({ latencyHint: "interactive" });
  await ctx.resume();
  $("start").classList.add("gone");
  loadSounds();
  startMidi();
  if (mode !== "pads") choose(mode);
}

addEventListener("DOMContentLoaded", () => {
  for (const b of document.querySelectorAll("nav button")) b.onclick = () => choose(b.dataset.mode);
  $("rec").onclick = record;
  $("play").onclick = playStop;
  $("go").onclick = start;
  padsTouched();
  keyboard();
  platter();
  // a quick second tap is another tap, never a zoom, and two fingers apart are two fingers, not a pinch
  for (const e of ["dblclick", "gesturestart"]) document.addEventListener(e, (ev) => ev.preventDefault(), { passive: false });
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && ctx) ctx.resume();
  });
  // a few quick round trips to set the clock, then one a second
  (async () => {
    for (let i = 0; i < 5; i++) {
      await tick();
      await sleep(150);
    }
    setInterval(tick, 1000);
  })();
  watch();
  requestAnimationFrame(frame);
});
