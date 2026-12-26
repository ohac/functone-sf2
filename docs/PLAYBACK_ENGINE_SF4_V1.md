# SF4 Playback Engine v1 (partial)

This document describes the `sf4-zone-engine-1` guest path currently present in
the compiler. It is not a general SF2 synthesizer and does not supersede the
historical contract in [ONE_SHOT_PLUGIN_V1.md](ONE_SHOT_PLUGIN_V1.md).

## Supported behavior

- One explicitly selected IR sound and one explicitly selected Zone.
- Mono PCM16 or PCM24, with linear interpolation and Q4.28 output.
- Inclusive MIDI key and velocity ranges. ABI velocity is mapped to MIDI by
  `roundTiesToEven(velocity * 127)`.
- Sample Modes 0 (no loop), 1 (continuous loop), and 3 (loop until release).
  Loop bounds are the IR v1 effective-range-relative, half-open interval.
  Mode 3 uses ABI `gate_frames` as the release boundary. At that boundary the
  guest leaves the loop at the phase reached at the gate and continues toward
  Sample End. Mode 1 continues looping after the gate.
- The Volume Envelope delay, attack, hold, decay, sustain, and release
  generators. Timecents convert with `2^(timecents/1200)`; values at the SF2
  minimum sentinel `-12000` are treated as zero. Sustain centibels convert to
  linear gain with `10^(-cb/200)`. Stage curves are linear approximations.
  The guest derives release from ABI `gate_frames`; a Project may also apply
  its Host-side Note Envelope, so authors should avoid accidental double
  shaping.
- Root Key, Original Pitch, Pitch Correction, Coarse/Fine Tune, Scale Tuning,
  Initial Attenuation, and linear velocity gain from the SF2 v1 converter.

Each frame is derived from voice-relative frame position, so loop phase does
not depend on Process block boundaries. Interpolation wraps at an active loop
end and clamps at Sample End. No automatic Project tail is requested.

## Explicit limitations

`--all-zones` and `--downmix-stereo` are currently rejected. A single Zone is
required, so there is no Layer mix, Sample deduplication across Zones, Key/Velocity
switching between Zones, or stereo-pair downmix. Stereo and linked Samples
remain rejected. Key Number to Hold/Decay scaling (Generators 39/40), filters,
modulation envelope/LFO, the full Modulator matrix, sends, exclusive class,
choke, and automatic tail extension are not synthesized. The IR retains source
generator and modulator data; `--plan --json` lists supported and unsupported
operators and loop/resource information.

`--approximate` remains required. `--ignore-loop --approximate` explicitly
turns a selected loop off. The compiler does not claim complete SF2 playback
compatibility. Host limits remain 32 MiB Module, 64 MiB Guest Memory, and 4096
Frames per Process call. The compiler retains the 16 MiB embedded PCM bound.
