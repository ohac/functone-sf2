# Roadmap

Independent SoundFont compiler work. Milestones not listed as Complete remain planned.

| Milestone | Scope | Status |
|---|---|---|
| SF1 | SoundFont Analysis and Instrument Extraction | Complete |
| SF2 | One-shot WASM Plugin Generation | Complete |
| SF3 | Nix Builder and Reproducible Builds | Planned |
| SF4 | Melodic Instruments, Loop and Velocity Layers | Planned |
| SF5 | Declarative Management and GM Integration | Planned |

## SF2 handoff

SF1 produces a deterministic IR and extracted PCM files. SF2 converts one selected
IR sound/Zone into a one-shot Plugin Source bundle matching Functone Plugin ABI v1.
The compiler deliberately does not implement a general SF2 runtime or claim complete
SF2 playback compatibility. SF3 will address Nix Builder integration and
cross-environment reproducible builds.

## SF3 design note

Functone's current lib.mkPluginRegistry inspects a Bundle while evaluating the Nix
expression. Feeding it the output of a Plugin-generating derivation may therefore
require Import From Derivation (IFD). SF3 must evaluate whether to avoid IFD through
an explicit pre-generated Registry input, or otherwise document the evaluation cost.
This project does not modify Functone's helper.

Sample-bearing Plugin modules and original SF2 waveform data must not be redistributed
unless the source license explicitly permits it. Reproducible builds do not grant
redistribution rights.
