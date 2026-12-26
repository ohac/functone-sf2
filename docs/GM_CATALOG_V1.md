# GM Catalog v1

The Catalog is an immutable index over independently compiled ABI v1 Source
Bundles. It does not replace Functone's built-in GM instrument or select an
external SoundFont implicitly. A Project still names the exact Plugin ID,
Version, and Module SHA-256, and the Host must authorize a Bundle through an
explicit mapping or its PM5 Registry.

## Document shape

`catalog_schema_version` is `1`. `catalog_kind` is `deployment` or `portable`.
Both carry the source SoundFont SHA-256, extraction profile/compiler versions,
and entries sorted by kind (melodic then percussion), GM bank, and 0-based GM
number. Duplicate assignments and duplicate Plugin ID/Version pairs are
invalid. JSON duplicate keys and unknown fields are rejected.

Each entry records the GM assignment and display name separately from the
SoundFont bank, Program and preset name; exact Plugin ID/Version, Module and
Manifest hashes; Key and Velocity ranges; Zone/layer counts; Module size;
playback engine; loop/envelope/downmix facts; approximations and unsupported
features; build identity; and a Provenance hash/reference. Program numbers are
0-based. `program_number_1_based` is display-only. Percussion Notes are stored
separately and use GM bank 128 by default.

Deployment references use `nix-store:/nix/store/...` and are checked against
the real Bundle, Manifest, Module and Provenance bytes. Portable references
are `content:sha256:<64 lowercase hex>`; they verify Catalog structure and
identity declarations only because no external Bundle location is encoded.
Portable verification is not a substitute for Host Bundle verification.
`catalog verify --json` reports schema and internal consistency separately
from Bundle hash and Manifest/Provenance verification. Portable Catalogs report
the Bundle checks as unavailable/false. Host execution is never claimed by
Catalog verification (`host_execution_verified` remains false).
Catalog files are limited to 1 MiB and 256 entries.

No timestamp, temporary path or build directory contributes to Catalog JSON.
The deployment form necessarily records Bundle Store paths; use the portable
form when sharing a location-independent index. SoundFont and derived Sample
rights remain the user's responsibility.

## CLI

```sh
functone-sf2 catalog list gm-catalog.json --json
functone-sf2 catalog list gm-catalog.json --name ride --json
functone-sf2 catalog list gm-catalog.json --plugin-id org.functone.sf2 --json
functone-sf2 catalog list gm-catalog.json --bank 128 --key 51 --velocity 90 --json
functone-sf2 catalog list gm-catalog.json --unsupported lfo --json
functone-sf2 catalog info gm-catalog.json --program 26 --json
functone-sf2 catalog info gm-catalog.json --drum 51 --json
functone-sf2 catalog verify deployment-catalog.json --json
functone-sf2 project template --catalog deployment-catalog.json --program 26 --output guitar.json
```

`catalog list` can filter display or SoundFont preset name, GM bank, Plugin ID,
unsupported feature text, inclusive Key range, and inclusive Velocity range.
Name matching is case-insensitive substring matching and all matches are
returned; no first-match selection is made. `catalog info` requires one numeric
assignment; ambiguous queries fail.
`project template` requires a deployment Catalog and verifies the referenced
Bundle. It writes a valid Project v1 Source template without overwriting an
existing file. It does not grant execution permission; use PM5 or an explicit
`--plugin-bundle ID=PATH` on the Host command.

Catalog v1 keeps its existing flattened `key_ranges` and `velocity_ranges` for
discovery compatibility. Those lists do not imply that every Cartesian pair is
playable. Project authoring reads the Bundle's verified `selection-plan.json`
sidecar, which stores each Zone's correlated Key/Velocity pair, Sample length,
Loop Mode and Volume Envelope values. A missing or mismatched plan is rejected
rather than guessed; a one-Zone plan may fall back to the Catalog's single
correlated Key/Velocity pair if the plan JSON predates per-Zone ranges.

Starter templates choose an actually playable Key/Velocity pair, maximizing
the number of active Zones, then preferring MIDI key 60 and velocity 96, and
finally using numeric order for deterministic ties. Percussion fixes the Key
to the selected Note. One-shot Gate length uses the longest active effective
Sample length at the Project sample rate. Looped material gets a bounded 0.5 s
Gate and capped Host release; a Guest Volume Envelope combined with Host
release multiplies both envelope gains. Templates are editable starting points,
not full SF2 rendering compatibility guarantees.
