# SF6.1 — Envelope Compatibility and Zone Scalability

Status: **Implementation and verification complete; SF6 remains In progress**
pending broader user listening and remaining quality evaluation.

## Envelope rules

The SoundFont 2.04 generator table gives these absolute timecents ranges and
defaults:

| Generator | Range | Default | Special handling |
|---|---:|---:|---|
| `delayVolEnv` (33) | -12000..5000 | -12000 | `-32768` conventionally means no delay |
| `attackVolEnv` (34) | -12000..8000 | -12000 | `-32768` conventionally means instantaneous attack |
| `holdVolEnv` (35) | -12000..5000 | -12000 | `-32768` conventionally means no hold |
| `decayVolEnv` (36) | -12000..8000 | -12000 | no `-32768` sentinel |
| `sustainVolEnv` (37) | 0..1440 centibels | 0 | full level at zero |
| `releaseVolEnv` (38) | -12000..8000 | -12000 | no `-32768` sentinel |
| `keynumToVolEnvHold` (39) | -1200..1200 timecents/key | 0 | key 60 is unchanged |
| `keynumToVolEnvDecay` (40) | -1200..1200 timecents/key | 0 | key 60 is unchanged |

The table's “minimum useful” descriptions are not replacements for the
numeric minimum. `-12000` is a valid short stage. The multizone Engine 2
converts it to `2^(-10)` seconds (0.0009765625 s). Legacy Engine 1 retains its
prior zero-time mapping so its identity and existing PCM behavior remain
stable. `-32768` is accepted only for 33/34/35 and becomes zero time. Other
out-of-range values fail; `--approximate` does not clamp them.

For Hold/Decay key scaling, `adjusted_timecents = base_timecents + (60 - key) *
keynum_scale`, then `seconds = 2^(adjusted_timecents/1200)`. Thus +100 halves
the stage time per octave upward. The Guest computes envelope level from
voice-relative frames; it allocates no memory proportional to a stage's
duration. The conversion uses f64 exponential math and finite checks, not an
integer Frame-count allocation. The Guest uses linear stage approximations,
not the complete SF2 envelope curve, and `gate_frames` remains the release
boundary.

The specification reference is the [SoundFont 2.04 Technical Specification,
§8.1.3 and generator descriptions](https://musescore.org/sites/musescore.org/files/2023-01/sfspec24.pdf#page=38).

## Zone policy and runtime

- Maximum total Zone descriptors: **512**.
- Maximum physical Samples: **256**.
- Maximum simultaneous logical layers: **8** (unchanged).
- Embedded PCM: **16 MiB** (unchanged).
- Module: **32 MiB** and Guest Memory: **64 MiB** (unchanged).
- Process block: **4096 frames** (unchanged).

Planning enumerates all 128 x 128 Key/Velocity cells and counts logical
layers after Stereo Pair coalescing. Nine overlapping layers fail, while 512
disjoint Zones pass. On Create, the Guest scans descriptors once, stores the
matching indexes in eight fixed active-layer slots, then processes only these
active indexes per frame. This changes the per-frame Zone selection cost from
total-Zone-dependent to active-layer-dependent. Module tests exercise inclusive
Key/Velocity splits, no match, 8/9 overlap, and a 512-Zone layout. A 512-Zone
synthetic Module measured 80,826 bytes; its descriptor estimate was 65,536
bytes and estimated Guest Memory 327,686 bytes. The Functone Host successfully
ran the 512-Zone Plugin Test with a single active layer.

## Real SoundFonts

Source hashes and license evidence are retained in the
[SF6 compatibility matrix](SF6_COMPATIBILITY_MATRIX.md). MuseScore General
v0.2 and local TimGM6mb were re-evaluated against the new ranges and total
Zone policy. All previously blocked timecents values listed in that matrix
now fall within the appropriate generator range. Piano Program 0 in MuseScore
still exceeds the unchanged embedded PCM cap at 100,374,740 bytes and is
rejected; no Samples were thinned. The other 15 requested selections were
compiled and passed Host Plugin Test. Eight TimGM Projects covering piano,
electric piano, jazz guitar, both bass types, and Ride passed Validate,
Render, deterministic repeat, and Exact Range PCM-prefix comparison.

The new local listening and Project artifacts are under
`/tmp/sf6.1-listening/`; the prior `/tmp/sf6-listening/` directory was left
untouched. The MuseScore Electric Piano Project additionally passed Node
Output and Stem Render. Full/Node/Stem PCM matched. WAV and Module hashes are
recorded in the matrix and listening guide.

## Verification and remaining work

The new unit fixture includes the formerly observed high values 5168, 5186,
5573, 5784, 5830, 6001, 6386, 6590, 6938, and 7095. A 512-Zone disjoint
fixture plans and compiles; its Module is Host-tested. Existing eight-layer
acceptance and nine-layer rejection are covered. Existing Envelope/Loop,
Stereo Downmix, PCM, and Host tests remain in the workspace.

Host Fuel use is not exposed by the Host and is not estimated. Actual peak
Guest RSS is not measurable through this integration path; the stated Guest
Memory figure is a compiler preflight estimate. Full Modulator, filter, and
envelope-curve compatibility remains outside scope. SF6 stays In progress
until the remaining user listening and quality evaluation is completed.
