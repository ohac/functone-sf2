# SF3 Completion — Nix Builder and Reproducible Builds

## Scope and API

SF3 exports `lib.<system>.mkSoundFontPlugin` and
`lib.<system>.mkPluginRegistry`. The Plugin helper accepts `pkgs`, a single
SoundFont file or Store path, `programs`, `drums`, `melodicBank`, `drumBank`,
`drumPreset`, `approximate`, `ignoreLoop`, `selectionIndex`, and `zoneIndex`.
Selection lists are validated, sorted, and deduplicated before deriving the
build input. At least one Program or Drum Note is required. Approximation and
loop-ignore remain explicit opt-ins. One selected IR Selection and Zone are
compiled; unsupported multi-zone, stereo, linked, loop, or other playback
features are not silently translated.

The helper derivation runs SoundFont `inspect`, `extract`, `compile --plan`,
`compile`, then validates Manifest/Module paths and hashes. Output contains
`bundle/plugin.json`, `bundle/module.wasm`, `bundle/provenance.json`, and
`selection-plan.json`. Intermediate IR and WAV data stay in the build
directory. The existing packaged Compiler and pinned Guest Rust/WASM toolchain
are reused; no network access is needed during derivation builds. The build
sets a private temporary HOME/Cargo/Rustup/TMP directory, C locale, UTC, and a
fixed source epoch.

The real extract-to-compile fixture exposed an SF1 v1 Selection Identity
encoding mismatch: the Manifest records `PCM16` / `PCM24`, while SF1 hashed
lower-case `pcm16` / `pcm24`. To preserve existing IR v1, SF2 recomputes and
accepts either exact case encoding while still checking the full identity and
Candidate Plugin ID. No IR schema or Functone contract changed.

The `soundfont` input should be one Nix path literal, a Store file path, or a
derivation output. A path literal is copied into the Store as an input; passing
a Directory is unsupported as a data-selection mechanism. The build never
downloads files. License and permission to process or redistribute Samples
remain the user's responsibility. Nix Store data is not encrypted and Store
paths may be visible to other local users. These helpers perform no external
upload.

## Registry v1 and IFD avoidance

`mkPluginRegistry { pkgs, bundles }` accepts Plugin Derivations produced by
`mkSoundFontPlugin`. It constructs ordinary Derivation input paths ending in
`/bundle`; evaluation does not inspect their files. A Python build tool reads
each completed `plugin.json` and Module, validates the strict Host Manifest v1
shape, IDs/Versions, safe relative Module path, regular files, symlink-free
Bundle, declared Module hash, duplicate identities, and PM5 limits, then emits
the existing Registry v1 `{registry_version,plugins}` JSON. The Registry
records the raw Manifest hash and Module hash. It has the existing PM5 1 MiB,
256-entry, and 4096-byte path limits.

The registry output is a JSON file. Its literal `/nix/store/.../bundle` entry
creates a Nix Store reference to the generated Plugin. This reference keeps
the Bundle in the Registry's closure but does not itself make a GC root. A
rooted active Home Manager generation or another persistent root must retain
the Registry. SF3 does not run `nix-store --gc`.

The existing Functone `lib.mkPluginRegistry` is unmodified. The new helper
exists specifically because that helper evaluates Manifest files and hashes
Modules at Nix evaluation time, which can cause IFD when Bundle is generated
by a derivation.

## Verification and reproducibility

`nix flake check` builds a self-generated synthetic SF2 fixture, then executes
the actual packaged compiler to extract and compile a mono percussion sample.
It runs two separate Plugin Derivations with different Nix output paths and
compares raw Manifest, WASM, and Provenance bytes. It also builds a Registry
and asserts changed PCM, selected percussion Note, and conversion option
produce changed Plugin IDs and Manifest bytes; the PCM change also changes the
embedded Module hash. A Python security test covers strict duplicate-key
handling, deterministic Registry JSON, duplicate identities, Module hash
mismatch, and symlink refusal.

On the current NixOS x86_64-linux host, the derivation-generated Registry was
accepted by the Functone baseline PM5 Host. `plugin list`, `info`, `verify`,
and `path` reported the declarative Bundle and checked both hashes. Nix Store
reference inspection confirmed the Registry references its Bundle. The
generated Plugin is impure and remains excluded from Persistent Sequence
Renderer Cache by the existing Host contract. Store GC roots remain the
responsibility of the user's deployment.

The final synthetic Note-51 Bundle had Plugin ID
`org.functone.sf2.08bde4bafa5290d72a591c2c90aac47fc84921cbdd7f261`, Version
`0.1.0`, Module SHA-256
`bcc67cf4b8664db26bd91623bd8f71d32b8779e49920a4c7bd3aa2cd3a3e9ca7`, raw
Manifest SHA-256
`38ee9e902b462297a8d5e65a6b853f1bf3f14b322bb91ee45b2f2014e609ff6d`, and
Provenance SHA-256
`29874974ab8469a9b62b869aa896eeff1b489ed12398d831168745be125b6a35`. Its
Module / Manifest / Provenance sizes were 13,695 / 549 / 1,486 bytes; the
Bundle total was 15,730 bytes. The Registry was 382 bytes and referenced the
exact Bundle Store path. A Plugin Source Project validated and rendered via
the Registry; Full, Node Output, and Stem WAVs all had SHA-256
`3c5c0886a6a8ba6d0c6caaac42d60267cbe53a420f1bbccce2479c32aefe8599`. Exact
Range `[0, 48000)` matched the Full-render PCM prefix. Explicit Bundle
authorization rendered the same Project. Equal Local/Declarative hashes
coexisted, a different Local hash was reported as a conflict, and PM5 refused
to remove a Registry entry. The tiny Package listed and verified the Bundle
but rejected Project validation because Plugin execution is disabled.

One cold Nix Builder invocation, including a newly built Compiler Package
dependency, took 19.9 seconds wall-clock on this host. This is a small
synthetic 16-frame fixture and is not a representative large-SoundFont timing
claim. Build resource requirements scale with SoundFont preflight/extraction
limits and Guest compilation; the helper does not lift the SF2 PCM, Module,
Guest Memory, or Host Fuel caps.

The supported target was tested with pinned Rust 1.85.1. `aarch64-linux` is
declared but was omitted by Nix on this x86_64 host and is unverified.
Cross-architecture or cross-toolchain bit-identical WASM is not promised. For
the same source input, normalized conversion settings, package/compiler and
Guest source, Rust toolchain, target and Nix build environment, the two
independently executed derivations produced byte-identical outputs. Toolchain
version is part of SF2 Build Identity.

## Commands

See [`NIX_BUILDER.md`](NIX_BUILDER.md) and
[`home-manager-sf2-registry.nix`](../examples/home-manager-sf2-registry.nix).
The caller sets `FUNCTONE_PLUGIN_REGISTRY` to the Registry file path. A Local
Store copy with the same ID/Version must match both Module and Manifest hashes
or PM5 rejects it as a conflict.

## Limits and follow-up

- The compiler still requires an explicit approximation acknowledgement and
  keeps the SF2 one-shot scope and PCM/Module/Memory/Host limits.
- The test uses generated synthetic PCM, not a licensed external SoundFont;
  this is an integration test, not an acoustic-quality review.
- No different architecture or build host was available.
- A full Home Manager Module remains out of scope; the example only uses
  `home.sessionVariables`.
- Sample-bearing outputs remain governed by their source SoundFont license.
- SF4 Loop/Layer/Envelope support and SF5 declarative/GM integration remain
  Planned and were not started.
