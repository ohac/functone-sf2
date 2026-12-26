# SF4 Playback Engine v1

This document describes the legacy `sf4-zone-engine-1` single-Zone path and
the separately identified `sf4-multizone-engine-2` path. Neither is a general
SF2 synthesizer. The historical one-shot contract remains in
[ONE_SHOT_PLUGIN_V1.md](ONE_SHOT_PLUGIN_V1.md).

## Zone selection, storage, and limits

Without `--all-zones`, the existing single-Zone choice and Engine 1 output
contract are retained. With `--all-zones`, one Selection is required and all
its resolved IR Zones are compiled in IR order. `--selection-index` remains
required for multiple Selections, and `--zone-index` conflicts with
`--all-zones`.

Engine 2 keeps PCM Sample storage separate from Zone descriptors. A Sample is
embedded once per source Sample index. Each Zone stores a reference plus its
effective Sample/Loop range, inclusive Key/Velocity ranges, tuning, gain,
and Volume Envelope settings. Multiple Zones can use different ranges of the
same Sample. A validated Stereo Pair has two physical Samples and one logical
Layer; its left/right storage is not counted as two simultaneously sounding
layers.

Limits are 512 Zone descriptors per Selection, 256 physical Samples, eight
simultaneous logical Layers, 16 MiB of embedded PCM, a 32 MiB Module, and 64
MiB Guest Memory. Planning checks every MIDI Key/Velocity cell and rejects
only if more than eight logical layers overlap. Many disjoint Zones do not
fail the active-layer check. Guest memory is estimated as embedded PCM plus
128 bytes per Zone descriptor and a 256 KiB allowance; the estimate must fit
64 MiB. It is a preflight estimate, not a measured peak allocation.

The Guest scans descriptors once during `functone_create`, records up to
eight matching Zone indexes in fixed active-layer slots, and processes only
those active indexes for each output frame. It does not rescan all Zone
descriptors in the per-frame loop. The maximum total Zone count bounds the
Create-time scan and descriptor table. The SF3 Nix Builder exposes this mode
as `allZones = true` (default false) and includes it in derivation inputs.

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
accumulator. The option and conversion rule are included in Build Identity
and Provenance.

## Selection and Layer mix

The Guest maps frequency to MIDI Key using equal-tempered A440 and
round-to-nearest, ties-to-even. ABI velocity maps to MIDI velocity with
`roundTiesToEven(velocity * 127)`. Zone Key and Velocity endpoints are
inclusive. Engine 2 selects all matching Zones at Create time; no matching
Zone produces silence. Descriptor order follows resolved IR order.

For each active Zone, the Guest linearly interpolates its Sample, applies
that Zone's velocity, attenuation, pitch, loop, and envelope gain, and rounds
the weighted Q4.28 signal to a Q4.60-scaled integer contribution. Contributions
are added in fixed Zone order using `i128`. The sum is divided by `2^32` with
ties-to-even and saturated to signed Q4.28 once at the final output. It does
not saturate each Zone to Q4.28 before adding. Engine 1 retains its prior
single-Zone interpolation and quantization ordering.

## Playback and Envelope contract

- Mono PCM16/24, little-endian decoding, linear interpolation, Q4.28 output.
- SF2 Sample Modes 0 (no loop), 1 (continuous loop), and 3 (loop until
  release), independently stored per Zone. Loop bounds are half-open and
  relative to the Zone effective Sample range. Mode 3 uses ABI `gate_frames`
  as its release boundary, then proceeds from the release phase to Sample End.
- Volume Envelope generators 33-38. The SF2 2.04 table specifies delay (33)
  and hold (35) in `-12000..=5000` timecents, attack (34), decay (36), and
  release (38) in `-12000..=8000`; defaults are -12000. The specification
  conventionally treats signed minimum `-32768` as no delay, instantaneous
  attack, or no hold for 33, 34, and 35 only. Decay and release do not use
  that special value. Out-of-range values are rejected rather than clamped.
- Engine 2 converts timecents with `2^(timecents/1200)`, including -12000
  (0.0009765625 seconds). Engine 1 preserves historical behavior and maps
  -12000 to zero. No duration-sized audio buffer is allocated: stage level is
  evaluated from voice-relative frame time. Time-to-frame behavior therefore
  has no integer frame-count conversion or duration-based allocation.
- Key Number to Volume Envelope Hold/Decay (39/40) are supported by Engine 2
  with `-1200..=1200` timecents/key and default 0. Stage time is adjusted as
  `base + (60 - played_key) * scale` before exponential conversion. Thus +100
  halves the time per octave upward. The key is the rounded MIDI Key derived
  from Host Frequency.
- Sustain accepts `0..=1440` centibels and uses `10^(-cb/200)`. Envelope
  curves remain linear-stage approximations, not the full SF2 envelope shape.
  Guest release follows `gate_frames`. Host Note Envelope can add another
  shaping envelope, so the Project author must consider both stages.

Per-Zone Root Key, Original Pitch, Pitch Correction, Coarse/Fine Tune, Scale
Tuning, Initial Attenuation, and linear velocity gain are applied. Unsupported
source data remains in IR and is reported by Plan/Provenance; explicit
`--approximate` is required for the supported one-shot approximation.

## Explicit limitations

Stereo output, SF2 default and explicit Modulator execution, filters,
modulation envelope/LFO, sends, exclusive class/choke, and automatic tail
extension are not synthesized. Loop crossfade is not introduced. The Host ABI
does not expose a separate Note-Off event; `gate_frames` remains the Guest's
release boundary. This is not complete SF2 playback compatibility.
