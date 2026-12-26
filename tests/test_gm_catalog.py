from __future__ import annotations

import importlib.util
import hashlib
import os
import unittest
from pathlib import Path

SCRIPT = Path(os.environ.get(
    "SF2_GM_CATALOG_SCRIPT",
    str(Path(__file__).parents[1] / "scripts" / "build-gm-catalog.py"),
))
SPEC = importlib.util.spec_from_file_location("build_gm_catalog", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
CATALOG = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CATALOG)


class GmNamesTest(unittest.TestCase):
    def test_all_melodic_programs_are_zero_based(self) -> None:
        self.assertEqual(len(CATALOG.NAMES), 128)
        self.assertEqual(CATALOG.NAMES[0], "Acoustic Grand Piano")
        self.assertEqual(CATALOG.NAMES[1], "Bright Acoustic Piano")
        self.assertEqual(CATALOG.NAMES[24], "Acoustic Guitar (nylon)")
        self.assertEqual(CATALOG.NAMES[26], "Electric Guitar (jazz)")
        self.assertEqual(CATALOG.NAMES[27], "Electric Guitar (clean)")
        self.assertEqual(CATALOG.NAMES[32], "Acoustic Bass")
        self.assertEqual(CATALOG.NAMES[48], "String Ensemble 1")
        self.assertEqual(CATALOG.NAMES[127], "Gunshot")
        self.assertEqual(
            hashlib.sha256("\0".join(CATALOG.NAMES).encode()).hexdigest(),
            "06420c8ff2b7dbbcef0884d8dacef2064c9ac72c1dbfd8369f8bb23873aa8df1",
        )

    def test_every_standard_percussion_note_35_through_81(self) -> None:
        expected = {
            35: "Acoustic Bass Drum", 36: "Bass Drum 1", 37: "Side Stick",
            38: "Acoustic Snare", 39: "Hand Clap", 40: "Electric Snare",
            41: "Low Floor Tom", 42: "Closed Hi-Hat", 43: "High Floor Tom",
            44: "Pedal Hi-Hat", 45: "Low Tom", 46: "Open Hi-Hat",
            47: "Low-Mid Tom", 48: "Hi-Mid Tom", 49: "Crash Cymbal 1",
            50: "High Tom", 51: "Ride Cymbal 1", 52: "Chinese Cymbal",
            53: "Ride Bell", 54: "Tambourine", 55: "Splash Cymbal",
            56: "Cowbell", 57: "Crash Cymbal 2", 58: "Vibraslap",
            59: "Ride Cymbal 2", 60: "Hi Bongo", 61: "Low Bongo",
            62: "Mute High Conga", 63: "Open High Conga", 64: "Low Conga",
            65: "High Timbale", 66: "Low Timbale", 67: "High Agogo",
            68: "Low Agogo", 69: "Cabasa", 70: "Maracas", 71: "Short Whistle",
            72: "Long Whistle", 73: "Short Guiro", 74: "Long Guiro",
            75: "Claves", 76: "High Wood Block", 77: "Low Wood Block",
            78: "Mute Cuica", 79: "Open Cuica", 80: "Mute Triangle",
            81: "Open Triangle",
        }
        self.assertEqual(CATALOG.DRUMS, expected)
        self.assertEqual(len(CATALOG.DRUMS), 47)


if __name__ == "__main__":
    unittest.main()
