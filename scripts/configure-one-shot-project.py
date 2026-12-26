#!/usr/bin/env python3
"""Fill the Plugin Identity in the public one-shot Project template."""

import argparse
import json
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("bundle", type=Path)
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    bundle = args.bundle
    if bundle.is_symlink() or not bundle.is_dir():
        raise SystemExit("bundle must be a real directory")
    manifest_path = bundle / "plugin.json"
    module_path = bundle / "module.wasm"
    if manifest_path.is_symlink() or module_path.is_symlink():
        raise SystemExit("bundle files must not be symlinks")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    provenance_path = bundle / "provenance.json"
    if provenance_path.is_symlink() or not provenance_path.is_file():
        raise SystemExit("bundle provenance.json must be a regular file")
    provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
    project = json.loads(
        Path(__file__).resolve().parents[1]
        .joinpath("examples/one-shot-project.template.json")
        .read_text(encoding="utf-8")
    )
    parameters = project["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]
    for key, value in (
        ("plugin_id", manifest["plugin_id"]),
        ("plugin_version", manifest["plugin_version"]),
        ("module_sha256", manifest["sha256"]),
    ):
        parameters[key] = {"kind": "literal", "value": value}
    selected_drum = provenance.get("selected_percussion_note")
    if selected_drum is not None:
        for note in project["sequences"]["plugin_notes"]["notes"]:
            note["pitch"] = {"kind": "degree", "value": str(selected_drum)}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(project, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
