# SF4 Completion Record — In Progress

SF4 implements Multi-Zone selection, shared Sample storage, deterministic Layer
mixing, and the SF3 Nix Builder's `allZones` option. SF4 remains In progress
because linked Stereo Sample validation and `--downmix-stereo` are not
implemented. SF1–SF3 remain Complete and SF5 remains Planned.

## Production implementation

- `compile --all-zones` compiles every resolved Zone in the selected IR
  Selection. It conflicts with `--zone-index`; multiple Selections still need
  an explicit `--selection-index`. The existing single-Zone path remains.
- The Guest stores each referenced mono Sample payload once and emits ordered
  Zone descriptors with independent effective range, loop range, key/velocity
  range, tuning, attenuation, and Volume Envelope. It verifies a Sample's
  identity and PCM metadata when Zones share its storage.
- Runtime matching uses nearest, ties-to-even MIDI Key recovered from the
  Host frequency and `roundTiesToEven(velocity * 127)`. Both range endpoints
  are inclusive. All matching Zones are summed; zero matches produce silence.
- The separate `sf4-multizone-engine-1` identity domain prevents collisions
  with the legacy single-Zone engine. PCM16/24 and existing SF2 loop modes
  0/1/3 are supported per Zone; Mode 3 uses the existing ABI `gate_frames`
  contract. Envelope stages remain linear approximations.
- Layer contributions are decoded/interpolated in Q4.28 units, multiplied by
  finite per-Zone linear gains, and rounded ties-to-even into Q4.28-scaled
  Q32 subunits. `i128` accumulates in IR Zone order; only the final sum is
  rounded ties-to-even to Q4.28 and saturated. No individual Layer is first
  saturated to Q4.28. The single-Zone Legacy path keeps its prior arithmetic.
- Limits are 32 Zones, 32 unique Samples, 8 maximum simultaneous Layers, and
  16 MiB embedded PCM. Plan rejects a Selection whose range overlap exceeds
  the Layer bound. This Layer limit is a conservative Guest Fuel bound; the
  Host does not expose consumed Fuel for reporting.
- `mkSoundFontPlugin` accepts `allZones` (default false) and forwards the
  explicit CLI flag. Its derivation identity changes with the option. Nix
  fixture checks build a three-Zone bundle, verify its plan (3 Zones, one
  Sample, two peak Layers, 32 PCM bytes), and generate a PM5 Registry v1.
  No IFD or Functone repository change was introduced.

## Host verification

The synthetic Host integration test uses a real generated ABI v1 WASM Bundle
with the Functone Release Host. It checks Plan and compilation, duplicate
Zones producing a two-Layer result, shared-Sample byte count, inclusive Key
and Velocity selection across non-overlap and gap cases, and differing
effective ranges. Through Project Validate/Render it also checks repeat WAV
hash, Exact Range against the corresponding full output, Node Output, and Stem
output. The older loop/envelope Host integration test remains enabled and
passed. Nix `allZones` and Registry fixture derivations passed.

The synthetic shared-Sample fixture embeds 6 bytes once for two referencing
Zones instead of 12 bytes if duplicated. The Nix three-Zone fixture embeds 32
bytes once instead of 96 bytes for three independent copies. These counts are
fixture PCM payload sizes, not total WASM Module sizes.

## Not implemented; SF4 remains In progress

- `--downmix-stereo` is deliberately rejected. Stereo/linked Sample Pair
  validation, identity, and explicit `(Left + Right) / 2` downmix remain.
- Key Number to Hold/Decay scaling (Generators 39/40), full SF2 Modulator
  behavior, filters, modulation envelope/LFO, sends, Exclusive Class/choke,
  and automatic tail extension remain unsupported. `--approximate` stays an
  explicit opt-in and unsupported source features are reported.
- Loop Until Release is bounded by ABI `gate_frames`; it is not a general
  Note-Off event stream. Host and Guest envelopes can both shape the signal.
- Zone descriptors carry independent Loop, Envelope, tuning, and gain state,
  but a dedicated Host fixture with simultaneously matching Zones that use
  different Loop/Envelope settings remains outstanding. The existing loop and
  envelope Host fixture is single-Zone.
- No licensed real SoundFont was used. Local files found in unrelated Python
  virtual environments did not have verified terms; no external audio was
  downloaded.

## Verification

On NixOS x86_64-linux:

- `cargo fmt --all --check`: passed for the root crate. Guest formatting is
  checked separately with its own manifest.
- `cargo test --locked`: 11 unit tests and 5 CLI tests passed, including
  synthetic multizone and existing loop/envelope Host paths when
  `SF2_FUNCTONE_BIN` is set.
- Guest native tests: 6 passed, covering inclusive Key/Velocity matching,
  MIDI Key boundaries, loop/release behavior, envelope stages, and wide Layer
  sum cancellation/ties/saturation.
- strict Clippy passed for the root compiler and the Guest target.
- Native Release and `wasm32-unknown-unknown` Guest Release builds passed.
- `nix flake check` passed, including SF3 compiler/reproducibility/Registry
  checks and the SF4 multizone Builder/Registry checks. Nix reported
  `aarch64-linux` omitted as incompatible with this x86_64 host.
- The Host integration test also rendered 4096 frames with the maximum
  supported eight overlapping Layers. A nine-Layer plan was rejected before
  Guest Build. This verifies acceptance/rejection at the policy boundary, not
  a direct Fuel consumption measurement.
- The final Nix-built three-Zone fixture was accepted by the Functone Host;
  `plugin inspect` and a 4096-frame `plugin test` passed. Its WASM Module was
  18,792 bytes and had SHA-256
  `d9509574cb42da42b0e3fabfa30e64cef7cf758014ffd6a4b477bf562bca5b62`. The
  Guest's explicitly allocated byte store is 128 KiB; the Host's unchanged
  linear-memory ceiling is 64 MiB. This is not a peak RSS measurement.
- Existing SF1–SF3 test suite remains green. Functone production code was not
  changed.

The Host does not expose per-call Fuel consumption, so no measured Fuel count
is claimed. Module/Guest caps remain 32 MiB / 64 MiB, Process ABI remains at
most 4096 frames (the Host may dispatch smaller blocks), and the compiler's
embedded PCM cap remains 16 MiB. Nix Store build outputs and generated plugin
Bundles are not committed.

## Remaining work before SF4 can be Complete

Implement and test validated linked-Stereo pairing and explicit downmix,
including Sample Rate, frame/range/loop/tuning matching and phase-cancellation
cases. Add the `downmixStereo` Nix option only with that working compiler path,
then rerun deterministic Build and Host/Registry integration checks. Until
then, the CLI's explicit refusal and the absent Nix option are intentional.
