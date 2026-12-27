# SF2 Completion — One-shot WASM Plugin Generation

## Scope

SF2 adds `functone-sf2 compile` for converting one sound and one explicitly
selected IR v1 Zone into a self-contained mono Source Plugin Bundle. It uses
the Functone ABI v1 and does not change the Functone repository, Project Format,
or ABI. SF2 is not a general SF2 playback engine.

## Build and selection contract

```sh
functone-sf2 compile IR_DIR --plan --json
functone-sf2 compile IR_DIR --approximate --output NEW_BUNDLE_DIR
```

The plan performs strict IR and source Sample validation without compiling WASM.
Compilation requires `--approximate` because the complete SF2 default Modulator
set and playback semantics are unavailable. Multi-selection IR requires
`--selection-index`; multi-Zone selections require `--zone-index`. The compiler
does not select the first Zone implicitly. A loop-mode Zone requires the explicit
`--ignore-loop --approximate` combination and is emitted as a one-shot. Stereo
and linked Samples are rejected.

Bundle files are `plugin.json`, `module.wasm`, and `provenance.json`. The Guest
embeds the selected original PCM16/PCM24 payload and has no runtime parser,
external asset, WASI, file, or network access. PCM is converted to Q4.28 with
signed little-endian extension; PCM16 shifts by 13 and PCM24 by 5. Playback uses
a Q32.32 position, linear interpolation, and ties-to-even integer interpolation.
The pitch step includes output/source sample-rate ratio, Root Key, Original
Pitch fallback, coarse/fine tuning, Pitch Correction, and Scale Tuning. Velocity
is linear amplitude 0..1; Initial Attenuation is `10^(-centibels/200)`. These
choices are approximations and do not implement SF2 default modulators, filter,
envelope, pan, velocity layers, or multiple simultaneous Zones.

Output frame count is Host-controlled. Guest processing is block-partition
invariant because source position is derived from absolute Voice-relative frame.
The Guest outputs silence after effective Sample End. It cannot extend Note or
Project duration: projects must provide sufficient gate/release extent for a
one-shot to finish, and the Host Release Envelope changes the audible decay.

## Identity and resources

The compiler verifies IR schema/version, recomputed Selection Identity and
Candidate ID, Manifest/Instrument selection equality, each Sample file's
regular-file path and SHA-256, WAV metadata, Frame count, source/effective
ranges, and supported Root/Tuning/Attenuation ranges. Unknown IR fields are
rejected. Output is staged beside the target and published only if the target
does not exist. The compiler's Build Identity includes source SF2 and selection
identities, document/sample hashes, selection/Zone index, Guest source hash,
engine/ABI/conversion versions, target, and Rust version. The Plugin ID is
`org.functone.sf2.` plus 47 lowercase SHA-256 hex digits (64 bytes total).
Selection Identity, Build Identity, Module SHA-256, and Manifest SHA-256 remain
separate values.

| Limit | Value |
|---|---:|
| each IR JSON file | 64 MiB |
| total Sample WAVs inspected | 512 MiB |
| selected embedded PCM | 16 MiB |
| module | 32 MiB, Host limit |
| Guest Memory | 64 MiB, Host limit; fixed ABI scratch arena is 128 KiB |
| Process block | ABI maximum 4096 frames |
| default smoke Fuel | Host default 10,000,000 Fuel per call |

No Host limit is changed. Guest module storage is original PCM bytes plus the
shared playback engine. Large Samples are rejected before Build at 16 MiB.
Fuel is an instruction budget, not a wall-clock timeout. Plugin output remains
`impure` and bypasses Persistent Sequence Renderer Cache per current Host rules.

## Dependency and safety review

The Rust Guest uses source vendored from Functone commit
`4a0ae4977f1273d38234276767c4f469456c5ac2`: `functone-plugin-api` and
`functone-plugin-sdk` 0.1.0, MIT. The Guest build is offline and locked, targets
`wasm32-unknown-unknown`, and is pinned to Rust 1.85.1. Guest code denies
`unsafe_code`; six narrow lint allowances cover the required exported ABI
symbol attributes, with no unsafe block or unsafe operation.

SF1's `soundfont` 0.1.0 dependency contained a checked but reachable
`transmute` in Generator enum parsing. SF2 vendors the MIT crate and replaces
that conversion with a bounded safe table lookup. Its test covers IDs 0, 60,
61, and 65535. No `unsafe` remains in the vendored parser source. The parser
crate's public API and behavior outside that conversion are unchanged.

