# SF1 Completion

## Scope and result

SF1 adds a native-only CLI for bounded SF2 inspection, Preset listing and deterministic
Program/Percussion extraction. It does not synthesize audio, emit WASM, change Functone,
or claim full SF2 playback compatibility.

Commands:

    functone-sf2 inspect bank.sf2 --json
    functone-sf2 list bank.sf2 --programs --melodic-bank 0
    functone-sf2 list bank.sf2 --drums --drum-bank 128 --drum-preset 0 --json
    functone-sf2 extract bank.sf2 --programs 0,26,33 --drums 51,53,59 --output ./sf2-ir

Program and Note selections are 0..=127, sorted and deduplicated. Default melodic
Bank is 0; percussion Bank and Preset are 128 and 0. These are conventions, not
assumptions that every SoundFont contains those Presets. Extraction requires a new
output directory and stages output before publishing it.

## Parser choice and safety boundary

The project uses soundfont 0.1.0, MIT, a small pure-Rust low-level SF2 reader from
the OxiSynth repository. The published crate uses edition 2018 and declares no
rust-version; this project itself is pinned to Rust 1.85.1 and builds against it.
The crate has no normal dependencies. It exposes raw INFO, sample pool, Hydra records,
Generator and Modulator structures. It is marked WIP upstream; the published version
and repository alone do not establish a maintenance guarantee.

Review of the pinned source found assertions in structural readers, unchecked unwraps
in the higher-level SoundFont2 convenience API, and an unsafe enum transmute for
Generator IDs. SF1 does not call the higher-level API. Before calling the raw reader,
it validates RIFF/list boundaries, exact chunk ordering, required chunks, record
widths, and configured file/record limits. Unknown Generator IDs are represented as
SfEnum::Unknown and retained. The dependency's enum conversion is its identified
unsafe boundary; the conversion accepts IDs 0 through 60, the defined contiguous
Generator discriminants. Our production code has no unsafe blocks.

The parser's sample-data reader does not combine sm24. SF1 performs bounded seek
reads from smpl and sm24 itself. It refuses mismatched sm24 length rather than
silently losing low bits. SF3/Vorbis and ROM-backed sample references are rejected.

## IR and resolution

See IR_V1.md. Preset and Instrument global/local Generator lists are retained
separately. Key and Velocity ranges are intersected; Sample address offsets use the
SF2 Sample Generator override rules. Index/reference, range, substitution, sample,
value, reserved and unknown operator classes are distinguished. Preset-illegal
Sample/Substitution generators and malformed references are rejected. The IR keeps
other raw Generator amounts and their per-operator resolution rule so SF2 can
evaluate defaults and final signal parameters. Modulator records are retained raw
and not evaluated. Effective ranges beyond the Sample Header are rejected rather
than truncated. No synthesis execution is claimed.

GM bitmap bytes use bit n%8 in byte n/8, formatted as 32 lowercase hex characters.
Selection identity includes source file hash, both bitmaps, banks/preset, extraction
profile version and PCM encoding. Candidate Plugin ID uses the first 47 hex
characters after org.functone.sf2. to stay within the host's 64-byte ID limit. Full
SHA-256 remains in the IR and must be compared if an ID collision is encountered.

## Resource limits

| Input/resource | Limit |
|---|---:|
| SF2 file | 1 GiB |
| Combined pdta records | 128 MiB |
| Presets / Instruments / Samples | 65,535 each (plus terminal record) |
| individual Hydra table where not separately capped | 2,000,000 records |
| source sample rate | 400–384,000 Hz |
| source smpl pool | 256 million 16-bit points |
| selected extracted PCM payload | 512 MiB |

Input PCM is seek-read only for selected Samples; the complete sample pool is not
duplicated in memory. Each output Sample is written as a new WAV in a staging
directory and synced before publication. The output root must not already exist.
An external process racing creation of that root is checked before rename, though
portable Rust does not provide a cross-platform atomic rename-no-replace primitive.

## Fixtures and verification

The test suite synthesizes its own tiny SF2 byte fixtures in tests/cli.rs; no
third-party SoundFont or waveform is checked in. Fixtures cover melodic and GM
percussion Presets, two percussion key zones sharing an Instrument/Sample, global and
local ranges, tuning Generator retention, loop metadata, PCM16 and exact PCM24 sm24
conversion, deterministic extraction in different directories, and malformed RIFF
length/selection rejection. Bitmap boundary bits 0, 7, 8, 63, 64 and 127 are tested.

On NixOS x86_64-linux, cargo test passed (1 unit test and 5 CLI integration tests),
cargo fmt --all --check, strict Clippy with -D warnings, and the native Release build
passed. nix flake check and nix build .#functone-sf2 --no-link passed, and nix run
.#functone-sf2 -- --help launched the built CLI. git diff --cached --check passed.
Nix reported aarch64-linux as incompatible with the current host and omitted it from
flake checking; aarch64 was not built. Workspace-wide WASM/WASI builds do not apply
to this native-only compiler.

No licensed real-world SoundFont was available for this run, so real-bank compatibility
was not measured. Tests establish implemented structural contracts, not every
producer-specific SF2 extension.

## Functone compatibility research

Functone ABI v1 has a 64-byte ASCII Plugin ID limit, fixed records, mono/planar
Q4.28 blocks, 4096-frame maximum blocks, and Host limits including 64 MiB Guest
Memory, 32 MiB module size and 10,000,000 Fuel per call. ABI v1 has no external file
import or automatic Tail request. SF2 must choose an embedded sample strategy that
respects module and memory limits.

The current PM5 lib.mkPluginRegistry reads Bundle metadata while evaluating. A
plugin-generating Nix derivation as direct registry input may need IFD; avoiding or
documenting that is an SF3 design item. The Functone repository and helper were not
modified.

## Remaining limits and next milestone

SF1 does not execute modulators or implement a flattened full Generator inheritance
model. Raw per-layer data is retained for SF2. Linked/stereo relationships are
recorded, but WAV files are emitted as separate mono Samples. No real SoundFont was
used. SF2 should build on this IR for one-shot WASM Plugin generation and verify
generated Bundle limits against the actual Host.
