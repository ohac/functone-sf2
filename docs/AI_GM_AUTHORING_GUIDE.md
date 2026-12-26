# AI GM Authoring Guide

Use the Catalog as the machine-readable discovery boundary. Do not infer a
Plugin from the GM number alone and do not silently substitute Functone's
built-in GM source.

```sh
functone-sf2 catalog list gm-catalog.json --json
functone-sf2 catalog list gm-catalog.json --key 60 --velocity 90 --json
functone-sf2 catalog info gm-catalog.json --program 26 --json
functone-sf2 catalog verify gm-catalog.json --json
functone-sf2 project template --catalog gm-catalog.json --program 26 --output guitar.json
functone project validate guitar.json
functone project render guitar.json -o guitar.wav
```

For a percussion note, use `--drum N`. Melodic Programs are 0-based; GM
Percussion Note numbers are MIDI note numbers and are a separate namespace.
Catalog info reports the exact Plugin identity, ranges, approximations,
Module size, layer ceiling and needed Host features. Template authoring reads
the verified per-Zone Key/Velocity pairs from the build's selection plan. It
selects a real playable pair, preferring the pair with the most simultaneous
Zones, then a pair nearest MIDI key 60 and velocity 96, with numeric tie-breaks.
It never independently combines flattened Key and Velocity ranges. Percussion
templates use the requested MIDI Note and only choose Velocities that activate
at least one Zone. A selection with no playable pair is rejected. Plugin Source
is mono.

For one-shots, the template's Gate is based on the longest active Zone Sample
converted to the Project rate. For looped selections it uses a bounded 0.5 s
Gate and a capped Host release so the starter does not create an unbounded
held Note. When a Guest Zone Envelope and Host release are both present, their
levels multiply. The template describes this case and is a starter, not a
guarantee of complete SoundFont timbre reproduction.

The deployment Catalog retains Nix Store references and its verification
checks the referenced Bundle hashes. Portable Catalogs are location-neutral
and only validate their schema and declared identities; they cannot prove
that an external Module still matches. `catalog verify --json` reports separate
`schema_validated`, `catalog_integrity_validated`, `bundle_hashes_verified`,
`manifest_provenance_verified`, and `host_execution_verified` fields. Host
execution is always false there: actual Host execution is a separate test.
For Host execution, install/authorize
the Bundle in PM5 or pass an explicit Bundle mapping. Never rely on automatic
fallback to a built-in GM preset.

Nix users can build a set with `lib.<system>.mkSoundFontGMSet`; inspect its
Catalog and Registry outputs, then make the Registry available through
`FUNCTONE_PLUGIN_REGISTRY`. SoundFont licensing and redistribution rights
must be checked by the user.
