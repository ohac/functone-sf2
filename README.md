# functone-sf2

`functone-sf2` is a native Rust CLI for bounded SoundFont 2 analysis, deterministic instrument/sample extraction, and SF2 IR v1 to WASM Source Plugin compilation.

```sh
functone-sf2 inspect bank.sf2 --json
functone-sf2 list bank.sf2 --programs
functone-sf2 extract bank.sf2 --programs 0,26,33 --output ./extracted
functone-sf2 compile ./extracted --plan --json
functone-sf2 compile ./ride-ir --approximate --output ./ride-plugin
```

The CLI never downloads SoundFonts. External SoundFont files are untrusted input and are not included in this repository. Extracted Samples retain their original sample rate and level. Output directories must not already exist.

Guest compilation uses Rust 1.85.1 and `wasm32-unknown-unknown`; the Nix
development shell and packaged CLI provide that pinned toolchain. A CLI built
with another supported Rust version can still inspect/extract, but `compile`
rejects a different `rustc` found on `PATH` rather than silently changing the
Guest build identity. Run compilation through `nix develop` or the Nix package.
See [pitch correction and compatibility](docs/PITCH_CORRECTION_COMPATIBILITY.md)
for the signed SF2 Sample Header correction and existing-Bundle migration.

When upgrading from a Bundle built before the signed pitch correction fix,
reuse its intact IR and compile to a new directory. For an all-Zone selection:

```sh
functone-sf2 compile ./instrument-ir --selection-index 0 --all-zones \
  --approximate --output ./instrument-corrected-v2
functone plugin inspect ./instrument-corrected-v2 --json
functone plugin install ./instrument-corrected-v2
```

The new engine identity produces a new Plugin ID. Update Project nodes with the
new ID and `plugin.json` Module SHA-256. Existing installed Bundles and
Projects are left untouched; no re-extraction is required while the IR is
available.

Run `nix develop`, then `cargo test`, `cargo fmt --all --check`, and
`cargo clippy --all-targets --all-features -- -D warnings`. `nix build` packages
the native CLI together with the Guest source and pinned Rust/WASM toolchain used
by `compile`.

### Commands

```sh
functone-sf2 inspect bank.sf2 --json
functone-sf2 list bank.sf2
functone-sf2 list bank.sf2 --programs --melodic-bank 0
functone-sf2 list bank.sf2 --drums --drum-bank 128 --drum-preset 0
functone-sf2 extract bank.sf2 --programs 0,26,33 --drums 51,53,59 --output ./sf2-ir
```

The default melodic Bank is 0, percussion Bank 128, and percussion Preset 0.
Selections are sorted and deduplicated; MIDI Program and percussion Note values are
0 through 127. The CLI will not overwrite an existing output directory.

The parser dependency is MIT-licensed and has a small raw SF2 API. Its limitations,
source review, safety boundary, extraction limits, and IR are documented in
[`SF1_COMPLETION.md`](docs/SF1_COMPLETION.md) and [`IR_V1.md`](docs/IR_V1.md).
See [third-party notices](THIRD_PARTY_NOTICES.md) for its license notice.
No external SoundFont or Sample data is included. SF3, ROM data, and unsupported
compressed content are rejected rather than silently converted.

See [Roadmap](docs/ROADMAP.md) and [IR v1](docs/IR_V1.md).

SF4 compiles one Selection's resolved Zones with `--all-zones`. The Guest
selects inclusive MIDI Key/Velocity matches, plays all matching layers, and
stores each referenced PCM Sample once while preserving Zone-specific ranges,
loops, tuning, attenuation, and envelopes. Layer contributions use a wide
Q4.28-scaled accumulator and one final ties-to-even conversion/saturation.
Verified linked Stereo Samples are one logical layer when
`--downmix-stereo` is explicit; the deterministic mono rule is
`(Left + Right) / 2` with ties-to-even conversion. Without the flag, Stereo
Pairs are rejected. `--approximate` remains required because the Modulator
matrix and complete SF2 behavior are not implemented. See
[SF4 Playback Engine v1](docs/PLAYBACK_ENGINE_SF4_V1.md) and
[SF4 Completion](docs/SF4_COMPLETION.md).
[One-shot Plugin v1](docs/ONE_SHOT_PLUGIN_V1.md) remains the historical
single-Zone conversion contract.

