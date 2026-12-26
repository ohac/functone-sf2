# SF6 — Real SoundFont Compatibility Matrix

## SoundFont inputs and rights

| File | Version / size | SHA-256 | License evidence and use |
|---|---|---|---|
| MuseScore General | v0.2; 215,614,036 bytes | `ee51d2c4b1525e70f19a45909c4fd7a2e26d91d115fa89dbf5a6bc413d8b9bf3` | Official MuseScore handbook identifies MuseScore_General as MIT and credits S. Christian Collins. The accompanying license notice requires preserving notices/acknowledgements. Used locally; no sample-bearing output is redistributed. [Handbook](https://musescore.org/en/handbook/3/soundfonts-and-sfz-files), [notice](https://musescore.org/en/comment/1064663). |
| TimGM6mb | 5,994,284 bytes | `82475b91a76de15cb28a104707d3247ba932e228bada3f47bba63c6b31aaf7a1` | The same official handbook identifies TimGM6mb as GPL-2 and credits Tim Brechbill. Used from an existing local installation only; no sample-bearing output is redistributed. [Handbook](https://musescore.org/en/handbook/3/soundfonts-and-sfz-files). |

MuseScore General was fetched from its official OSUOSL mirror for this local
evaluation: <https://ftp-osl.osuosl.org/pub/musescore/soundfont/MuseScore_General/MuseScore_General.sf2>.
No file was placed in Git, Git LFS, a public cache, or a release. License
identification is not a legal opinion about a particular downstream use.

## Selection and SF6.1 Plan re-evaluation

The selections were GM Programs 0, 4, 26, 32, 33 and percussion Notes 38, 42,
51. Counts below are the extracted selections from SF6. SF6.1 re-evaluates
them with `--all-zones --approximate --downmix-stereo`. A successful Plan is
not by itself a newly compiled Module or completed Project Render.

| Selection | Muse zones / samples / PCM bytes | TimGM zones / samples / PCM bytes | Max logical layers Muse / TimGM | MuseScore General SF6.1 | TimGM6mb SF6.1 |
|---|---:|---:|---:|---|---|
| Program 0 Acoustic Grand Piano | 492 / 144 / 100,374,740 | 33 / 9 / 181,844 | 1 / 1 | PCM cap rejection | Compile + Host Plugin Test; 201,608 B |
| Program 4 Electric Piano 1 | 117 / 13 / 1,596,892 | 18 / 12 / 26,246 | 1 / 2 | Compile + Host Plugin Test; 1,630,365 B | Compile + Host Plugin Test; 44,208 B |
| Program 26 Jazz Guitar | 216 / 12 / 833,546 | 13 / 8 / 21,648 | 2 / 1 | Compile + Host Plugin Test; 878,876 B | Compile + Host Project Render; 39,334 B |
| Program 32 Acoustic Bass | 10 / 9 / 926,336 | 5 / 3 / 13,056 | 1 / 1 | Compile + Host Plugin Test; 943,155 B | Compile + Host Project Render; 29,320 B |
| Program 33 Fingered Bass | 9 / 9 / 1,332,512 | 5 / 3 / 4,516 | 1 / 1 | Compile + Host Plugin Test; 1,349,273 B | Compile + Host Plugin Test; 20,865 B |
| Drum 38 Acoustic Snare | 7 / 1 / 41,280 | 1 / 1 / 10,800 | 1 / 1 | Compile + Host Plugin Test; 57,488 B | Compile + Host Plugin Test; 24,915 B |
| Drum 42 Closed Hi-Hat | 1 / 1 / 62,720 | 1 / 1 / 5,206 | 1 / 1 | Compile + Host Plugin Test; 76,840 B | Compile + Host Plugin Test; 19,333 B |
| Drum 51 Ride Cymbal 1 | 1 / 1 / 227,840 | 1 / 1 / 17,212 | 1 / 1 | Compile + Host Plugin Test; 241,961 B | Compile + Host Project Render; 31,451 B |

Maximum logical-layer counts above were independently enumerated from each
extracted Key/Velocity range over the full 128 x 128 MIDI domain, coalescing
stereo-linked companions. They are a selection-range analysis, not Fuel or
timing measurements.

The SF6.1 multizone engine has a separate Build Identity from the prior
one-shot output. All 16 requested all-Zone selections were freshly compiled,
except MuseScore Program 0, which is rejected because its 100,374,740-byte
PCM exceeds the unchanged 16 MiB cap. Every generated Module passed the
plugin-enabled Host's `plugin test`. TimGM guitar, bass, and ride Bundles also
passed full Project Validate/Render in the listening fixtures below.

SF6 values that previously blocked compilation included 5168, 5186, 5573,
5784, 5830, 6001, 6386, 6590, 6938, and 7095. They now fit the SF2 2.04
stage-specific ranges: delay/hold through 5000; attack/decay/release through
8000. `--approximate` still does not authorize clamping envelope values. The
per-selection extracted PCM sum was 105,395,866
bytes for MuseScore General and 280,528 bytes for TimGM6mb. Extraction of the
eight MuseScore selections took 31.025 s on this host. No peak RSS was captured
for extraction. Sample WAV containers make the on-disk extracted directory
larger than the raw PCM sum.

## Host outputs and resource observations

### Fresh SF6.1 multizone result

| Case | Zones / unique Samples / PCM bytes | Module bytes and SHA-256 | Host result |
|---|---:|---|---|
| MuseScore Electric Piano 1, Program 4, all Zones | 117 / 13 / 1,596,892 | 1,630,365; `70af405b9ae07144ad35eff08b8a03b906be9910e315e9074535e54e26df061b` | Plugin Test, Project Validate, full Render, repeat Render, Node Output, Stem, and Exact Range passed; full WAV SHA `25b7f033cc27ad0762ff5c977449e2f9f1be1f18b0628304416bd73beaebd74e` |

The Engine 2 Project report measured 48 kHz mono PCM24, 60,000 frames,
−18.06 dBFS peak and −28.88 dBFS RMS. Render command time was about 60 ms
for this short Project on this host. Full/Node/Stem output bytes matched and
the Exact Range PCM matched the first 24,000 full-render frames. This is a
single listening/compatibility fixture, not a quality rating.

The separate synthetic 512-Zone bundle was 80,826 Module bytes with 65,536
estimated descriptor bytes and 327,686 estimated Guest Memory bytes. The
Host Plugin Test completed with one active layer. These measurements do not
include an observable Guest peak RSS or Fuel count; the Host does not expose
those measurements.

| Case | Module bytes | Project output, PCM SHA-256 | Peak / RMS / spectral centroid |
|---|---:|---|---|
| MuseScore Acoustic Bass, selected Zone 7 | 104,223 | Host Plugin Test passed; a project PCM hash was not retained. Module SHA `04e2e5d7ec17f1f45c1a3dd553bff90c0d890d9f90cd20950ae03924760a8966` | not used for cross-synth ranking |
| MuseScore Snare, all 7 Zones | 60,799 | velocity 0.20 `a5fda91cbe4254af621fb3cd842384294d5090beb11c255b6b188d3529714b6d`; 0.55 `5adf834bf88cb3cb817540a88129dda0bfcb6f17b8f85ed0c56afbd3016443b5`; 0.90 `c22e9569df443aefdda0aefb676cbcad6c86c391d3e8bfdeeee2be19e7dad006` | Peak −15.31 / −6.52 / −1.09 dBFS; RMS −38.13 / −29.34 / −24.54 dBFS; centroid 1216 / 1216 / 1218 Hz |
| MuseScore Closed Hi-Hat | 81,567 | PM5 Full Render `49717131f2ec2fe097989254ef9b3509fda3d8b826e1e6c718242e3fa5c0f3af` | project validation, explicit/Registry render, deterministic repeat, Node, Stem and Exact Range passed |
| TimGM Closed Hi-Hat | 24,036 | `13f2e763934f34877911415e46c03e5c51a0ddcb684494045cbf6202899b35dc` | −14.64 dBFS peak, −43.22 dBFS RMS, 12,887 Hz centroid |
| TimGM Ride | 36,063 | `30c86eaa9276dd527433fb1da5fcca37d45f813788895ea551ab378abca55085` | −15.00 dBFS peak, −43.70 dBFS RMS, 8,315 Hz centroid |
| TimGM Snare | 29,645 | `4e0d691d045f5890c5e6e4a04cc46d817184a00b08092b0d6e31052077e836eb` | −2.43 dBFS peak, −23.14 dBFS RMS, 1,028 Hz centroid |
| TimGM Acoustic Bass | 32,351 | `09d76d55edaa9c43ddee12bda7c4616dc0476406fe5f356625e408b230d67898` | −4.15 dBFS peak, −22.88 dBFS RMS, 451 Hz centroid |

Sample-rate conversion, the current linear interpolation engine, approximate
velocity treatment and unsupported modulators all affect the output. Host
Fuel consumption is not exposed as a measurement by this Host, so no Fuel
figure is inferred. A timed fresh compile of a MuseScore all-zone snare
bundle took 11.30 s and peaked at 136,172 KiB RSS; this includes the Guest
build and is not an isolated render-time measurement.

## Compatibility limits observed

The former envelope-timecents and 32-Zone blockers are removed for the
multizone engine. MuseScore Acoustic Grand Piano remains rejected because its
100,374,740 embedded PCM bytes exceed the unchanged 16 MiB per-Plugin cap; it
is not thinned or sampled down. All other 15 selections compiled and passed
Host Plugin Test. Eight representative TimGM listening Projects also passed
Validate and Render, repeat PCM comparison, and Exact Range prefix comparison.
Unsupported Modulators are preserved in IR/provenance, but do not run in the
Guest. The compiler's velocity approximation can change level without
reproducing SoundFont default velocity modulators; this was visible in the
MuseScore snare levels, while centroid stayed approximately constant because
its selected layers use the same Sample. A Plugin test success does not imply
complete SoundFont behavior.

The SF2 parser previously rejected a standards-conforming terminal generator
index. It now accepts the SF2 terminal record index (`count - 1`) as well as
the legacy one-past form generated by older synthetic fixtures; values beyond
the table are still rejected. This change enabled the TimGM file to parse.

No additional External SoundFont was evaluated with a reference runtime
beyond the MuseScore hi-hat fixture described in the listening guide. No
cross-synth quality comparison is claimed for other Programs or environments.
