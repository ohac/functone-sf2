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

## Other available fixtures and gaps

The local TimGM examples include bass, snare, closed hi-hat and ride. MuseScore
General examples include a multi-zone snare and a selected acoustic-bass Zone.
Piano, electric piano, jazz guitar and fingered bass were selected and
measured, but their all-zone compile was blocked by current timecents bounds
and/or the 32-Zone limit. They are not represented as playable listening
fixtures. The evaluation did not create jazz-guitar chord fixtures because
that Program did not compile under current limits.

There is no dedicated Ride swing pattern or piano low/mid/high fixture in
this run. Those remain useful follow-up listening coverage, not evidence of
SF6 completion.
