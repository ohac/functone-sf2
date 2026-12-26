# SF2 One-shot Plugin Conversion v1

This document records the original SF2 conversion contract. The current
single-Zone compiler can additionally apply supported loop and Volume Envelope
behavior under the identity-separated `sf4-zone-engine-1`; see
[`PLAYBACK_ENGINE_SF4_V1.md`](PLAYBACK_ENGINE_SF4_V1.md). The original Engine
identity remains distinct.

SF2 compiles one selected IR v1 sound and one selected Zone into a self-contained
mono Functone ABI v1 Source Bundle. This is sample playback, not a general SF2
renderer.

## Commands

```sh
functone-sf2 compile ride-ir --plan --json
functone-sf2 compile ride-ir --approximate --output ride-plugin
functone plugin inspect ride-plugin --json
functone plugin test ride-plugin --sample-rate 48000 --frames 48000 \
  --frequency 440 --velocity 1 --seed 0 -o ride-test.wav
python3 scripts/configure-one-shot-project.py ride-plugin -o ride-project.json
functone project validate ride-project.json --plugin-bundle \
  org.functone.sf2.ID=ride-plugin
functone project render ride-project.json --plugin-bundle \
  org.functone.sf2.ID=ride-plugin -o ride.wav
```

Replace the example identity with the generated `plugin_id` from `plugin.json`.
`compile --plan` validates and reports the selected sound/Zone, embedded PCM
size, Resource estimates, and approximations without generating WASM. Build
requires Rust 1.85.1, the `wasm32-unknown-unknown` target, and cached Cargo
dependencies; Cargo is invoked offline and locked.
The Nix package includes the Guest source and pinned target-enabled toolchain so
the installed CLI can compile without relying on the repository checkout.

Compilation requires the explicit `--approximate` acknowledgement. When the IR
has more than one selected sound or Zone, pass `--selection-index` and
`--zone-index`; the compiler never silently picks the first entry. A Sample with
SF2 loop mode is refused unless both `--ignore-loop` and `--approximate` are
given. Stereo or linked Samples are always refused.

## Conversion model

- Exactly one Zone, one mono PCM16 or PCM24 Sample, and the Zone's effective
  Sample interval are embedded. Original PCM is preserved in the WASM data
  segment. No runtime WAV parser, SF2 parser, file access, WASI, or external
  Sample is used.
- Declared IR Sample WAVs are streamed for SHA-256 and header validation; only
  the selected effective PCM interval is read into the embedding buffer.
- The Guest converts PCM16 with signed extension and a 13-bit left shift, or
  PCM24 with signed extension and a 5-bit left shift, into Q4.28. Interpolation
  uses a Q32.32 playback position and linear interpolation with ties-to-even
  integer division. Output gain is quantized by the Functone SDK's Q4.28 helper.
- Output-to-source position uses the Sample Rate ratio and a fixed-point step.
  Note frequency is measured against the selected Root Key. Generator 58 can
  override the Sample's Original Pitch. Coarse/Fine tuning and Sample Pitch
  Correction are folded into the step. Scale Tuning scales the pitch interval.
- A selected GM percussion Note is recorded as selection provenance, distinct
  from the Sample Root Key. The Project helper uses that MIDI Note as the
  Project pitch so key-zone checks select the intended percussion Zone; the
  Sample Root Key still determines playback-rate tuning.
- Velocity is a linear amplitude multiplier in 0..1 and is checked against the
  resolved Velocity Range. Initial Attenuation uses the SF2 centibel amplitude
  approximation `10^(-centibels / 200)`. SF2 default Modulators and all explicit
  Modulator records are not rendered. Default velocity curves, filters,
  envelopes, pan, layers, and many other SF2 generators are not reproduced.
- The Host determines frames and note extent. The Guest does not request a tail.
  Playback starts at Voice-relative frame zero and stops after the effective
  Sample interval, then writes silence. To hear a Sample longer than the Note
  Gate, author a Gate and Release Envelope long enough for the desired extent;
  Release changes the Sample's natural decay. This cannot extend the Project
  beyond the Host's render extent.
- Calls are block-partition invariant: the absolute Voice-relative frame
  determines playback position. There is no loop, choke, cross-note state,
  stereo, or automatic layering.

Approximation notices are carried in `provenance.json`. The generated Host
Manifest contains only supported Manifest v1 fields and declares `impure`, as
required by the current Host. Project Validation checks Bundle identity without
running Guest DSP. Plugin output is not eligible for Persistent Sequence
Renderer Cache.

## Limits

| Item | Compiler limit / Host contract |
|---|---:|
| IR JSON document | 64 MiB each |
| Total inspected Sample WAVs | 512 MiB |
| Embedded selected PCM | 16 MiB |
| WASM Module | 32 MiB (Host limit) |
| Guest linear memory | 64 MiB (Host limit); Guest ABI scratch arena is 128 KiB |
| Process block | ABI maximum 4096 frames |
| Per-call Fuel | Host smoke default 10,000,000, adjustable by Host CLI |

The 16 MiB PCM cap leaves room below the 32 MiB Module cap for code and data
overhead. The Guest has no growing runtime allocation path for Sample playback.
Fuel measures Wasm instruction consumption, not wall-clock time. Host limits
were not changed by this project.

## Identity and files

`manifest.json` is the IR's extracted catalog. SF2 compilation recomputes its
Selection Identity, verifies actual Sample WAV hashes, and includes the selected
IR documents, Sample hash, Zone indexes, Playback Engine version, ABI version,
Guest source hash, Rust version, target, and approximation settings in a
canonical build-identity input. The first 47 lowercase hex digits of that
SHA-256 are appended to `org.functone.sf2.` to fit Functone's 64-byte Plugin ID
limit. Plugin Version is `0.1.0`.

Selection Identity, Plugin Build Identity, `module_sha256`, and
`manifest_sha256` are distinct. `provenance.json` retains source SF2 and
selection identity, selected sound/Zone, Sample hash, compiler/target/toolchain,
conversion mode, and approximations. PM1 Install copies the recognized Plugin
Manifest and Module, not arbitrary additional files, so provenance can be kept
alongside source IR or the original compile output; it is not part of the
installed Bundle contract.

Build publishes a new Bundle directory by staging beside the destination and
renaming only after success. Existing output is never overwritten. It embeds
no timestamp or absolute source path. Determinism was checked by compiling the
same synthetic IR in separate output directories under the pinned local Rust
1.85.1 toolchain. Cross-toolchain and cross-host reproducibility is deferred to
SF3.

The Functone Plugin API and SDK source are vendored from Functone commit
`4a0ae4977f1273d38234276767c4f469456c5ac2` under MIT. This avoids an absolute
path or network dependency during Guest compilation. Updating the ABI source
requires a deliberate vendor refresh and Host compatibility review.
