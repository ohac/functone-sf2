# Roadmap

Independent SoundFont compiler work. Milestones not listed as Complete remain planned.

| Milestone | Scope | Status |
|---|---|---|
| SF1 | SoundFont Analysis and Instrument Extraction | Complete |
| SF2 | One-shot WASM Plugin Generation | Planned |
| SF3 | Nix Builder and Reproducible Builds | Planned |
| SF4 | Melodic Instruments, Loop and Velocity Layers | Planned |
| SF5 | Declarative Management and GM Integration | Planned |

## SF2 handoff

SF1 produces a deterministic IR and extracted PCM files. SF2 can use that IR to create
one-shot Plugin Source bundles matching Functone Plugin ABI v1. Plugin DSP, runtime
envelopes, and rendering are not part of this repository's SF1 implementation.

## SF3 design note

Functone's current lib.mkPluginRegistry inspects a Bundle while evaluating the Nix
expression. Feeding it the output of a Plugin-generating derivation may therefore
require Import From Derivation (IFD). SF3 must evaluate whether to avoid IFD through
an explicit pre-generated Registry input, or otherwise document the evaluation cost.
This project does not modify Functone's helper.

Sample-bearing Plugin modules and original SF2 waveform data must not be redistributed
unless the source license explicitly permits it. Reproducible builds do not grant
redistribution rights.
