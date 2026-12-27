# Pitch Correction Compatibility Review

## Change

This fix uses a Muse-authored patch supplied for this task. Its source commit
was `f667956bbdddeb18280960f0001273c2829989f7`; that object was not present in
the local clone, so the attached patch was checked against current `main` and
applied without cherry-picking or changing Git history.

SF2 Sample Header `chPitchCorrection` is a signed cents adjustment to apply
to the sample during playback. It is added with its sign alongside the
`coarseTune` and `fineTune` generators:

```text
resolved_tuning_cents = 100 * coarseTune + fineTune + chPitchCorrection
```

The compiler had subtracted `chPitchCorrection`. This reverses the requested
adjustment and creates a two-times correction error for samples whose recorded
pitch error is represented by that field. The calculation is now isolated in
`resolved_tuning_cents()`. The Guest still applies the resolved cents to its
Q32.32 sample-rate/pitch step. Root Key, overridingRootKey, Scale Tuning and
sample/output-rate conversion are unchanged.

The single-Zone and multi-Zone Build Identity engine labels were advanced to
`sf4-zone-engine-2` and `sf4-multizone-engine-3`. This deliberately gives
recompiled bundles new Plugin IDs. Plugin Version remains the crate version
`0.1.0`; no ABI, IR or Project Format changed. A zero correction still resolves
to zero cents and produces the same Guest constants and PCM behavior.

## Synthetic verification

The Muse patch's four signed/coarse/fine arithmetic cases are retained. A
synthetic PCM16 A4 sine is compiled into a real ABI v1 WASM Bundle and rendered
by Functone Host `plugin test`. The source sine is pre-offset by the inverse
requested tuning; the resulting output should be A4. The observed values were:

| `chPitchCorrection` | coarseTune | fineTune | Resolved offset | Host output | Error from A4 |
|---:|---:|---:|---:|---:|---:|
| 0 | 0 | 0 | 0 cents | 439.314 Hz | −2.70 cents |
| +49 | 0 | 0 | +49 cents | 439.588 Hz | −1.62 cents |
| −47 | 0 | 0 | −47 cents | 439.314 Hz | −2.70 cents |
| +33 | +1 | −15 | +118 cents | 439.246 Hz | −2.97 cents |

The small residual is from the generated PCM16 sine and crossing measurement.
The test also checks Root Key override, Original Pitch fallback, Scale Tuning,
sample-rate conversion, and ties-to-even Q32.32 step construction in Guest
unit tests. SF2 extraction integration tests preserve Header values 0, +49,
and −47 in both IR records.

## TimGM6mb check

The local file was `/home/ohashi/work/mrt2/venv.old/lib/python3.11/site-packages/pretty_midi/TimGM6mb.sf2`, SHA-256
`82475b91a76de15cb28a104707d3247ba932e228bada3f47bba63c6b31aaf7a1`.
No SoundFont, extracted PCM, Bundle or WAV from it was added to Git.

The `shdr` table has 520 records excluding EOS; 226 carry a non-zero signed
correction, ranging from −50 to +50 cents. Selected all-Zone counts were:

| Program (0-based) | Preset | Zones | Zones with non-zero correction |
|---:|---|---:|---:|
| 0 | Piano 1 | 33 | 0 |
| 24 | Nylon Guitar | 11 | 0 |
| 32 | Acoustic Bass | 5 | 1 |
| 48 | Strings CLP | 18 | 9 |
| 51 | Synth Strings 2 | 8 | 0 |
| 52 | Choir Aahs | 22 | 8 |
| 53 | Voice Oohs | 13 | 5 |
| 73 | Flute TB | 10 | 10 |

This confirms the numbering distinction: Voice Oohs is Program 53 (0-based),
while Program 52 is Choir Aahs. The reported Strings CLP 48 and Choir Aahs 52
are correct in 0-based terms.

All eight selections extracted, compiled and passed direct Host Plugin Test,
except Strings CLP at the default 10,000,000 per-call Fuel, which needs the
explicit higher setting described below. The Flute TB bundle was rendered at
48 kHz, velocity 0.8 and 96,000 requested frames. Frequency was estimated from
the active PCM region, excluding the silent Sample-end tail:

| Note | MIDI Key | Selected correction | Measured frequency | Error |
|---|---:|---:|---:|---:|
| F#5 | 78 | +43 cents | 739.820 Hz | −0.4 cents |
| E5 | 76 | +33 cents | 657.181 Hz | −5.5 cents |
| C#5 | 73 | +33 cents | 552.518 Hz | −5.8 cents |
| B4 | 71 | −47 cents | 494.666 Hz | +2.7 cents |

