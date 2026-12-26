# SF6 Listening Guide

## Local files

Evaluation projects and audio are staged outside Git at:

```text
/tmp/sf6-listening/
```

Available Functone render pairs are `bass.json`/`bass.wav`,
`snare.json`/`snare.wav`, `hihat.json`/`hihat.wav`, and
`ride.json`/`ride.wav`. They were generated from the local TimGM6mb SoundFont
through the SF5 GM Catalog and PM5 Registry path. Each is mono 48 kHz PCM24.
The files are local evaluation products and are not included in this
repository. The SoundFont is identified as GPL-2 in the
[MuseScore SoundFonts handbook](https://musescore.org/en/handbook/3/soundfonts-and-sfz-files).
Do not redistribute these sample-bearing files without checking the source
license obligations for the intended use.

The MuseScore General closed-hi-hat fixture and TiMidity reference are also
staged there: `hihat.json`, `hihat.wav`, `sf6-hihat-reference.wav`,
`sf6-hihat-reference-level-matched.wav`, and `sf6-hihat-reference.mid`.
The two reference WAVs are the same note rendered by TiMidity++ 2.15.0;
the level-matched file is folded to mono, trimmed to the Functone extent and
gain-adjusted. MuseScore General v0.2 was identified as MIT, with attribution
requirements in its [license notice](https://musescore.org/en/comment/1064663).

Open the WAVs in a local audio player or DAW. They are short test fixtures,
not polished arrangements. The project JSON files are provided so the exact
render can be revalidated on a host with the required Plugin Bundle/Registry.

## Reference comparison: MuseScore General closed hi-hat

Both render paths used MIDI Note 42, velocity 96, 48 kHz, and a 0.711-second
gate, with 65,067 frames selected for analysis. TiMidity++ emitted stereo
PCM16; Functone emitted mono PCM24. The reference was averaged to mono and
boosted by 8.46 dB for a level-matched listening copy. The comparison is not
sample-aligned beyond the selected duration and is not bit-identical.

| Output | Peak | RMS | Spectral centroid |
|---|---:|---:|---:|
| Functone Plugin | −10.575 dBFS | −37.094 dBFS | 9,385 Hz |
| TiMidity reference, original level | −19.202 dBFS | −45.559 dBFS | 10,329 Hz |
| TiMidity reference, folded and level matched | −10.879 dBFS | −37.124 dBFS | 10,352 Hz |

The level-matched peak and RMS are close, while the centroid differs by about
967 Hz. This demonstrates a spectral difference for this fixture, not that
one renderer is universally better. Different interpolation, envelope,
attenuation, and unsupported Modulator behavior are relevant differences.

## SF6.1 listening projects

New projects and PCM24 WAVs are in `/tmp/sf6.1-listening/generated-projects/`.
They were validated and rendered through the plugin-enabled Functone Host
with explicit bundle paths. The low/mid/high piano file uses TimGM6mb; the
remaining named instruments also use TimGM6mb. Each is a starter fixture and
not a quality ranking.

| Project / WAV stem | Fixture |
|---|---|
| `timgm_piano_low_mid_high` | One project with MIDI 36, 60, 84 in sequence |
| `timgm_electric_piano_single` | MIDI 60 single note |
| `timgm_electric_piano_chord` | Simultaneous MIDI 48, 55, 60, 64 |
| `timgm_jazz_guitar_single` | MIDI 60 single note |
| `timgm_jazz_guitar_chord` | Simultaneous MIDI 48, 55, 60, 64 |
| `timgm_acoustic_bass_low` | Low-register notes, MIDI 36 and 43 |
| `timgm_finger_bass_low` | Low-register notes, MIDI 36 and 43 |
| `timgm_ride_swing` | Eight Ride Note 51 strikes over two bars with varied velocity |

Each project passed Validate and Render. A second full render produced byte-identical PCM, and an Exact Range render of the first 0.25 seconds matched the corresponding prefix of the full render. SHA-256 values below are over the PCM payload, in the project table's order: `3a1776d7c5a4c87844d8073f1b80ac7e8bc0517b5247cf7be3fb0ac97ef4e84f`, `95311a79e947aa5656e71edd3725753892d4aab1ea54ec80d94f63c272f6ab6a`, `cfcfe9669425ebff3e09d35b5905bc389e4dcc6c5c5ee17f23e716fd89342493`, `b5fda349abf00ad5aaaba1cadff0e362b4d7ee85faacff98a3483bc4e8bcb641`, `e4fea29f1e449963cefeeeb650ee8c187e9cf30914b18d4126463104d79d3ab1`, `9e3edc449c7f296ac0a1bf43647d3cab0608662155a7b1c1a275fac1acf5c393`, `7de415fcc52c5cfbed9d4872fe440371ef856f45d4ef986bfdae295f83d969fb`, and `6e1272470b0864183d30b745a6333796b13b07f383a7b4cce53d00d4cca88568`. They are local derived audio and are not tracked.

The SF6.1 synthetic host suite additionally exercises a 512-Zone plugin. The
full real-source compatibility matrix covers all requested selections. The
MuseScore Program 0 Piano still cannot be compiled because its selected PCM
exceeds the fixed 16 MiB cap; it is intentionally not thinned. A successful
Host render is not a substitute for user listening, and no subjective quality
evaluation has been completed.

## SF6.1 Engine 2 fixture

The SF6.1 output is in a separate directory; the original directory above was
left in place:

```text
/tmp/sf6.1-listening/
```

`muse-ep-project.json` is a one-note MuseScore General v0.2 Electric Piano
Project. Its generated Bundle is `muse-ep/`, and the full rendered audition is
`muse-ep-project.wav`. The note is A4 (MIDI 69), velocity about 0.756, at
48 kHz. This is a compact test starter, not a chord arrangement. The source
SoundFont is identified as MIT with attribution requirements; keep its
derived audio local unless downstream license obligations have been checked.

The Plugin Module SHA-256 is
`70af405b9ae07144ad35eff08b8a03b906be9910e315e9074535e54e26df061b`. The full
Project WAV SHA-256 is
`25b7f033cc27ad0762ff5c977449e2f9f1be1f18b0628304416bd73beaebd74e`.
Project Validate succeeded. A repeat full render, Node Output, and Stem output
had identical PCM bytes/hash. The 0.5-second Exact Range PCM matched the first
24,000 frames of the full render. The full Render reported sample peak
−18.06 dBFS and RMS −28.88 dBFS. These measurements characterize this one
fixture and do not claim SoundFont fidelity or subjective quality.
