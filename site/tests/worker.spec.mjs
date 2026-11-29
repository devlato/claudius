// The site's Worker (worker/index.js), run as Cloudflare runs it, with Openverse and the libraries stood in for: it
// asks for a few words of letters and digits at a time, a visitor only so many a minute, with its filters fixed,
// passes on the recordings the demo can play, and serves them by path and nothing else.
import { test, expect } from "@playwright/test";
import worker, { supplement } from "../worker/index.js";

const ORIGIN = "https://ludwie.com";
const assets = { fetch: async (r) => new Response(`asset ${new URL(r.url).pathname}`) };
const get = (path, init, env = {}) =>
  worker.fetch(new Request(ORIGIN + path, init), { ASSETS: assets, ...env }, { waitUntil() {} });

/** runs `fn` with the network answering from `answer(url)`; returns what was asked of it */
async function upstream(answer, fn) {
  const real = globalThis.fetch;
  const asked = [];
  globalThis.fetch = async (url, init) => {
    asked.push({ url: String(url), headers: new Headers(init?.headers) });
    return answer(String(url));
  };
  try {
    await fn();
  } finally {
    globalThis.fetch = real;
  }
  return asked;
}

const FOUND = {
  id: "5d1c",
  provider: "freesound",
  title: "Sad Hip Hop Piano Keys - 75bpm - Amin",
  creator: "nnaudio",
  license: "by",
  license_version: "4.0",
  license_url: "https://creativecommons.org/licenses/by/4.0/",
  foreign_landing_url: "https://freesound.org/people/nnaudio/sounds/123/",
  url: "https://cdn.freesound.org/previews/0/123_456-hq.mp3",
  duration: 25600,
  tags: [{ name: "piano" }, { name: "75bpm" }],
  filesize: 409600,
};
const SONG = {
  ...FOUND,
  id: "9a7e",
  provider: "jamendo",
  title: "Disco Fever",
  foreign_landing_url: "https://www.jamendo.com/track/582248",
  url: "https://prod-1.storage.jamendo.com/?trackid=582248&format=mp32",
  duration: 235000,
  filesize: undefined,
};
const RECORD = {
  ...FOUND,
  id: "c0de",
  provider: "wikimedia_audio",
  title: "Stringed Disco",
  foreign_landing_url: "https://commons.wikimedia.org/wiki/File:Stringed_Disco.oga",
  url: "https://upload.wikimedia.org/wikipedia/commons/0/0e/Stringed_Disco_%28MacLeod%2C_Kevin%29.oga",
  duration: 175000,
  filesize: 4604953,
};

test.describe("the site's addresses", () => {
  test("an old address sends every request on to ludwie.com, its path and query kept, and ludwie.com answers itself", async () => {
    const at = (url) => worker.fetch(new Request(url), { ASSETS: assets }, { waitUntil() {} });
    for (const old of ["https://claudius.devlato.com", "https://www.ludwie.com"]) {
      const r = await at(`${old}/docs/guide/cli.html?x=1#y`);
      expect(r.status, old).toBe(301);
      expect(r.headers.get("location"), old).toBe("https://ludwie.com/docs/guide/cli.html?x=1");
      const search = await at(`${old}/studio/samples/search?q=sad%20piano`);
      expect(search.headers.get("location"), old).toBe("https://ludwie.com/studio/samples/search?q=sad%20piano");
    }
    const home = await at("https://ludwie.com/");
    expect(home.status).toBe(200);
    expect(await home.text()).toBe("asset /");
  });
});

