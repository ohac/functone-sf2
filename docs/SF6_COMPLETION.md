# SF6 — Real SoundFont Compatibility and Listening Evaluation

Status: **In progress**.

SF6 completed a bounded evaluation with two real SoundFonts and recorded
significant production compatibility limits. It is not marked Complete:
several requested GM melodic selections cannot currently pass Compile Plan,
and listening coverage is incomplete for piano, EP and guitar.

## Inputs and rights

The evaluation used MuseScore General v0.2 (MIT; official distribution and
license notice) and an existing local TimGM6mb file (identified as GPL-2 by
the official MuseScore handbook). Source hashes, attribution notes, and
distribution caveats are in the [compatibility matrix](SF6_COMPATIBILITY_MATRIX.md).
All external SoundFont files and sample-bearing Bundles/WAVs stayed in `/tmp`
or the local Nix Store. No such artifact was added to this repository or
uploaded to a public binary cache.

## Work and findings

- Audited and corrected SF2 terminal generator table validation to accept the
  specification's terminal record index while retaining legacy one-past
  synthetic fixtures. A regression test rejects an index past the table.
- Fixed the Project template's Host Release default to one frame. The Host
  rejects an explicit zero release-frame count; the previous generated
  Project failed Validate. This is effectively no extra release at 48 kHz.
- Extracted the target 5 melodic Programs and 3 percussion notes from both
  SoundFonts. MuseScore's 8 selections referenced 190 distinct Samples and
  105,395,866 bytes of raw PCM. TimGM's selections referenced 38 Samples and
  280,528 bytes.
- Compiled and tested MuseScore snare and hi-hat, and a selected acoustic
  bass Zone; compiled and exercised TimGM bass, snare, hi-hat and ride.
- Generated TimGM deployment Catalog/PM5 Registry and Project starters for
  bass, snare, hi-hat and ride. Catalog verify succeeded. Functone Host
  Validate/Render, deterministic rerender, Node Output, Stem, and Exact Range
  were checked. Explicit Bundle and Registry renders matched; the 24,000-frame
  Exact Range PCM matched the prefix of Full Render PCM.
- Compared a MuseScore closed hi-hat with TiMidity++ 2.15.0 at matched Note,
  velocity, sample rate and gate. Results and caveats are in the listening
  guide.

## Compatibility and resource findings

See [SF6 Compatibility Matrix](SF6_COMPATIBILITY_MATRIX.md) for per-selection
zone/sample counts, failures, module sizes, output hashes and level/spectral
observations. Key blockers include:

- Piano, EP, Jazz Guitar and Fingered Bass selections rejected because
  resolved SF2 envelope timecents exceed the compiler's current `-12000..=5000`
  bound. Some selections also exceed the existing 32-Zone limit.
- MuseScore Ride's all-zone plan rejects its envelope release timecents.
- These were not silently clamped, and `--approximate` does not authorize
  changing envelope values.
- Unsupported Modulators remain outside the Guest's behavior. Host Fuel
  consumption is not exposed, so no Fuel-use value is reported.
- A MuseScore snare all-zone compile took 11.30 s and 136,172 KiB peak RSS
  including Guest build. MuseScore selection extraction took 31.025 s. These
  measurements are host-specific; the first is not an isolated render time.

## Verification

Completed in the pinned Nix development environment:

- `cargo test --locked` (22 unit, 5 integration tests)
- `cargo build --locked --release`
- Actual SoundFont `inspect`, `extract`, Compile Plan, Bundle compile,
  `plugin inspect`, `plugin test`, Catalog verify, Project Validate and Host
  render paths, including deterministic, Node, Stem and Exact Range checks
- TiMidity++ reference render and level-matched signal analysis

Before commit, run and record the final `cargo fmt --all --check`, strict
Clippy, Guest WASM Release build, `nix flake check`, package build and
`git diff --check` results. The generated audio and source SoundFonts are not
test fixtures committed to Git.

## Remaining work

SF6 is not complete because common melodic presets still fail current bounded
compilation, and the listening set lacks piano low/mid/high, EP chord, jazz
guitar chord and dedicated ride swing fixtures. Possible follow-up work should
separately evaluate safe timecents policy and Zone selection/resource policy;
it should not weaken existing limits merely to turn these cases green. Host
Fuel instrumentation would be needed for an actual Fuel consumption report.
