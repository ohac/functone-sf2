# Roadmap

Independent SoundFont compiler work. Milestones not listed as Complete remain planned.

| Milestone | Scope | Status |
|---|---|---|
| SF1 | SoundFont Analysis and Instrument Extraction | Complete |
| SF2 | One-shot WASM Plugin Generation | Complete |
| SF3 | Nix Builder and Reproducible Builds | Complete |
| SF4 | Melodic Instruments, Loop and Velocity Layers | Complete |
| SF5 | Declarative Management and GM Integration | Complete |
| SF6 | Real SoundFont Compatibility and Listening Evaluation | In progress |

## SF2 handoff

SF1 produces a deterministic IR and extracted PCM files. SF2 converts one selected
IR sound/Zone into a one-shot Plugin Source bundle matching Functone Plugin ABI v1.
The compiler deliberately does not implement a general SF2 runtime or claim complete
SF2 playback compatibility. SF3 added Nix Builder integration and
build-time Registry generation without IFD. SF5 adds deterministic GM Catalog
v1, independent per-selection Nix bundles, PM5 Registry composition, JSON
discovery filters, and a non-overwriting Project v1 Source template helper.

SF6 evaluates real licensed/local SoundFonts, but does not claim broad GM
compatibility. SF6.1 expanded the multi-Zone envelope range and descriptor
policy; MuseScore Piano still exceeds the unchanged 16 MiB embedded PCM cap,
and full Modulator support and listening coverage remain outstanding. The
compatibility matrix, reference comparison, available listening fixtures and
completion conditions are in [`SF6_COMPATIBILITY_MATRIX.md`](SF6_COMPATIBILITY_MATRIX.md),
[`SF6_LISTENING_GUIDE.md`](SF6_LISTENING_GUIDE.md), and
[`SF6_COMPLETION.md`](SF6_COMPLETION.md). SF6 remains In progress until the
documented compatibility gaps are addressed and evaluated.

The post-SF6.1 pitch review corrected the signed `chPitchCorrection` playback
offset and fixed relative IR roots in multi-Zone Sample processing. Real
TimGM6mb output, prior Muse measurements, Bundle migration, and remaining Fuel
observations are in
[`PITCH_CORRECTION_COMPATIBILITY.md`](PITCH_CORRECTION_COMPATIBILITY.md).
SF3/Vorbis-compressed SoundFonts remain unsupported and are a future
compatibility candidate; this compiler does not download or decode them.

## SF3 result

`lib.<system>.mkSoundFontPlugin` performs SF2 validation, extraction, planning,
compilation, and Bundle validation in a normal derivation. The
`lib.<system>.mkPluginRegistry` helper hashes Bundles in its build phase and
emits the existing PM5 Registry v1 shape without IFD. Functone's existing
`lib.mkPluginRegistry` and Plugin Host are unchanged. See
[`SF3_COMPLETION.md`](SF3_COMPLETION.md) and [`NIX_BUILDER.md`](NIX_BUILDER.md).

Sample-bearing Plugin modules and original SF2 waveform data must not be
redistributed unless the source license explicitly permits it. Reproducible
builds do not grant redistribution rights. SF4 adds Multi-Zone selection,
shared PCM storage, deterministic Layer mixing, per-Zone loop/envelope/tuning,
strict linked-Stereo Pair validation, explicit Q4.28 mono downmix, and the
`allZones` / `downmixStereo` Nix Builder options. Its bounded playback
limitations are recorded in [`SF4_COMPLETION.md`](SF4_COMPLETION.md); it is
not a claim of full SF2 compatibility. SF5 integration evidence and limits are
recorded in [`SF5_COMPLETION.md`](SF5_COMPLETION.md).