### Nix Builder (SF3)

The Flake exports `lib.<system>.mkSoundFontPlugin` and
`lib.<system>.mkPluginRegistry`; `allZones = true` enables the Multi-Zone
Compiler path and `downmixStereo = true` explicitly permits verified linked
Stereo Pair conversion. A Builder derivation runs `inspect`, `extract`,
`compile --plan`, and `compile`, then validates the Bundle. The Registry helper
reads generated Bundles only during its build phase, so using a Plugin
Derivation does not require IFD. See [Nix Builder](docs/NIX_BUILDER.md) and the
[Home Manager example](examples/home-manager-sf2-registry.nix).

```nix
ride = sf2.lib.${system}.mkSoundFontPlugin {
  inherit pkgs;
  soundfont = /path/to/ride.sf2;
  drums = [ 51 ];
  approximate = true;
};
registry = sf2.lib.${system}.mkPluginRegistry {
  inherit pkgs;
  bundles = [ ride ];
};
```

SoundFont Sample licensing applies to extracted PCM and generated WASM. Nix
Store paths are not encrypted, can be readable to other local users, and do not
create a GC root on their own. The helpers do not upload Sample-bearing output.

### GM Catalog and AI authoring (SF5)

`lib.<system>.mkSoundFontGMSet` builds one Bundle per selected 0-based GM
Program or percussion Note, then emits a PM5 Registry v1 and deployment and
portable Catalog v1. A missing or unsupported selection fails the build; no
selection falls back to Functone's built-in GM engine.

```sh
functone-sf2 catalog list deployment-catalog.json --json
functone-sf2 catalog info deployment-catalog.json --program 26 --json
functone-sf2 project template --catalog deployment-catalog.json --program 26 --output guitar.json
functone project validate guitar.json
```

The template records the exact Plugin ID, Version and Module SHA-256 without
embedding a path or granting execution permission. The Host still needs a PM5
Registry or explicit `--plugin-bundle ID=PATH`. Read the
[Catalog v1 specification](docs/GM_CATALOG_V1.md) and
[AI authoring guide](docs/AI_GM_AUTHORING_GUIDE.md) for lookup and constraints.

Templates now select a correlated, playable Key/Velocity pair from the verified
per-Zone build plan instead of combining independent range lists. One-shot
Gate length follows the longest active Sample; looped starters use a bounded
Gate and Host release. Guest and Host envelopes can multiply when both apply,
so the generated Project description calls that out. Catalog verification
reports schema/integrity, physical Bundle/Manifest/Provenance checks, and Host
execution as distinct states; Host execution is not part of `catalog verify`.

## GM Catalog and authoring (SF5)

`mkSoundFontGMSet` builds separate external Source Bundles for selected GM
Programs and percussion Notes, together with a PM5 Registry v1 and deployment
and portable GM Catalog v1 files. Use `functone-sf2 catalog list|info|verify`
for JSON discovery and `functone-sf2 project template` for a non-overwriting
Project v1 starter. The generated Plugin must still be explicitly authorized
by the Host. See [GM Catalog v1](docs/GM_CATALOG_V1.md), the
[AI authoring guide](docs/AI_GM_AUTHORING_GUIDE.md), and the
[SF5 completion record](docs/SF5_COMPLETION.md).

### Real SoundFont evaluation (SF6)

SF6 has evaluated the MIT-licensed MuseScore General v0.2 SoundFont and the
locally available GPL-2 TimGM6mb SoundFont. Evaluation files and generated
audio were kept outside this repository; no SoundFont samples, generated
WASM, or WAV files are included. SF6.1 accepts specification-range Volume
Envelope timecents in the multi-Zone engine and supports up to 512 Zone
descriptors / 256 physical Samples while keeping eight simultaneous layers,
16 MiB PCM, 32 MiB Module, and 64 MiB Guest limits. MuseScore's Piano still
exceeds the PCM limit and remains rejected; unsupported Modulators remain
approximations. SF6 is still In progress pending listening evaluation. See the [compatibility matrix](docs/SF6_COMPATIBILITY_MATRIX.md),
[listening guide](docs/SF6_LISTENING_GUIDE.md), and
[completion record](docs/SF6_COMPLETION.md).
