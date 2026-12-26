# SF4 Completion Record

SF4 is Complete on the verified `x86_64-linux` NixOS development host. SF1,
SF2, and SF3 remain Complete; SF5 remains Planned. This milestone extends the
bounded one-shot compiler; it does not claim complete SF2 playback.

## Multi-Zone and Sample storage

- `--all-zones` compiles all resolved Zones in one Selection. It conflicts
  with `--zone-index`; a multi-Selection IR still requires explicit
  `--selection-index`.
- Guest Zone descriptors reference shared Sample storage and independently
  carry effective range, loop mode/range, inclusive Key/Velocity ranges,
  root/tuning, attenuation, and Volume Envelope values.
- Frequency maps to the nearest equal-tempered MIDI Key with ties-to-even;
  ABI velocity maps with `roundTiesToEven(velocity * 127)`. Every matching
  Zone contributes in stable IR order; zero matches emit silence.
- Limits remain 32 Zone records, 32 physical Samples, eight simultaneous
  logical Layers, 16 MiB embedded PCM, 32 MiB Module, 64 MiB Guest Memory,
  and 4096 Frames per ABI Process call.

## Linked Stereo

`--downmix-stereo` explicitly enables validation and downmix. A Pair must be
reciprocal Left/Right, have valid linked indices, and agree in sample rate,
source length, loop metadata, root key, and pitch correction. When both Pair
sides are represented as Zone records, the compiler also requires equal
Key/Velocity ranges, effective ranges, loop settings, tuning, attenuation,
and envelope. Matched side records become one logical Layer. Unmatched,
ambiguous, or mismatched Pair Zones fail closed. Without the flag, linked
Stereo Samples are rejected.

PCM16/24 is converted to Q4.28 without normalization. The Pair rule is
`(Left + Right) / 2`, using wide integer arithmetic and ties-to-even rounding.
The result is embedded once as Q4.28 PCM and then enters the deterministic
Multi-Zone Layer mixer. Phase-opposed channels cancel. No phase correction,
crossfade, or automatic gain compensation is performed. Build Identity and
Provenance include the option and method.

## Host and Nix validation

The Functone Host release binary at the referenced baseline was used. The
synthetic Stereo Pair checks rendered identical channels to the mono reference,
opposite phase to silence, and one silent side to the expected half-amplitude
reference. A separate two-Zone Host case changed Loop Mode/range and Volume
Envelope/tuning/attenuation on one Layer, confirmed deterministic repeated
rendering, and confirmed those Zone settings changed the output. Existing
Multi-Zone Project tests cover Validate, Render/re-render, Exact Range, Node
Output, and Stem consistency.

The synthetic SF2 Builder fixture includes a Stereo Pair plus a distinct mono
Zone. Its Plan reports two physical Stereo Samples plus one mono Sample, one
Pair, two logical Layers, two embedded storage blocks, and 96 embedded bytes.
The Nix Builder creates its Bundle using `allZones = true` and
`downmixStereo = true`, then the Registry Builder emits PM5 Registry v1.
`nix flake check` passed and the final Host smoke used the generated Registry
and Bundle. A Project render resolved through the Registry and through an
explicit `--plugin-bundle` had identical SHA-256; Node Output and Stem matched
the same render. Exact Range `[0,16)` matched the corresponding Full Render
PCM. Functone `functone` and `functone-tiny` package builds passed; tiny could
list the Registry entry but rejected Project execution because its Plugin
feature is disabled.

The pair-only fixture Module was 18,886 bytes. The mixed multi-zone fixture
Module was 19,036 bytes and contains 96 bytes of embedded PCM. Its Guest has
the existing 128 KiB static byte store and the Host ceiling remains 64 MiB. The
Host does not expose consumed Fuel, so no Fuel count is claimed. Nix omitted
`aarch64-linux` as incompatible with the current host; that platform remains
unverified.

## Numeric and reproducibility contract

Each Layer is interpolated and weighted into Q4.28-scaled Q32 subunits. Layers
are accumulated in IR order using `i128`; the total is rounded ties-to-even and
saturated once at final Q4.28 output. Pair downmix itself uses signed PCM16/24
to Q4.28 conversion and a ties-to-even integer average. A dedicated PCM24 unit
test covers signed extrema and tie cases. Existing SF1–SF3 tests passed, and
the Nix fixture checks deterministic Module/Manifest/Provenance output and
option-sensitive Plugin identities.

## Known limits

The ABI remains mono and does not expose arbitrary Note-Off events. Loop Until
Release follows `gate_frames`; the Host controls total output extent and the
Plugin cannot extend Project tails. SF2 default/explicit Modulators, Key Number
to Hold/Decay scaling, filters, modulation envelopes/LFO, sends, Exclusive
Class/choke, and automatic tail extension are not synthesized. The source IR
and Provenance retain/report unsupported features, and `--approximate` remains
an explicit requirement. No licensed real SoundFont was available for testing;
all new stereo tests use self-generated synthetic PCM. No external sound data
was added to the repository.

SF5 remains the next planned milestone and was not started here.
