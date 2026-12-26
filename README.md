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
