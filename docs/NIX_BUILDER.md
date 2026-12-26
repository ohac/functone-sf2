# Nix Builder and Declarative Registry

SF3 exposes two helpers at `sf2.lib.<system>`:

```nix
ridePlugin = sf2.lib.${system}.mkSoundFontPlugin {
  inherit pkgs;
  soundfont = /absolute/path/to/ride.sf2;
  drums = [ 51 ];
  approximate = true;
};

registry = sf2.lib.${system}.mkPluginRegistry {
  inherit pkgs;
  bundles = [ ridePlugin ];
};
```

`programs` and `drums` default to empty lists, but at least one must be
non-empty. `melodicBank`, `drumBank`, and `drumPreset` default to 0, 128, and
0. `approximate` and `ignoreLoop` default to false. Optional
`selectionIndex` / `zoneIndex` select one entry from the extracted IR.
`allZones = true` compiles every resolved Zone in that Selection and conflicts
with `zoneIndex`; it defaults to false. `downmixStereo = true` explicitly
permits strict validation and mono conversion of reciprocal Left/Right Sample
Pairs; it defaults to false and can be combined with `allZones`. Without this
option a linked Stereo Sample is rejected. Lists are range-checked, sorted, and
deduplicated before they become derivation inputs. `ignoreLoop = true` requires
`approximate = true`. Builder errors for unsupported zones are surfaced from
the SF2 CLI; Nix does not invent approximations.

The output of `mkSoundFontPlugin` contains `bundle/plugin.json`,
`bundle/module.wasm`, and `bundle/provenance.json`, plus a deterministic
`selection-plan.json`. The derivation validates the SoundFont with `inspect`,
extracts an IR, runs a compiler plan, compiles the selected one-shot Source,
checks the Bundle manifest/module hashes and only then publishes the Bundle in
its output. With `allZones = true`, it passes `--all-zones` to both plan and
compile; with `downmixStereo = true`, it passes `--downmix-stereo`. The
Compiler shares each referenced PCM Sample once, treats a matched stereo pair
as one logical Layer, and generates
per-Zone range, loop, tuning, and envelope descriptors. The Guest selects all
inclusive Key/Velocity matches and mixes their layers. Stereo linked-pair
downmix uses `(Left + Right) / 2` in Q4.28 with ties-to-even and no automatic
normalization or phase correction. Work IR and intermediate WAVs
remain in the derivation build directory. Compiler Guest source and the pinned
Rust 1.85.1 toolchain come from the existing `functone-sf2` package; Guest
compilation is locked and offline.

`mkPluginRegistry` expects the standard Plugin derivation shape above and
inspects `${pluginDerivation}/bundle` **at build time only**. Its Python
builder checks strict JSON / duplicate keys, exact Manifest v1 fields, Plugin
ID and Version, safe Module path, no Bundle symlinks, Module size and SHA-256,
unique ID/Version pairs, and PM5 v1 bounds (256 entries, 1 MiB Registry,
4096-byte paths). It hashes the raw `plugin.json` bytes and emits the existing
PM5 schema. Nix evaluation only constructs normal Derivation references; it
does not `readFile`, `hashFile`, or inspect generated Bundle contents. The
Registry output contains Bundle Store paths, so those paths are in its Store
reference closure. A Store reference is not itself a GC root: an active Home
Manager generation or another persistent root must keep the Registry
reachable.

The `builtins.path` input is designed for one SF2 file, not a directory. A
Nix path literal is added to the Store as an input; a Derivation or existing
Store path is retained as an ordinary derivation input. The build never
downloads a SoundFont. A local source file becomes a Store object and may be
readable to other users according to local Store permissions. Nix Store data
is not encrypted storage. Check that the SoundFont license permits the local
processing and any sharing implied by Store access. A generated Plugin embeds
the Sample and is subject to the same source license; reproducibility grants
no redistribution rights. No generated sample-bearing Bundle is uploaded by
these helpers.

For a Home Manager module, the small example is
[`examples/home-manager-sf2-registry.nix`](../examples/home-manager-sf2-registry.nix).
Pass the Flake and a single SF2 path as module arguments, then set
`home.sessionVariables.FUNCTONE_PLUGIN_REGISTRY` to the Registry Derivation.
An active Home Manager generation retains the Registry; the Registry refers to
the Bundle. Do not also install a different build of the same Plugin
ID/Version in the Local Store: PM5 rejects a Module or Manifest hash conflict.

## Verification fixture

`scripts/generate-synthetic-sf2.py` creates small self-authored SF2 fixtures
with mono, multi-Zone, and linked Stereo Samples. The Stereo Multi-Zone check
uses a Pair and a separate mono Zone. `nix flake check`
builds the multi-Zone variant with `allZones = true` and verifies its plan
reports three Zones, one unique Sample, and two maximum simultaneous layers.
It also builds the linked-Stereo fixture with `allZones = true` and
`downmixStereo = true`, checks two physical Pair Samples plus a mono Sample
become two logical Layers, verifies 96 embedded PCM bytes, and builds the PM5
Registry v1 output. A direct Compiler invocation without the downmix option is
required to fail for that fixture.
It also builds differently named Plugin Derivations, compares their Plugin
Manifest, Module, and Provenance bytes, and builds a PM5 Registry. This tests
the build pipeline without a licensed external SoundFont; it is not an
acoustic-quality test.

## GM sets and Catalog v1

Use `mkSoundFontGMSet` to request several independent bundles from one input:

```nix
gmSet = sf2.lib.${system}.mkSoundFontGMSet {
  inherit pkgs;
  soundfont = ./licensed-soundfont.sf2;
  programs = [ 0 4 26 32 48 ]; # MIDI/GM zero-based
  drums = [ 36 38 42 46 51 ]; # MIDI percussion notes
  approximate = true;
  allZones = true;
  downmixStereo = true;
};
```

The returned `plugins`/`bundles` list contains one ordinary
`mkSoundFontPlugin` derivation per normalized selection. `registry` is a PM5
Registry v1 derivation. `catalog` is the deployment Catalog JSON, with Store
Bundle references; `portableCatalog` has content-hash references and is
location independent but cannot check external Bundle bytes. `report` records
the successful requested set and an empty `skipped` list. Unsupported or
missing selections fail closed; there is no partial-build or silent fallback.
Both lists default empty and an empty total selection is rejected. The helper
limits sets to 256 entries. Range order and duplicate requests are normalized
before Plugin derivations are made.

Catalog creation is a derivation that reads the completed Bundle Manifest,
Module, Provenance and selection plan during its build. It does not read a
generated Bundle from Nix evaluation, so this path does not use IFD. Deployment
Catalog verification checks all exact bytes. See
[`GM_CATALOG_V1.md`](GM_CATALOG_V1.md) for schema and CLI details.
