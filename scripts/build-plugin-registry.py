#!/usr/bin/env python3
"""Build or validate a strict Functone Plugin Registry v1 bundle set."""

from __future__ import annotations

import hashlib
import json
import os
import re
import stat
import sys
from pathlib import Path, PurePosixPath

MAX_MANIFEST_BYTES = 64 * 1024
MAX_MODULE_BYTES = 32 * 1024 * 1024
MAX_REGISTRY_BYTES = 1024 * 1024
MAX_ENTRIES = 256
MAX_PATH_BYTES = 4096
ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}$")
VERSION_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
HASH_RE = re.compile(r"^[0-9a-fA-F]{64}$")


def no_duplicate_keys(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result: dict[str, object] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def read_manifest(bundle: Path) -> tuple[bytes, dict[str, object], Path, str, str]:
    root_stat = bundle.lstat()
    if not stat.S_ISDIR(root_stat.st_mode):
        raise ValueError(f"bundle is not a real directory: {bundle}")
    bundle = bundle.resolve(strict=True)
    for directory, subdirs, files in os.walk(bundle, followlinks=False):
        for child in [*subdirs, *files]:
            child_path = Path(directory) / child
            if stat.S_ISLNK(child_path.lstat().st_mode):
                raise ValueError(f"Bundle contains a symlink: {child_path}")
    manifest_path = bundle / "plugin.json"
    manifest_stat = manifest_path.lstat()
    if not stat.S_ISREG(manifest_stat.st_mode) or manifest_stat.st_size > MAX_MANIFEST_BYTES:
        raise ValueError("plugin.json must be a regular file no larger than 64 KiB")
    raw = manifest_path.read_bytes()
    manifest = json.loads(raw, object_pairs_hook=no_duplicate_keys)
    if not isinstance(manifest, dict):
        raise ValueError("plugin.json must contain a JSON object")
    required = {
        "manifest_version", "plugin_id", "plugin_version", "abi_version", "module",
        "sha256", "kind", "reproducibility", "audio", "parameters", "capabilities",
    }
    if set(manifest) != required:
        raise ValueError("plugin.json fields do not match the Host Manifest v1 schema")
    if type(manifest["manifest_version"]) is not int or manifest["manifest_version"] != 1 or type(manifest["abi_version"]) is not int or manifest["abi_version"] != 1:
        raise ValueError("only Manifest v1 / ABI v1 are accepted")
    plugin_id, version = manifest["plugin_id"], manifest["plugin_version"]
    if not isinstance(plugin_id, str) or not ID_RE.fullmatch(plugin_id):
        raise ValueError("invalid Functone Plugin ID")
    if not isinstance(version, str) or not VERSION_RE.fullmatch(version):
        raise ValueError("invalid Functone Plugin Version")
    if manifest["kind"] not in ("source", "effect"):
        raise ValueError("invalid Plugin kind")
    if manifest["reproducibility"] not in ("exact", "pure", "impure"):
        raise ValueError("invalid Plugin reproducibility")
    audio = manifest["audio"]
    if not isinstance(audio, dict) or set(audio) != {"inputs", "outputs"}:
        raise ValueError("invalid Audio Port declaration")
    port_ids: set[str] = set()
    for ports in (audio["inputs"], audio["outputs"]):
        if not isinstance(ports, list):
            raise ValueError("Audio Ports must be arrays")
        for port in ports:
            if not isinstance(port, dict) or set(port) != {"id", "channels"}:
                raise ValueError("invalid Audio Port fields")
            port_id, channels = port["id"], port["channels"]
            if not isinstance(port_id, str) or not ID_RE.fullmatch(port_id) or port_id in port_ids:
                raise ValueError("invalid or duplicate Audio Port ID")
            if not isinstance(channels, list) or not channels or any(type(c) is not int or c < 1 or c > 2 for c in channels):
                raise ValueError("invalid Audio Port Channel declaration")
            port_ids.add(port_id)
    parameters = manifest["parameters"]
    if not isinstance(parameters, list) or len(parameters) > 64:
        raise ValueError("Parameters must be an array containing no more than 64 entries")
    parameter_ids: set[str] = set()
    parameter_fields = {"id", "value_type", "required", "minimum", "maximum", "max_length", "default"}
    for parameter in parameters:
        if not isinstance(parameter, dict) or set(parameter) - parameter_fields or not {"id", "value_type", "required"}.issubset(parameter):
            raise ValueError("invalid Parameter schema fields")
        parameter_id = parameter["id"]
        if not isinstance(parameter_id, str) or not ID_RE.fullmatch(parameter_id) or parameter_id in parameter_ids:
            raise ValueError("invalid or duplicate Parameter ID")
        if parameter["value_type"] not in ("f64", "i64", "bool", "string") or type(parameter["required"]) is not bool:
            raise ValueError("invalid Parameter type or required flag")
        if parameter.get("max_length") is not None and (type(parameter["max_length"]) is not int or not 0 <= parameter["max_length"] <= 4096):
            raise ValueError("invalid Parameter string length limit")
        if parameter.get("minimum") is not None and type(parameter["minimum"]) not in (int, float):
            raise ValueError("invalid Parameter minimum")
        if parameter.get("maximum") is not None and type(parameter["maximum"]) not in (int, float):
            raise ValueError("invalid Parameter maximum")
        parameter_ids.add(parameter_id)
    capabilities = manifest["capabilities"]
    if not isinstance(capabilities, list) or any(not isinstance(item, str) for item in capabilities):
        raise ValueError("Capabilities must be an array of strings")
    module_name = manifest["module"]
    if not isinstance(module_name, str) or len(module_name.encode()) > MAX_PATH_BYTES:
        raise ValueError("invalid or overlong Module path")
    rel = PurePosixPath(module_name)
    if rel.is_absolute() or not rel.parts or any(part in ("", ".", "..") for part in rel.parts):
        raise ValueError("Module path must be a safe relative path")
    module_path = bundle
    for part in rel.parts:
        module_path = module_path / part
        item_stat = module_path.lstat()
        if stat.S_ISLNK(item_stat.st_mode):
            raise ValueError("Bundle Module path contains a symlink")
    module_stat = module_path.lstat()
    if not stat.S_ISREG(module_stat.st_mode) or module_stat.st_size == 0 or module_stat.st_size > MAX_MODULE_BYTES:
        raise ValueError("Module must be a non-empty regular file no larger than 32 MiB")
    declared_hash = manifest["sha256"]
    if not isinstance(declared_hash, str) or not HASH_RE.fullmatch(declared_hash):
        raise ValueError("invalid declared Module SHA-256")
    module_hash = hashlib.sha256(module_path.read_bytes()).hexdigest()
    if module_hash != declared_hash.lower():
        raise ValueError("Module SHA-256 does not match plugin.json")
    return raw, manifest, module_path, module_hash, hashlib.sha256(raw).hexdigest()


def validate_bundle(path: str) -> None:
    raw, manifest, module_path, module_hash, manifest_hash = read_manifest(Path(path))
    print(json.dumps({
        "plugin_id": manifest["plugin_id"],
        "plugin_version": manifest["plugin_version"],
        "manifest_bytes": len(raw),
        "module_bytes": module_path.stat().st_size,
        "module_sha256": module_hash,
        "manifest_sha256": manifest_hash,
    }, sort_keys=True))


def build_registry(output: str, paths: list[str]) -> None:
    if len(paths) > MAX_ENTRIES:
        raise ValueError(f"registry exceeds {MAX_ENTRIES} entries")
    entries: list[dict[str, str]] = []
    seen: set[tuple[str, str]] = set()
    for raw_path in paths:
        if len(os.fsencode(raw_path)) > MAX_PATH_BYTES:
            raise ValueError("Bundle path exceeds 4096 bytes")
        bundle = Path(raw_path)
        raw, manifest, _, module_hash, manifest_hash = read_manifest(bundle)
        del raw
        identity = (manifest["plugin_id"], manifest["plugin_version"])
        if identity in seen:
            raise ValueError(f"duplicate Plugin identity {identity[0]} v{identity[1]}")
        seen.add(identity)
        # Keep the lexical Store path in the Registry. It becomes a Nix Store
        # reference in this output and keeps the Bundle in the Registry closure.
        lexical = os.path.abspath(raw_path)
        if not lexical.startswith("/nix/store/"):
            raise ValueError("Registry Bundle paths must be below /nix/store")
        entries.append({
            "id": identity[0],
            "version": identity[1],
            "bundle": lexical,
            "module_sha256": module_hash,
            "manifest_sha256": manifest_hash,
        })
    entries.sort(key=lambda entry: (entry["id"], entry["version"]))
    data = (json.dumps({"registry_version": 1, "plugins": entries}, sort_keys=True, separators=(",", ":")) + "\n").encode()
    if len(data) > MAX_REGISTRY_BYTES:
        raise ValueError("generated Registry exceeds 1 MiB")
    target = Path(output)
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = target.with_name(target.name + ".tmp")
    with temporary.open("xb") as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, target)


def main(argv: list[str]) -> int:
    try:
        if len(argv) == 3 and argv[1] == "validate-bundle":
            validate_bundle(argv[2])
        elif len(argv) >= 3 and argv[1] == "build":
            build_registry(argv[2], argv[3:])
        else:
            raise ValueError("usage: build-plugin-registry.py validate-bundle BUNDLE | build OUTPUT BUNDLE...")
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"registry-builder: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
