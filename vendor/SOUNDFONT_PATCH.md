# `soundfont` 0.1.0 local safety patch

This directory is the MIT-licensed `soundfont` 0.1.0 crate from crates.io,
locked upstream to SHA-256 checksum
`2a7f4cb358863e55f8f1a3882f68601360cf6c42fc53ff2fe9aea41c33e24489`.

SF1 review found that `GeneratorType::try_from()` range-checked an integer and
then used `transmute`. SoundFont input controls that call through the raw
Generator parser. The ID range was bounded, and the enum is represented as
contiguous `u16` values, but this still made untrusted parsing reach dependency
`unsafe` code. The only local source change replaces that conversion with a
bounded table lookup and tests the lowest, highest, and invalid IDs. The parser
and public data model are otherwise unchanged. `rg unsafe vendor/soundfont/src`
returns no hits.

The crate remains a small raw parser; it does not claim full SoundFont playback
or complete malformed-file hardening. SF1's input bounds and validation remain
in force. This patch is local to the independent compiler and does not change
Functone or the Plugin ABI.
