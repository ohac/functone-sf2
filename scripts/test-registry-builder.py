#!/usr/bin/env python3
"""Small no-dependency security tests for the build-time Registry tool."""

from __future__ import annotations

import hashlib
import importlib.util
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(os.environ.get(
    "SF3_REGISTRY_BUILDER_SCRIPT",
    str(Path(__file__).with_name("build-plugin-registry.py")),
))
SPEC = importlib.util.spec_from_file_location("sf2_registry_builder", SCRIPT)
assert SPEC and SPEC.loader
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


def make_bundle(root: Path, plugin_id: str = "org.functone.test.sf3") -> Path:
    root.mkdir()
    module = b"\0asm\x01\0\0\0fixture"
    (root / "module.wasm").write_bytes(module)
    manifest = {
        "manifest_version": 1,
        "plugin_id": plugin_id,
        "plugin_version": "1.2.3",
        "abi_version": 1,
        "module": "module.wasm",
        "sha256": hashlib.sha256(module).hexdigest(),
        "kind": "source",
        "reproducibility": "impure",
        "audio": {"inputs": [], "outputs": [{"id": "audio", "channels": [1]}]},
        "parameters": [],
        "capabilities": ["source"],
    }
    (root / "plugin.json").write_text(json.dumps(manifest), encoding="utf-8")
    return root


class RegistryBuilderTests(unittest.TestCase):
    def test_valid_bundle_and_registry_are_deterministic(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            bundle = make_bundle(Path(temp) / "bundle")
            MODULE.validate_bundle(str(bundle))
            with patch.object(MODULE.os.path, "abspath", return_value="/nix/store/test-bundle/bundle"):
                one = Path(temp) / "one.json"
                two = Path(temp) / "two.json"
                MODULE.build_registry(str(one), [str(bundle)])
                MODULE.build_registry(str(two), [str(bundle)])
            self.assertEqual(one.read_bytes(), two.read_bytes())
            registry = json.loads(one.read_text(encoding="utf-8"))
            self.assertEqual(registry["registry_version"], 1)
            self.assertEqual(registry["plugins"][0]["bundle"], "/nix/store/test-bundle/bundle")

    def test_duplicate_manifest_keys_and_identity_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "bundle"
            make_bundle(root)
            manifest_path = root / "plugin.json"
            manifest_path.write_text('{"manifest_version":1,"manifest_version":1}', encoding="utf-8")
            with self.assertRaises(ValueError):
                MODULE.validate_bundle(str(root))
            first = make_bundle(Path(temp) / "first")
            second = make_bundle(Path(temp) / "second")
            with patch.object(MODULE.os.path, "abspath", return_value="/nix/store/test-bundle/bundle"):
                with self.assertRaisesRegex(ValueError, "duplicate Plugin identity"):
                    MODULE.build_registry(str(Path(temp) / "registry.json"), [str(first), str(second)])

    def test_hash_mismatch_and_symlink_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = make_bundle(Path(temp) / "bundle")
            (root / "module.wasm").write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                MODULE.validate_bundle(str(root))
            (root / "module.wasm").unlink()
            outside = Path(temp) / "outside.wasm"
            outside.write_bytes(b"module")
            (root / "module.wasm").symlink_to(outside)
            with self.assertRaisesRegex(ValueError, "symlink"):
                MODULE.validate_bundle(str(root))

    def test_module_path_traversal_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = make_bundle(Path(temp) / "bundle")
            manifest_path = root / "plugin.json"
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            manifest["module"] = "../outside.wasm"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "safe relative path"):
                MODULE.validate_bundle(str(root))


if __name__ == "__main__":
    unittest.main()