## Verification record

On NixOS x86_64-linux, `cargo test` passed 8 unit tests and 5 CLI integration
tests. With `SF2_FUNCTONE_BIN` pointing at the Plugin-enabled Functone Native
binary from the requested baseline checkout, the Host tests also passed Plugin
inspect/install/verify, Project Validate/Render, repeated-render identity, Node
Output, Stem Output, and Exact Range PCM-prefix equality. The Host tests checked
PCM16 and PCM24 endpoints, Velocity 0.5, octave pitch, 44.1/48/96 kHz operation,
1/64/512/2048/4096-frame and longer renders, and silence after Sample End. All
tests use temporary directories and a temporary Plugin Store.

For a short synthetic PCM24 input (24 embedded bytes), the Module was 13,724
bytes and the Host accepted and rendered it. For the Nix-packaged compiler on a
synthetic PCM16 IR (16 embedded bytes), the Module was 13,680 bytes, with
Module SHA-256
`f76eb6ecd8537d774640e5da5bd5b64d0b2eb03b562be28544158d70fa1cc95b`, Manifest
SHA-256
`e74fedcfd2b0b604ac6c84891e16085e012e52158e7adacca653c03b15cf5c72`, and
Provenance SHA-256
`c600cf6cdf8e5aff3f4062334ef7296245b49e84d88a3d5d45ad90d692590d14`. Two
different output directories from the same Nix package produced matching Plugin
ID, Module, Manifest, and Provenance hashes. The 64 MiB Memory maximum and the
Host default 10,000,000 Fuel per call were accepted; the Host does not expose
actual Fuel consumed, so no consumption figure is claimed.

`cargo fmt --all -- --check`, strict Clippy, Native release build, locked offline
`wasm32-unknown-unknown` Guest release build, `nix flake check`, Nix package
build, and `nix run .#functone-sf2 -- --help` passed. The packaged CLI also
compiled the synthetic IR without the repository checkout, confirming its
Guest source and Rust target toolchain are included in the Nix package. Nix
reported `aarch64-linux` as incompatible with the current host and omitted it;
that platform is unverified. The Functone main repository remained unchanged.

No licensed real-world SF2 was present or downloaded. These results establish
implementation behavior on synthetic data, not sound quality or broad
compatibility with external SoundFonts.

## Post-SF6.1 pitch and path compatibility review

After SF6.1, the Muse-authored `f667956bbdddeb18280960f0001273c2829989f7`
patch supplied for this review was applied. `chPitchCorrection` is now added
with its signed value, and zero correction remains zero. New synthetic tests
cover signed corrections, tuning generator combinations, extracted IR fields,
and measured real ABI v1 Guest output. The correction also has a dedicated
[compatibility record](PITCH_CORRECTION_COMPATIBILITY.md), including local
TimGM6mb per-Program and per-note measurements.

The compiler now canonicalizes and validates the IR root before passing it to
multi-Zone/Stereo Sample helpers. Relative and absolute compile paths work;
Sample traversal and symlink rejection remain in force. Single- and
multi-Zone engine identity labels advanced to distinguish new recompiles.
Existing IR v1 can be recompiled without re-extraction, but old installed
Bundles and Projects are not changed automatically.

The same real Host test found the TimGM Strings CLP Fuel limit is exceeded in
`process`, not `create`: 10M Fuel fails on a 2,048-frame Process call, while an
explicit 100M per-call budget completes. The SF2 Guest does not copy or hash
PCM during Create. Project-level Fuel configuration remains a Functone Host
responsibility and was not changed here. Fuel and Module compilation results
are recorded in the compatibility document.

## Deferred to SF3 and known limits

- Cross-host/toolchain bit-identical builds and a Nix SoundFont-to-Bundle Builder.
- Functone PM5 `mkPluginRegistry` may inspect Bundle output during Nix evaluation;
  a derivation-generated Bundle may require Import From Derivation.
- Looping, stereo/linked samples, layering, Velocity Layers, complete default or
  explicit Modulator processing, full Generator synthesis, SF2 envelope/filter,
  choke/exclusive class, and GM auto-assignment.
- Provenance is emitted next to the Bundle, but PM1 Install copies only the
  recognized Manifest/Module; retain the original compiler output or IR if
  provenance must be archived.
- Actual Samples are subject to SoundFont license terms. Reproducible extraction
  or compilation does not grant permission to distribute PCM or a Sample-bearing
  Plugin.