test.describe("the samples Worker", () => {
  // run as a Worker runs off the edge, with no cache: serve.mjs puts one in for the test server, and a spec that loads it
  // (the smoke test does) may have run in this process first, keeping the previews these tests serve
  test.beforeEach(() => {
    delete globalThis.caches;
  });

  test("searches Openverse for the words with its filters, and passes on the recordings it can play", async () => {
    let body;
    const asked = await upstream(
      () =>
        Response.json({
          results: [
            FOUND,
            SONG,
            RECORD,
            { ...FOUND, id: "nc", license: "by-nc" },
            { ...RECORD, id: "huge", filesize: 80 * 1024 * 1024 },
            { ...RECORD, id: "flac", url: "https://upload.wikimedia.org/wikipedia/commons/a/ab/x.flac" },
            {
              ...RECORD,
              id: "paper",
              title: "Human-Vocal-Attractiveness-as-Signaled-by-Body-Size-Projection-pone.0062397.s008",
              url: "https://upload.wikimedia.org/wikipedia/commons/1/1e/Human-Vocal-Attractiveness-pone.0062397.s008.oga",
            },
            { ...FOUND, id: "elsewhere", url: "https://example.com/x.mp3" },
          ],
        }),
      async () => {
        const r = await get("/studio/samples/search?q=Disco%20%20Strings");
        expect(r.status).toBe(200);
        expect(r.headers.get("cache-control")).toBe("public, max-age=86400");
        body = await r.json();
      },
    );
    expect(asked).toHaveLength(1);
    const up = new URL(asked[0].url);
    expect(up.origin + up.pathname).toBe("https://api.openverse.org/v1/audio/");
    expect(Object.fromEntries(up.searchParams)).toEqual({
      q: "disco strings",
      license: "cc0,by",
      source: "freesound,jamendo,wikimedia_audio",
      page_size: "20",
      mature: "false",
    });
    expect(asked[0].headers.get("user-agent")).toMatch(/^claudius-site\//);
    const common = {
      creator: "nnaudio",
      license: "by",
      license_version: "4.0",
      license_url: "https://creativecommons.org/licenses/by/4.0/",
      tags: ["piano", "75bpm"],
    };
    expect(body.results).toEqual([
      {
        ...common,
        id: "freesound:123",
        provider: "freesound",
        title: "Sad Hip Hop Piano Keys - 75bpm - Amin",
        page: "https://freesound.org/people/nnaudio/sounds/123/",
        audio: "audio/0/123_456.ogg",
        ext: "ogg",
        seconds: 25.6,
      },
      {
        ...common,
        id: "jamendo:582248",
        provider: "jamendo",
        title: "Disco Fever",
        page: "https://www.jamendo.com/track/582248",
        audio: "audio/jamendo/582248.mp3",
        ext: "mp3",
        seconds: 235,
      },
      {
        ...common,
        id: "commons:Stringed_Disco_(MacLeod,_Kevin).oga",
        provider: "wikimedia_audio",
        title: "Stringed Disco",
        page: "https://commons.wikimedia.org/wiki/File:Stringed_Disco.oga",
        audio: "audio/commons/0/0e/Stringed_Disco_%28MacLeod%2C_Kevin%29.oga",
        ext: "oga",
        seconds: 175,
      },
    ]);
  });

  test("takes a few words of letters and digits, and asks no one for anything else", async () => {
    const asked = await upstream(
      () => Response.json({ results: [] }),
      async () => {
        for (const q of ["anything at all", "R&B", "drum 'n' bass", "70s soul", "música brasileira"]) {
          expect((await get(`/studio/samples/search?q=${encodeURIComponent(q)}`)).status, q).toBe(200);
        }
        for (const q of ["", "  ", "<script>", "a/b", "../etc", "x".repeat(61), "-dash first"]) {
          expect((await get(`/studio/samples/search?q=${encodeURIComponent(q)}`)).status, q).toBe(400);
        }
      },
    );
    expect(asked).toHaveLength(5);
  });

  test("lets a visitor ask Openverse only so often, but not for what the edge has kept", async () => {
    const kept = new Map();
    globalThis.caches = {
      default: { match: async (r) => kept.get(r.url)?.clone(), put: async (r, res) => void kept.set(r.url, res) },
    };
    let left = 1;
    const asked_by = [];
    const env = {
      SEARCHES: {
        limit: async ({ key }) => {
          asked_by.push(key);
          return { success: left-- > 0 };
        },
      },
    };
    const from = (ip) => ({ headers: { "cf-connecting-ip": ip } });
    await upstream(
      () => Response.json({ results: [FOUND] }),
      async () => {
        expect((await get("/studio/samples/search?q=disco", from("1.2.3.4"), env)).status).toBe(200);
        // kept at the edge: asked again, it costs nothing
        await new Promise((r) => setTimeout(r, 0));
        expect((await get("/studio/samples/search?q=disco", from("1.2.3.4"), env)).status).toBe(200);
        const r = await get("/studio/samples/search?q=funk", from("1.2.3.4"), env);
        expect(r.status).toBe(429);
        expect(r.headers.get("retry-after")).toBe("60");
      },
    );
    expect(asked_by).toEqual(["1.2.3.4", "1.2.3.4"]);
  });

  test("searches as the site's registered application, with a token it asks for once, when it has the key", async () => {
    const env = { OPENVERSE_CLIENT_ID: "the-id", OPENVERSE_CLIENT_SECRET: "the-secret" };
    const asked = await upstream(
      (url) =>
        url.endsWith("/auth_tokens/token/") ? Response.json({ access_token: "tok-1", expires_in: 43200 }) : Response.json({ results: [FOUND] }),
      async () => {
        // two searches the edge has not kept: one token, both searches with it
        for (const q of ["registered%20one", "registered%20two"]) {
          const r = await get(`/studio/samples/search?q=${q}`, undefined, env);
          expect(r.status).toBe(200);
          expect(r.headers.get("x-library-auth")).toBe("registered");
        }
      },
    );
    const tokens = asked.filter((a) => a.url.endsWith("/auth_tokens/token/"));
    const searches = asked.filter((a) => a.url.startsWith("https://api.openverse.org/v1/audio/"));
    expect(tokens).toHaveLength(1);
    expect(searches).toHaveLength(2);
    for (const s of searches) expect(s.headers.get("authorization")).toBe("Bearer tok-1");
  });

  test("searches anonymously when Openverse refuses the token, says so, logs why, and asks again only later", async () => {
    // another application than the test above's, whose token this isolate holds
    const env = { OPENVERSE_CLIENT_ID: "refused-id", OPENVERSE_CLIENT_SECRET: "the-secret" };
    const logged = [];
    const error = console.error;
    console.error = (line) => logged.push(String(line));
    try {
      const asked = await upstream(
        (url) =>
          url.endsWith("/auth_tokens/token/") ? new Response("unverified", { status: 401 }) : Response.json({ results: [FOUND] }),
        async () => {
          for (const q of ["refused%20one", "refused%20two"]) {
            const r = await get(`/studio/samples/search?q=${q}`, undefined, env);
            expect(r.status).toBe(200);
            expect(r.headers.get("x-library-auth")).toBe("anonymous");
          }
        },
      );
      const tokens = asked.filter((a) => a.url.endsWith("/auth_tokens/token/"));
      expect(tokens, "asked once, not again for each search").toHaveLength(1);
      for (const s of asked.filter((a) => a.url.startsWith("https://api.openverse.org/v1/audio/"))) {
        expect(s.headers.get("authorization")).toBeNull();
      }
      expect(logged).toContain("openverse gave no token: its token endpoint answered 401");
    } finally {
      console.error = error;
    }
  });

  test("says the library is busy when Openverse limits it, and which of its quotas the search used", async () => {
    const limited = { "x-ratelimit-limit-anon_burst": "100/min", "x-ratelimit-available-anon_burst": "0" };
    await upstream(
      () => new Response("slow down", { status: 429, headers: limited }),
      async () => {
        const r = await get("/studio/samples/search?q=vinyl%20crackle");
        expect(r.status).toBe(503);
        expect(r.headers.get("retry-after")).toBe("60");
        expect(r.headers.get("x-library-auth")).toBe("anonymous");
        expect(r.headers.get("x-ratelimit-available-anon_burst")).toBe("0");
        expect(r.headers.get("x-ratelimit-limit-anon_burst")).toBe("100/min");
      },
    );
  });

  /** a store as Workers KV keeps one, in memory, with what it holds already (`entries`, each kept as JSON) */
  const store = (entries = {}) => {
    const kept = new Map(Object.entries(entries).map(([k, v]) => [k, JSON.stringify(v)]));
    return {
      kept,
      get: async (k, type) => (kept.has(k) ? (type === "json" ? JSON.parse(kept.get(k)) : kept.get(k)) : null),
      put: async (k, v) => void kept.set(k, v),
    };
  };
  const searches = (asked) => asked.filter((a) => a.url.startsWith("https://api.openverse.org/v1/audio/"));
  const DAY_MS = 86_400_000;

  test("keeps what Openverse found in its store, and answers the search from there while it is recent", async () => {
    const KEPT = store();
    const asked = await upstream(
      () => Response.json({ results: [FOUND] }),
      async () => {
        expect((await get("/studio/samples/search?q=sad%20piano", undefined, { KEPT })).status).toBe(200);
        // the edge kept nothing here: the store answers, and Openverse is not asked again
        const again = await get("/studio/samples/search?q=sad%20piano", undefined, { KEPT });
        expect(again.status).toBe(200);
        expect(again.headers.get("x-kept")).toBe("store");
        expect((await again.json()).results.map((r) => r.id)).toEqual(["freesound:123"]);
      },
    );
    expect(searches(asked)).toHaveLength(1);
    expect(JSON.parse(KEPT.kept.get("search:sad piano")).results.map((r) => r.id)).toEqual(["freesound:123"]);
  });

  test("answers from its store when Openverse is busy, however old, and says busy only when it kept nothing", async () => {
    const old = { at: Date.now() - 40 * DAY_MS, results: [{ id: "freesound:9", audio: "audio/0/9_1.ogg" }] };
    const KEPT = store({ "search:vinyl crackle": old });
    await upstream(
      () => new Response("slow down", { status: 429 }),
      async () => {
        const r = await get("/studio/samples/search?q=vinyl%20crackle", undefined, { KEPT });
        expect(r.status).toBe(200);
        expect(r.headers.get("x-kept")).toBe("store, the library refused");
        // a browser asks again soon, for Openverse's newer answer
        expect(r.headers.get("cache-control")).toBe("public, max-age=60");
        expect((await r.json()).results.map((x) => x.id)).toEqual(["freesound:9"]);
        expect((await get("/studio/samples/search?q=tape%20hiss", undefined, { KEPT })).status).toBe(503);
      },
    );
  });

  test("asks Openverse again for what its store kept long ago, and an empty answer after a day", async () => {
    const KEPT = store({
      "search:old strings": { at: Date.now() - 20 * DAY_MS, results: [{ id: "freesound:7", audio: "audio/0/7_1.ogg" }] },
      "search:new strings": { at: Date.now() - 2 * DAY_MS, results: [{ id: "freesound:8", audio: "audio/0/8_1.ogg" }] },
      "search:rare thing": { at: Date.now() - 2 * DAY_MS, results: [] },
    });
    const asked = await upstream(
      () => Response.json({ results: [FOUND] }),
      async () => {
        for (const q of ["old%20strings", "new%20strings", "rare%20thing"]) {
          expect((await get(`/studio/samples/search?q=${q}`, undefined, { KEPT })).status).toBe(200);
        }
      },
    );
    // the 20-day-old answer and the empty one are asked again and kept anew; the 2-day-old answer is not
    expect(searches(asked).map((a) => new URL(a.url).searchParams.get("q"))).toEqual(["old strings", "rare thing"]);
    for (const q of ["old strings", "rare thing"]) {
      expect(JSON.parse(KEPT.kept.get(`search:${q}`)).results.map((r) => r.id)).toEqual(["freesound:123"]);
    }
  });

  test("answers a visitor who has asked too often from its store, where it kept the search", async () => {
    const KEPT = store({ "search:soul": { at: Date.now() - 30 * DAY_MS, results: [{ id: "freesound:5", audio: "audio/0/5_1.ogg" }] } });
    const env = { KEPT, SEARCHES: { limit: async () => ({ success: false }) } };
    const asked = await upstream(
      () => Response.json({ results: [FOUND] }),
      async () => {
        const r = await get("/studio/samples/search?q=soul", undefined, env);
        expect(r.status).toBe(200);
        expect(r.headers.get("x-kept")).toBe("store, not asked again yet");
        expect((await get("/studio/samples/search?q=funk", undefined, env)).status).toBe(429);
      },
    );
    expect(searches(asked)).toHaveLength(0);
  });

  test("serves each library's recordings by their paths, and no other file", async () => {
    const asked = await upstream(
      (url) => new Response("OggS", { headers: { "content-length": "4", "x-from": url } }),
      async () => {
        const r = await get("/studio/samples/audio/0/123_456.ogg");
        expect(r.status).toBe(200);
        expect(r.headers.get("content-type")).toBe("audio/ogg");
        expect(r.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
        expect(await r.text()).toBe("OggS");
        expect((await get("/studio/samples/audio/jamendo/582248.mp3")).headers.get("content-type")).toBe("audio/mpeg");
        const commons = "/studio/samples/audio/commons/0/0e/Stringed_Disco_%28MacLeod%2C_Kevin%29.oga";
        expect((await get(commons)).headers.get("content-type")).toBe("audio/ogg");
        for (const path of [
          "/studio/samples/audio/0/123.ogg",
          "/studio/samples/audio/x/123_456.ogg",
          "/studio/samples/audio/jamendo/x.mp3",
          "/studio/samples/audio/commons/0/0e/x.flac",
          "/studio/samples/audio/commons/0/0e/..%2F..%2Fx.ogg",
          "/studio/samples/audio/commons/zz/0e/x.ogg",
          "/studio/samples/list",
        ]) {
          expect((await get(path)).status, path).toBe(404);
        }
      },
    );
    expect(asked.map((a) => a.url)).toEqual([
      "https://cdn.freesound.org/previews/0/123_456-hq.ogg",
      "https://prod-1.storage.jamendo.com/?trackid=582248&format=mp32",
      "https://upload.wikimedia.org/wikipedia/commons/0/0e/Stringed_Disco_%28MacLeod%2C_Kevin%29.oga",
    ]);
  });

  test("leaves out a paper's supplementary recordings, as ludwie does, and not music with numbers", () => {
    for (const name of [
      "Human-Vocal-Attractiveness-as-Signaled-by-Body-Size-Projection-pone.0062397.s008.oga",
      "Birdsong-Learning-pbio.1001234.s012.ogg",
      "12868_2015_123_MOESM1_ESM.oga",
      "12868 2015 123 MOESM1 ESM.oga",
      "Human Vocal Attractiveness pone.0062397.s008.oga",
      "srep01234-s2.oga",
      "fpsyg-05-00123-s001.oga",
      "Supplementary audio 3.ogg",
    ]) {
      expect(supplement(`commons:${name}`), name).toBe(true);
    }
    for (const name of ["Clean Soul (ISRC USUAN1300033).mp3", "Track 05 - 1999 mix.ogg", "Pone song s1.ogg", "Gymnopedie No.1.ogg"]) {
      expect(supplement(`commons:${name}`), name).toBe(false);
    }
  });

  test("turns down a recording too long for the demo, said or not", async () => {
    await upstream(
      () => new Response("x", { headers: { "content-length": String(64 * 1024 * 1024) } }),
      async () => expect((await get("/studio/samples/audio/0/123_456.ogg")).status).toBe(413),
    );
    // a body longer than its library says is read no further than the cap: a stream that would go on for ever
    let pulled = 0;
    const endless = () =>
      new Response(
        new ReadableStream({
          pull(c) {
            pulled += 1;
            c.enqueue(new Uint8Array(1024 * 1024));
          },
        }),
        { headers: { "content-length": "4" } },
      );
    await upstream(endless, async () => {
      expect((await get("/studio/samples/audio/jamendo/582248.mp3")).status).toBe(413);
    });
    expect(pulled).toBeLessThan(20);
  });

  test("leaves every other path to the static assets, and takes only GET", async () => {
    expect(await (await get("/studio/")).text()).toBe("asset /studio/");
    expect((await get("/studio/samples/search?q=vinyl%20crackle", { method: "POST", body: "x" })).status).toBe(405);
  });
});
