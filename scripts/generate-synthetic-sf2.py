#!/usr/bin/env python3
"""Create a tiny self-authored SF2 fixture for Nix integration checks."""

from __future__ import annotations

import struct
import sys
from pathlib import Path


def chunk(kind: bytes, payload: bytes) -> bytes:
    result = kind + struct.pack("<I", len(payload)) + payload
    return result + (b"\0" if len(payload) & 1 else b"")


def list_chunk(kind: bytes, children: bytes) -> bytes:
    return chunk(b"LIST", kind + children)


def name(value: str, length: int = 20) -> bytes:
    encoded = value.encode("ascii")[:length]
    return encoded + bytes(length - len(encoded))


def record(fmt: str, *values: object) -> bytes:
    return struct.pack("<" + fmt, *values)


def make_sf2(variant: bool = False, multizone: bool = False, stereo: bool = False) -> bytes:
    info = b"".join([
        chunk(b"ifil", record("HH", 2, 1)),
        chunk(b"isng", b"EMU8000\0"),
        chunk(b"INAM", b"Functone synthetic drum fixture\0"),
    ])
    # Deterministic signed PCM with a short transient and low-level tail, plus
    # the guard samples required by the SF2 sample pool convention.
    left_pcm = [0, 12000 + int(variant), -9000, 6000, -4000, 2500, -1500, 900,
                -500, 300, -180, 100, -60, 30, -15, 0]
    right_pcm = [0, 9000, -7000, 4500, -3000, 1800, -1100, 600,
                 -300, 180, -100, 60, -30, 15, -8, 0]
    mono_pcm = [-500, 700, -900, 1100, -1300, 1500, -1700, 1900,
                -2100, 2300, -2500, 2700, -2900, 3100, -3300, 0]
    pcm = left_pcm + right_pcm + (mono_pcm if multizone else []) if stereo else left_pcm
    pcm += [0] * 46
    smpl = struct.pack("<" + "h" * len(pcm), *pcm)
    sdta = chunk(b"smpl", smpl)

    phdr = b"".join([
        record("20sHHHIII", name("Synthetic Piano"), 0, 0, 0, 0, 0, 0),
        record("20sHHHIII", name("Synthetic Ride"), 0, 128, 1, 0, 0, 0),
        record("20sHHHIII", name("Synthetic Clean Guitar"), 26, 0, 2, 0, 0, 0),
        record("20sHHHIII", name("EOP"), 0, 0, 3, 0, 0, 0),
    ])
    pbag = b"".join(record("HH", index, 0) for index in range(4))
    pmod = bytes(10)
    pgen = b"".join(record("HH", 41, 0) for _ in range(3))
    zone_count = 4 if multizone and stereo else 3 if multizone else 2 if stereo else 1
    inst = record("20sH", name("Synthetic Ride Instrument"), 0) + record("20sH", name("EOI"), zone_count)
    key_range = 51 | (52 << 8)
    if stereo:
        zones = [(51, 52, 1, 127, 0), (51, 52, 1, 127, 1)]
        if multizone:
            zones.extend([(51, 51, 1, 63, 2), (52, 52, 64, 127, 2)])
        zone_generators = []
        for zone_index, (key_lo, key_hi, velocity_lo, velocity_hi, sample_index) in enumerate(zones):
            records = [
                record("HH", 43, key_lo | (key_hi << 8)),
                record("HH", 44, velocity_lo | (velocity_hi << 8)),
            ]
            if multizone and zone_index == 3:
                records.append(record("HH", 0, 2))
                records.append(record("HH", 54, 1))
                records.append(record("HH", 34, -1200 & 0xFFFF))
            records.append(record("HH", 53, sample_index))
            zone_generators.append(b"".join(records))
        starts = [0]
        for records in zone_generators:
            starts.append(starts[-1] + len(records) // 4)
        ibag = b"".join(record("HH", start, 0) for start in starts)
        igen = b"".join(zone_generators)
    elif multizone:
        zones = [
            (51, 52, 1, 63),
            (51, 52, 1, 127),
            (51, 52, 64, 127),
        ]
        ibag = b"".join(record("HH", index * 3, 0) for index in range(len(zones) + 1))
        generators = []
        for key_lo, key_hi, velocity_lo, velocity_hi in zones:
            generators.extend([
                record("HH", 43, key_lo | (key_hi << 8)),
                record("HH", 44, velocity_lo | (velocity_hi << 8)),
                record("HH", 53, 0),
            ])
        igen = b"".join(generators)
    else:
        ibag = record("HH", 0, 0) + record("HH", 2, 0)
        igen = record("HH", 43, key_range) + record("HH", 53, 0)
    imod = bytes(10)
    if stereo:
        stereo_headers = [
            record("20sIIIIIBbHH", name("Synthetic Ride Left"), 0, 16, 0, 16, 48000, 51, 0, 1, 4),
            record("20sIIIIIBbHH", name("Synthetic Ride Right"), 16, 32, 16, 32, 48000, 51, 0, 0, 2),
        ]
        if multizone:
            stereo_headers.append(record("20sIIIIIBbHH", name("Synthetic Ride Mono Layer"), 32, 48, 36, 44, 48000, 51, 0, 0, 1))
        stereo_headers.append(
            record("20sIIIIIBbHH", name("EOS"), len(pcm), len(pcm), len(pcm), len(pcm), 48000, 0, 0, 0, 1)
        )
        shdr = b"".join(stereo_headers)
    else:
        shdr = b"".join([
            record("20sIIIIIBbHH", name("Synthetic Ride Sample"), 0, 16, 0, 16, 48000, 51, 0, 0, 1),
            record("20sIIIIIBbHH", name("EOS"), len(pcm), len(pcm), len(pcm), len(pcm), 48000, 0, 0, 0, 1),
        ])
    pdta = b"".join([
        chunk(b"phdr", phdr), chunk(b"pbag", pbag), chunk(b"pmod", pmod),
        chunk(b"pgen", pgen), chunk(b"inst", inst), chunk(b"ibag", ibag),
        chunk(b"imod", imod), chunk(b"igen", igen), chunk(b"shdr", shdr),
    ])
    body = b"sfbk" + list_chunk(b"INFO", info) + list_chunk(b"sdta", sdta) + list_chunk(b"pdta", pdta)
    return chunk(b"RIFF", body)


def main() -> int:
    if len(sys.argv) < 2 or any(arg not in ("--variant", "--multizone", "--stereo") for arg in sys.argv[2:]):
        print("usage: generate-synthetic-sf2.py OUTPUT.sf2 [--variant] [--multizone] [--stereo]", file=sys.stderr)
        return 2
    target = Path(sys.argv[1])
    target.write_bytes(make_sf2(
        "--variant" in sys.argv[2:], "--multizone" in sys.argv[2:], "--stereo" in sys.argv[2:]
    ))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