Muse reported pre-fix measurements of −86, −72, −72 and +107 cents for those
notes, and its post-fix Flute range was approximately −6 to +13 cents. Applying
the old sign to the measured new residuals predicts −86.4, −71.5, −71.8 and
+96.7 cents respectively. This is a mathematical counterfactual, not a second
render of the old compiler; differences from Muse's B4 measurement can include
measurement and velocity/zone details. SoundFont recording tuning is not
automatically corrected beyond the SF2 header's declared value.

The all-Zone Flute Bundle was 252,476 bytes (`ec349f51…eabcc45`). Piano,
Nylon Guitar, Acoustic Bass, Synth Strings 2, Choir Aahs, Voice Oohs, Strings
CLP all-zone module sizes were 201,608; 48,840; 29,320; 55,277; 312,918;
77,741; and 725,192 bytes. The relative-root compile and absolute-root compile
of Flute produced identical Module and Manifest hashes.

## Resource observation

An additional Fuel report is included because Muse's production run suggested
that large SF2 PCM might exhaust Fuel during `create`. For the tested Strings
CLP all-Zone Bundle, Host's default 10,000,000 Fuel per call failed during
`process`, on a 2,048-frame block, after consuming the full call budget. Create
used 3,004 Fuel for the 6,000-frame direct test. With explicit
`--fuel 100000000`, the same direct test succeeded: 40,337,361 total Fuel,
3,004 create, 40,332,272 process, 515 destroy, across three process calls.

A four-note Project using Program 48 failed with the default project policy
on its first 2,048-frame Process call. `project render --plugin-fuel-per-call
100000000` succeeded: 620,006,501 total Fuel, 12,394 create, 619,971,655
process, 2,060 destroy, 48 Process calls and four instances; render time was
184.517 ms for 96,001 frames. This is instruction consumption, not a wall-clock
limit.

The SF2 Guest's Create path does not copy, decode, hash or verify embedded PCM;
the Module data segment is shared by Wasmtime's compiled Module. `create`
validates the voice context and, for multi-Zone Bundles, selects active Zone
indices. PCM playback work is in `process`, proportional to frames and active
layers. Host source review shows `Module::new` occurs per Plugin Instance, so
multiple Notes repeat Module compilation even though each Guest Create is
cheap. The measured four-note Project reported 83.1 ms aggregate Module
compilation and 1.01 ms aggregate instance initialization. A Host-side compiled
Module cache could reduce this overhead, but it is outside this SF2-only task.

## Relative IR path

`LoadedIr::load` now rejects a symlink/non-directory input first, then
canonicalizes the root once and passes it to per-Zone, shared-Sample and
downmix processing. Previously the multi-Zone embedding path compared
canonical Sample paths against a relative `samples` path. Path traversal and
any symlink in a Sample path remain rejected. Tests cover absolute and relative
IR roots, `..` Sample paths and Sample symlinks. A real all-Zone relative-path
Flute compile succeeded and matched the absolute-path Bundle hashes.

## Toolchains and bundle migration

The Guest compiler remains pinned at Rust 1.85.1 in `flake.nix`, with the
`wasm32-unknown-unknown` target and offline/locked Guest dependencies. The
compiler checks the `rustc` on `PATH` and rejects versions other than 1.85.1;
it does not silently pick or unpin another toolchain. The Nix devShell and
packaged compiler provide the pinned Guest toolchain. The Native CLI itself
can be built by a later compatible Rust version, but `compile` must still see
the pinned Guest `rustc`. Wasmtime consumes the stable core-WASM ABI, not Rust
compiler metadata; the exact pin is retained for reviewed output and identity
reproducibility rather than because the ABI requires that compiler.

Existing IR v1 already stores the signed Sample Header value, so it can be
recompiled directly; extraction does not need to be repeated if the IR is
intact. Otherwise rerun `extract` from the original SF2. Existing Bundles are
not modified. Recompile to a new output directory and explicitly install the
new Bundle. Engine identity changes generate a new Plugin ID while Plugin
Version remains `0.1.0`; Module and Manifest SHA-256 must be taken from the new
Bundle. Existing installed Bundles and Projects remain untouched, and Projects
must be updated to the new ID and module hash before using the corrected
Bundle.

## Known limits

SF3/Vorbis-compressed MuseScore General is not supported by SF1 and remains a
future compatibility item. This task did not change Functone, its ABI or
Project Format, Fuel ceilings, SoundFont sample data, or external Bundle
Stores. Existing Loop/Envelope and unimplemented Modulator behavior is
unchanged.
