# SF4 Completion Record — In Progress

SF4 is not complete. This commit adds a partial single-Zone playback engine
extension while preserving SF1 IR v1 and the ABI v1 contract. SF1, SF2, and SF3
remain Complete; SF5 remains Planned.

## Implemented in this increment

- New build identity domain `sf4-zone-engine-1`, separating new Module/Plugin
  identities from the prior `oneshot-1` engine.
- SF2 Sample Modes 0, 1, and 3 for a single selected mono Zone. Loop Until
  Release uses ABI `gate_frames`; the guest leaves its loop at that frame and
  proceeds to the Sample end.
- Basic Volume Envelope generators 33–38. Timecents convert to seconds,
  sustain centibels convert to gain, and stage curves use linear ramps.
- Inclusive key and velocity range checks, Q4.28 quantization, deterministic
  voice-relative positioning, and loop-aware interpolation.
- Compile plan reports the selected/available Zone counts, generator support,
  loop mode, PCM/module/memory/block limits, and one-layer limit.
- `--all-zones` and `--downmix-stereo` are recognized but fail explicitly;
  they do not silently approximate unsupported layouts.

The legacy no-loop, no-envelope single-Zone path retains its prior sample
conversion and gain ordering. Engine and Plugin Build Identity changes are
intentional and ensure new behavior cannot reuse the old Plugin identity.

## Not implemented; SF4 remains incomplete

- Multi-Zone all-zone compilation and actual Key/Velocity switching across
  Zones.
- Simultaneous layers, wide intermediate accumulation, and one-time final
  quantization for multiple Zones.
- Shared Sample storage across Zones and Zone-specific effective ranges.
- Stereo linked-pair validation and explicit downmix.
- Key Number to Hold/Decay scaling (Generators 39/40).
- Full SF2 generator/modulator behavior, filter, modulation envelope/LFO,
  exclusive class/choke, and automatic tail extension.
- Complete synthetic SF2 matrix for PCM16/24, multiple ranges/layers, loop
  edge cases, and linked pairs.
- SF3 Nix builder option integration for all-zone or downmix selection.

## Verification performed for this increment

On the current NixOS x86_64-linux environment:

- Workspace `cargo test --locked`: 11 unit tests and 5 CLI tests passed,
  including the Host loop Project test when `SF2_FUNCTONE_BIN` is set.
- Guest native unit tests: 3 tests cover continuous-loop wrap, Loop Until
  Release boundary math, and Volume Envelope stages.
- Native release build, strict Clippy, formatting, and
  `wasm32-unknown-unknown` Guest release build passed.
- Functone Release Host loop fixture: Validate, deterministic Full Render,
  Exact Range PCM match, Node Output hash, and Stem hash passed. The fixture
  covers continuous loop, Loop Until Release, and a Guest envelope under the
  Host voice envelope.
- `nix flake check` and `nix build .#functone-sf2 --no-link` passed after the
  source changes. This reran the SF3 synthetic Builder, Registry generation,
  and build reproducibility derivations. aarch64-linux was omitted as
  incompatible with the available x86_64 host.

An actual Host Project test now compiles synthetic looped Zones and runs
`project validate` and `project render` through the Functone Release Host. It
checks repeated-render hashes, Exact Range PCM equality, continuous-loop
wrap, Loop Until Release reaching Sample End, and a Guest Volume Envelope
attack under the Host's own voice envelope. This confirms that the current
Host path supplies the expected `gate_frames` boundary for this fixture. The
Guest and Host envelopes are both active in the enveloped case, so their
combined shaping is observable; it is not an SF2 envelope compatibility
claim. Node Output and Stem match the loop fixture's Full Render. The full
PM5 runtime matrix (Tiny management, conflict, and removal cases) was not
rerun. Locally installed TimGM
SoundFont files were found in unrelated Python virtual environments, but their
license and redistribution terms were not verified, so they were not used. No
external audio data was downloaded.

## Resource and compatibility notes

Host limits are unchanged: ABI v1, 4096-frame Process blocks, 64 MiB Guest
Memory, and 32 MiB Module. Compiler PCM bound remains 16 MiB. This partial
increment embeds one selected Zone and one effective PCM range. It does not yet
measure worst-case multi-Zone Fuel or Memory because multi-Zone execution is
not implemented.

The SF3 Nix Builder API remains unchanged. Existing `allZones` and
`downmixStereo` builder options are not exposed because the compiler rejects
those modes. PM5 Registry behavior and Functone source were not changed.

## Next required work before SF4 can be Complete

Implement and test full-selection Zone descriptors, shared PCM storage,
inclusive Key/Velocity selection, deterministic multi-layer wide accumulation,
and stereo-pair downmix; expand the synthetic SF2 fixture matrix, then rerun
SF3 builder, Registry, reproducibility, and Full/Tiny integration checks. Real
SoundFont validation remains conditional on a locally available,
license-compatible input.
