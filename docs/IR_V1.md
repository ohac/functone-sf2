# SoundFont Extraction IR v1

The output directory has a deterministic, versioned shape:

    OUTPUT/
      manifest.json
      instruments.json
      samples/sample-NNNNN.wav

manifest.json stores ir_schema_version, extraction_profile_version, compiler
version, source SHA-256 and SoundFont metadata, 16-byte bitmaps rendered as 32
lowercase hexadecimal characters, normalized selection settings, selection identity,
candidate Plugin ID, unique Sample file records, and warnings. It has no source
absolute path, timestamp, or staging directory.

For bitmap number n, set bit n%8 in byte n/8; bytes are emitted in ascending index
order. Selection lists are sorted and deduplicated before identity calculation.
Identity is SHA-256 of compact serde JSON over the source SHA-256, both bitmaps, all
three bank/preset settings, extraction profile version, and PCM encoding. Candidate
Plugin ID is org.functone.sf2. plus the first 47 lowercase identity hex digits. The
full identity is retained; this is not a WASM module hash. The 47-digit suffix fits
Functone's 64-byte Plugin ID limit. A future registry must compare full identities to
detect a truncated-ID collision.

instruments.json contains selected Presets, resolved Zones, original layered
Generator values, Sample Header references, key/velocity ranges, effective
sample/loop bounds, tuning fields, sample modes, and modulators. It is not a flattened
synthesizer program. SF1 computes key/velocity range intersections and Sample/Loop
address offsets for validation. Other Generator values remain grouped by
preset-global, preset-local, instrument-global and instrument-local origin so a later
compiler can apply each SF2 operator's individual inheritance rule. Raw Modulators
are retained but not evaluated.

Each Generator contribution is labeled with its originating layer and an operator
class rule. SF1 distinguishes Index/Reference, Range, Substitution, Sample, Value,
reserved, and unknown operators. Key/velocity ranges intersect; instrument-local
values replace same-operator instrument-global values; preset-local values replace
same-operator preset-global values before the resulting preset Value contribution is
added at the instrument destination. Preset-level Sample and Substitution generators
are rejected. Instrument/Sample references select the next-level object rather than
being added. Sample address offsets from an Instrument local zone replace same-
operator global offsets, while distinct fine/coarse offset operators contribute
together. Full per-operator default-value evaluation is left to the compiler stage;
raw values and their layers are retained without flattening.
The resolution classes follow section 9.4 of the
[SoundFont 2.04 Technical Specification](https://www.synthfont.com/sfspec24.pdf).

Sample WAVs are mono PCM at the source rate. PCM16 smpl is copied byte-for-byte.
When a matching sm24 chunk exists, its low 8-bit values are combined with each smpl
signed high word and written as signed PCM24 without normalization or resampling.
Output names use numeric Sample indices, never source names. Sample Header bounds
and generator-adjusted effective playback bounds are separate. The entire Sample
Header interval is preserved in the WAV; effective interval and loop are recorded in
source-pool frame coordinates for the effective sample bounds and relative to the
effective sample start for the loop bounds. Linked Sample identity and links are kept in JSON, and linked partners used
by selected Zones are included once.

This is a compiler handoff, not a general-purpose SoundFont document model. Meaning
or encoding changes require an IR schema version change.
