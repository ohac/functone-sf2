# SF5 — Declarative Management and GM Integration

Status: Complete for GM Catalog v1, Nix GM Set construction, JSON Catalog
search/verification, and Project v1 template authoring. This adds explicit
external Plugin selection; it does not replace or silently fall back to
Functone's built-in GM instruments.

## Delivered

- `lib.<system>.mkSoundFontGMSet` normalizes Program and percussion selections
  and builds one independent Plugin derivation per entry, plus PM5 Registry v1,
  deployment/portable Catalogs, and a successful-selection report.
- Unsupported or absent selections fail the build. There is no implicit
  built-in fallback and no partial-success mode.
- Catalog v1 records separate 0-based melodic Programs and percussion Notes,
  SoundFont bank/preset identity, exact Plugin ID/version/hashes, Bundle and
  Provenance references, ranges, zone/layer counts, Module size, loop,
  envelope, downmix, approximations and required Host features.
- Deployment Catalogs verify their Store Bundles and raw Manifest, Module and
  Provenance hashes. Portable Catalogs verify their schema and content-hash
  references, but cannot independently access Bundle bytes.
- `catalog list` supports name, GM bank, Plugin ID, unsupported-feature, Key,
  and Velocity filters. All name matches are returned. `catalog info` requires
  an unambiguous numeric Program or Drum assignment. `project template` writes
  a validated Project v1 starter to a new path and inserts exact Plugin
  identity fields; it never overwrites an existing file.
- The generated Project uses a mono Plugin Source. Host authorization is still
  explicit through PM5 Registry or `--plugin-bundle ID=PATH`.

## Validation evidence

A self-generated Synthetic SF2 Set built four independent selections: melodic
Programs 0 and 26, and percussion Notes 51 and 52. Each selection used the
multi-Zone compiler and explicit Stereo downmix option. The selected plans
reported three Zones for each melodic Program and two matching Zones for each
Drum Note; maximum simultaneous layers were two. The fixture exercised a
linked Stereo Pair, a mono layer, Key/Velocity splits, shared Samples, and a
continuous-loop Zone. A requested absent Program 27 failed its derivation.

The deployment Catalog was 8,350 bytes and the portable Catalog 8,194 bytes;
the combined PM5 Registry was 1,444 bytes. The Program 26 Module was 19,148
bytes and the Drum 51 Module was 19,036 bytes. The Catalog and Registry were
built by derivations, without evaluation-time reads of generated Bundles.

On the NixOS x86_64-linux environment, `nix flake check` passed all 28 checks.
It reports `aarch64-linux` as incompatible and omitted; that platform remains
unverified. The fixture Catalogs passed deployment and portable verification.
The Host accepted the generated Project through PM5 Registry and through an
explicit Bundle mapping. Full render, rerender, Node Output, Stem, and explicit
Bundle render each produced 48,017 mono PCM24 frames with identical PCM SHA-256
`2f70bcfcc3f1b8ecc41b6b91e85e7c15a4731ab8e4c83a3e082438c4d7b7ed4e`. Exact
Range `[0, 24000)` matched the corresponding full-render PCM slice. Plugin
Inspect and a 4,096-frame Plugin Test also succeeded. Tiny listed management
metadata but refused Project validation because Plugin Source execution is
disabled. An identical Local/Declarative Bundle was accepted; a local Bundle
with a changed Module hash was rejected as a Store conflict.

Rust validation passed: `cargo fmt --all --check`, `cargo test --locked` (24
tests), strict Clippy, Native Release, and Guest `wasm32-unknown-unknown`
Release. The Guest is built from the pinned SF2 development environment.

## Limits

The Set has no partial-build mode: any selection that does not exist or cannot
compile causes the overall build to fail. Portable references are content
identities, not retrievable Bundle locations. Project templates are single
voice authoring starters; they do not create an arrangement or guarantee that
a selected Program has a broad playable Key range. Plugin Sources remain mono
and retain the SF4 approximation limits. No external licensed SoundFont was
available or redistributed; all integration tests used self-generated PCM.
The Nix Store is not encrypted storage, and users remain responsible for
SoundFont and derived Sample licensing. No generated Sample-bearing files were
added to the repository or uploaded to a public cache.
