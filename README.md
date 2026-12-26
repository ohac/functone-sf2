# functone-sf2

`functone-sf2` is a native Rust CLI for bounded SoundFont 2 analysis, deterministic instrument/sample extraction, and SF2 IR v1 to one-shot WASM Source Plugin compilation.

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

SF2 compilation selects exactly one IR sound and Zone. It requires the explicit
`--approximate` acknowledgement because SF2 default Modulators and complete
playback behavior are not implemented. Loop playback is rejected unless
`--ignore-loop` is also requested. See [One-shot Plugin v1](docs/ONE_SHOT_PLUGIN_V1.md)
for the supported conversion, resource limits, note-duration behavior, and known
differences from complete SF2 playback.
