# SF4 Playback Engine v1

This document describes the `sf4-zone-engine-1` single-Zone path and the
separately identified `sf4-multizone-engine-1` path. Neither is a general SF2
synthesizer. The historical one-shot contract remains in
[ONE_SHOT_PLUGIN_V1.md](ONE_SHOT_PLUGIN_V1.md).

## Zone selection and shared storage

Without `--all-zones`, the existing single-Zone choice is retained. With
`--all-zones`, one Selection is required and all of its resolved IR Zones are
compiled in IR order. `--selection-index` remains required for multiple
Selections, and `--zone-index` conflicts with `--all-zones`.

Each Guest Zone descriptor stores a Sample-table reference, PCM byte offset,
PCM format/rate, Effective Start/End, Loop range, inclusive Key/Velocity
ranges, root/tuning, attenuation, and Volume Envelope values. A referenced
Sample's PCM storage is embedded once per Sample index; a Zone can use a
different effective subrange of the same storage. The compiler currently
limits a Selection to 32 Zone records, 32 physical Samples, 8 simultaneous
logical Layers, and 16 MiB of aggregate embedded PCM. A validated Stereo Pair
has two physical Samples and one logical Layer. The maximum Layer count is
computed over all 128 MIDI Keys and Velocities and rejected during planning if
it exceeds eight. Each input WAV is hash-checked before embedding. The SF3 Nix
Builder exposes this mode as `allZones = true` (default false) and includes
the choice in the Derivation inputs.

## Linked Stereo and explicit downmix

SF2 Sample Type and Sample Link are validated as a reciprocal Left/Right pair.
Self-links, missing or non-reciprocal links, unsupported linked types, and
rate/length/loop/root/pitch-correction mismatches are rejected. If both sides
have Zone records in the Selection, their Key/Velocity ranges, effective
ranges, loop settings, tuning, attenuation, and envelope must agree. Matching
left/right Zone records are coalesced in IR order, never added as separate
Layers. An unmatched or ambiguous companion Zone is rejected.

Downmix requires explicit `--downmix-stereo` (Nix:
`downmixStereo = true`). PCM16/24 values are sign-extended into Q4.28, added in
wide integer precision, divided by two with ties-to-even, then stored as Q4.28
PCM. The resulting mono Sample uses the Zone's playback settings. There is no
normalization, phase correction, crossfade, or automatic headroom change;
opposite-polarity channels cancel. Other mono Layers use the Multi-Zone
accumulator above. The option and conversion rule are included in Build
Identity and Provenance.

Plan output distinguishes physical Sample count, unique embedded storage,
Stereo Pair count, mono Sample count, and logical Layer count. Both source WAVs
are hash-checked; the downmixed PCM is embedded once. Existing limits remain
32 physical Samples and 16 MiB embedded PCM.

The Guest maps frequency to MIDI Key using equal-tempered A440 and
round-to-nearest, ties-to-even. ABI velocity is mapped to MIDI velocity with
`roundTiesToEven(velocity * 127)`. Zone Key and Velocity endpoints are
inclusive. Every matching Zone plays; no matching Zone produces silence.
Zone iteration follows the resolved IR order.

## Layer mix

The multi-Zone path linearly interpolates each matching PCM source, applies
that Zone's velocity, attenuation, and envelope gain, and rounds each weighted
contribution to a Q4.28-scaled Q32 subunit (Q4.60 accumulator). Contributions
are accumulated in deterministic Zone order using `i128`. The sum is divided
by `2^32` with ties-to-even and saturated to signed Q4.28 once at the final
output. It does not saturate each Zone to Q4.28 before adding. The legacy
single-Zone path retains its prior interpolation/quantization ordering.

## Playback features

- Mono PCM16 and PCM24, little-endian decoding, linear interpolation, Q4.28
  output.
- SF2 Sample Modes 0 (no loop), 1 (continuous loop), and 3 (loop until
  release), independently stored per Zone. Loop bounds are half-open and
  relative to the Zone's effective Sample range. Mode 3 uses ABI `gate_frames`
  as its release boundary, then proceeds from the release phase to Sample End.
- Volume Envelope delay, attack, hold, decay, sustain, and release generators.
  Timecents use `2^(timecents/1200)`; minimum sentinel `-12000` becomes zero.
  Sustain centibels use `10^(-cb/200)`. Stage curves are linear approximations.
  Guest release follows `gate_frames`. A Project may additionally apply its
  Host Note Envelope, so both layers of shaping must be considered.
- Per-Zone Root Key, Original Pitch, Pitch Correction, Coarse/Fine Tune, Scale
  Tuning, Initial Attenuation, and linear velocity gain.

All positioning is derived from the request's voice-relative start frame, so
Process Block boundaries do not reset loop or sample position. No automatic
Project tail is requested.

## Explicit limitations

Stereo output is not implemented. SF2 default Modulators and explicit
Modulator execution, Key
Number to Hold/Decay scaling (Generators 39/40), filters, modulation
envelope/LFO, sends, exclusive class/choke, and automatic tail extension are
not synthesized. Unsupported source data remains in IR and is reported by
the plan/provenance; `--approximate` is still required. This is not complete
SF2 playback compatibility.

The Guest/Host limits remain 32 MiB Module, 64 MiB Guest Memory, and 4096
Frames per Process call. The compiler retains the 16 MiB PCM bound. Multi-Zone
and single-Zone engine domains have distinct Plugin Build Identity.
