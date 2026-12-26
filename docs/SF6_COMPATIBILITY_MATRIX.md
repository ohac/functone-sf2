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

## Selection and compiler results

The selections were GM Programs 0, 4, 26, 32, 33 and percussion Notes 38, 42,
51. The two files expose the following resolved-zone results. `Plan/compile`
means the `--all-zones --approximate --downmix-stereo` plan and compile path;
when a plan rejected a selection, compile was not treated as successful.

| Selection | MuseScore General zones / unique samples / PCM bytes | TimGM zones / unique samples / PCM bytes | MuseScore result | TimGM result |
|---|---:|---:|---|---|
| Program 0 Acoustic Grand Piano | 492 / 144 / 100,374,740 | 33 / 9 / 181,844 | Rejected: 492 zones exceeds 32; envelope timecents 7095 exceeds supported range | Rejected: 33 zones exceeds 32; timecents 6001 exceeds range |
| Program 4 Electric Piano 1 | 117 / 13 / 1,596,892 | 18 / 12 / 26,246 | Rejected: zone count and timecents 5573 | Rejected: timecents 5784 |
| Program 26 Jazz Guitar | 216 / 12 / 833,546 | 13 / 8 / 21,648 | Rejected: zone count and timecents 6938 | Rejected: timecents 5168 |
| Program 32 Acoustic Bass | 10 / 9 / 926,336 | 5 / 3 / 13,056 | All-zone plan rejected at timecents 5830; selected Zone 7 compiled | All-zone compile succeeded |
| Program 33 Fingered Bass | 9 / 9 / 1,332,512 | 5 / 3 / 4,516 | Rejected: timecents 6386 | Rejected: timecents 5168 |
| Drum 38 Acoustic Snare | 7 / 1 / 41,280 | 1 / 1 / 10,800 | Plan/compile/Host passed | Plan/compile/Host passed |
| Drum 42 Closed Hi-Hat | 1 / 1 / 62,720 | 1 / 1 / 5,206 | Plan/compile/Host passed | Plan/compile/Host passed |
| Drum 51 Ride Cymbal 1 | 1 / 1 / 227,840 | 1 / 1 / 17,212 | Rejected: envelope timecents 6590 (release 5186) | Plan/compile/Host passed |

Host validation and render were exercised for TimGM’s bass Program 32 and
Drums 38, 42, 51. MuseScore’s bass Zone 7, snare and hi-hat bundles passed
compile/Host tests. The table distinguishes a successful bundle test from a
successful Project workflow; the end-to-end PM5/Catalog Project workflow was
run for TimGM bass, snare, hi-hat and ride, and for the MuseScore hi-hat.

The listed timecents values are rejected by current compiler bounds
(`-12000..=5000`, with a further 120-second bound). `--approximate` records
unsupported SF2 behavior such as the Modulator matrix; it does not authorize
clamping envelope values. The per-selection extracted PCM sum was 105,395,866
bytes for MuseScore General and 280,528 bytes for TimGM6mb. Extraction of the
eight MuseScore selections took 31.025 s on this host. No peak RSS was captured
for extraction. Sample WAV containers make the on-disk extracted directory
larger than the raw PCM sum.

## Host outputs and resource observations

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

The primary blockers are compiler envelope-timecents bounds and the 32-zone
limit. Large piano/guitar presets are not reduced automatically. The all-zone
Ride in MuseScore additionally has release timecents above the current bound.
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

No External SoundFont was evaluated with a reference runtime beyond the
hi-hat fixture described in the listening guide. No real soundfont claim is
made for other Programs or environments.
