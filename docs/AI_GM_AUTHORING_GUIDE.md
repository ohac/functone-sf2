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
Module size, layer ceiling and needed Host features. A template uses the
midpoint of the first reported Key and Velocity ranges for a melodic Source
and the selected percussion Note for a drum Source; edit the sequence notes
and duration for the arrangement. Plugin Source is mono.

The deployment Catalog retains Nix Store references and its verification
checks the referenced Bundle hashes. Portable Catalogs are location-neutral
and only validate their schema and declared identities; they cannot prove
that an external Module still matches. For Host execution, install/authorize
the Bundle in PM5 or pass an explicit Bundle mapping. Never rely on automatic
fallback to a built-in GM preset.

Nix users can build a set with `lib.<system>.mkSoundFontGMSet`; inspect its
Catalog and Registry outputs, then make the Registry available through
`FUNCTONE_PLUGIN_REGISTRY`. SoundFont licensing and redistribution rights
must be checked by the user.
