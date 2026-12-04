# Summary

[Introduction](introduction.md)

# Getting started

- [Install](getting-started/install.md)
- [Your first song](getting-started/first-song.md)
- [The studio](getting-started/studio.md)
- [Infinite Radio](getting-started/radio.md)
- [Working with an assistant](getting-started/assistants.md)

# Learn to make music

- [How a track is built](learn/basics/how-a-track-is-built.md)
- [Beats: tempo, bars and steps](learn/basics/beats.md)
- [Notes, scales and keys](learn/basics/notes-and-keys.md)
- [Bass lines](learn/basics/bass.md)
- [Chords and progressions](learn/basics/chords.md)
- [Melody](learn/basics/melody.md)
- [Song structure](learn/basics/structure.md)
- [Mixing](learn/basics/mixing.md)
- [Listening, judging, finishing](learn/basics/finishing.md)

# For producers and musicians

- [ludwie for DAW users](learn/producers/daw-users.md)
- [Harmony](learn/producers/harmony.md)
- [Rhythm and groove](learn/producers/rhythm.md)
- [Sounds, samples and sound design](learn/producers/sounds.md)
- [Arrangement and energy](learn/producers/arrangement.md)
- [Mixing and mastering](learn/producers/mix-and-master.md)
- [Coming from Strudel or TidalCycles](learn/producers/strudel.md)
- [Genres, mutation and evolution](learn/producers/genres-and-evolution.md)

# Cookbook

- [Example songs, the 1990s to the 2020s](cookbook/examples.md)
- [House, deep house and techno](cookbook/four-on-the-floor.md)
- [Trap and lofi](cookbook/hip-hop.md)
- [Drum and bass, synthwave, future bass](cookbook/more-genres.md)
- [Trip-hop, big beat, electro house, nu-disco, filter house](cookbook/breaks-and-disco.md)
- [Dance-pop, neo-psychedelia, art rock, IDM, dub techno](cookbook/pop-psych-and-glitch.md)
- [Boom bap, UK drill, dubstep, UK garage, jungle](cookbook/hip-hop-and-uk-bass.md)
- [Afrobeats, amapiano, reggaeton, trance, neo-soul](cookbook/afro-latin-trance-and-soul.md)
- [Fusions](cookbook/fusions.md)
- [The drum machine](cookbook/drum-machine.md)
- [Remaking a song from audio](cookbook/remake.md)

# Language reference

- [Overview](language/overview.md)
- [Rhai in five minutes](language/rhai.md)
- [Mini-notation](language/mini-notation.md)
- [Patterns and time](language/patterns.md)
- [Pattern functions](language/pattern-functions.md)
- [Pitch: notes, scales and chords](language/pitch.md)
- [Sounds](language/sounds.md)
- [Song functions](language/song-functions.md)
- [Form and sections](language/form.md)
- [Mixing functions](language/mixing.md)
- [Songs as scripts](language/printing.md)
- [Errors and limits](language/limits.md)
- [Quick reference](language/quick-reference.md)

# Using ludwie

- [Command line](guide/cli.md)
- [MCP tools](guide/mcp.md)
- [HTTP API](guide/http-api.md)
- [Exporting](guide/export.md)
- [Publishing](guide/publish.md)
- [Sample packs](guide/packs.md)
- [Apple Loops and your own samples](guide/samples.md)
- [Samples from free online libraries](guide/online-samples.md)
- [Your voice](guide/voice.md)
- [Playing from a phone](guide/phone.md)
- [Files and settings](guide/files.md)
- [Themes](guide/themes.md)
- [Privacy and usage statistics](guide/privacy.md)
- [Updates](guide/updates.md)
- [Troubleshooting](guide/troubleshooting.md)

# Engineering

- [Architecture](engineering/architecture.md)
- [The song model](engineering/song-model.md)
- [Composition and theory](engineering/theory.md)
- [Patterns and the script engine](engineering/patterns.md)
- [Rendering, mixing and mastering](engineering/rendering.md)
- [The critic and the ears](engineering/critic.md)
- [Evolution and analysis](engineering/evolution-and-analysis.md)
- [Sample packs](engineering/packs.md)
- [Server, sessions and MCP](engineering/server.md)
- [The studio UI](engineering/ui.md)
- [Testing](engineering/testing.md)
- [Security model](engineering/security.md)

# Design decisions

- [About these records](design/README.md)
- [0001 Real audio only](design/0001-real-audio-only.md)
- [0002 Rust end to end](design/0002-rust.md)
- [0003 The blueprint is the song](design/0003-blueprint.md)
- [0004 Rhai with Strudel-style patterns](design/0004-script-language.md)
- [0005 One session, many clients](design/0005-one-session.md)
- [0006 A critic with ears](design/0006-critic.md)
- [0007 Which samples we ship](design/0007-sample-licensing.md)
- [0008 egui for native and web](design/0008-egui.md)
- [0009 Releases through pull requests](design/0009-releases.md)
- [0010 Samples from online libraries](design/0010-online-samples.md)
- [0011 Finding by meaning, on the device](design/0011-meaning-on-device.md)
- [0012 A history that only grows](design/0012-history.md)
- [0013 Requests in plain words, read on the device](design/0013-requests.md)
- [0014 A small model taught to read requests](design/0014-request-model.md)
- [0015 Requests said aloud, heard on the device](design/0015-spoken-requests.md)
- [0016 Settings any later ludwie reads](design/0016-settings-any-later-ludwie-reads.md)
- [0017 A rebuild that sounds like the recording](design/0017-rebuild-from-its-parts.md)
- [0018 Processors: effects with several tracks in](design/0018-processors.md)
- [0019 Libraries of sounds and effects](design/0019-libraries.md)
- [0020 Changing a song's genre](design/0020-change-a-songs-genre.md)
- [0021 Every kind of sample, ranked and varied](design/0021-every-kind-of-sample.md)
- [0022 A song's own sections](design/0022-a-songs-own-sections.md)
- [0023 The live mix, first by windows](design/0023-the-live-mix-by-windows.md)
- [0024 The radio in the app](design/0024-the-radio-in-the-app.md)
- [0025 The signal flow as the song's lanes](design/0025-the-signal-flow-as-lanes.md)
- [0026 Projects](design/0026-projects.md)
- [0027 Several projects at once](design/0027-several-projects-at-once.md)
- [0028 The smart flip](design/0028-smart-flip.md)
- [0031 What earlier versions made keeps working](design/0031-ludwie.md)

# Contributing

- [A tour of the repository](contributing/onboarding.md)
- [Development setup](contributing/setup.md)
- [Making a change](contributing/first-change.md)
- [Code style and review](contributing/review.md)
- [Benchmarks](contributing/benchmarks.md)
- [Writing docs](contributing/docs.md)
- [Releasing](contributing/releasing.md)
- [Working with AI agents](contributing/agents.md)

# Credits

- [What ludwie is built on](credits.md)
  - [Libraries](credits/libraries.md)

---

[Changelog](changelog.md)
