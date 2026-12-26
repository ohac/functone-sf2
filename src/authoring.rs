use crate::catalog::CatalogEntry;
use serde_json::{json, Value};
use std::{fs::OpenOptions, io::Write, path::Path};

pub fn write_template(entry: &CatalogEntry, output: &Path) -> Result<(), String> {
    let mut project: Value =
        serde_json::from_str(include_str!("../examples/one-shot-project.template.json"))
            .map_err(|error| format!("invalid bundled Project template: {error}"))?;
    let key_range = entry.key_ranges.first().copied().unwrap_or([60, 60]);
    let note_key = entry
        .percussion_note
        .unwrap_or((u16::from(key_range[0]) + u16::from(key_range[1])).div_ceil(2) as u8);
    let velocity_range = entry.velocity_ranges.first().copied().unwrap_or([1, 127]);
    let velocity = (u16::from(velocity_range[0]) + u16::from(velocity_range[1])) as f64 / 254.0;
    if let Some(drum) = entry.percussion_note {
        if !entry
            .key_ranges
            .iter()
            .any(|range| range[0] <= drum && drum <= range[1])
        {
            return Err(format!(
                "Catalog Drum Note {drum} is outside its Plugin Key Ranges"
            ));
        }
    }
    let duration_numerator = entry.maximum_sample_frames_at_48khz.saturating_mul(2);
    let plugin = project["graphs"]["plugin_voice"]["nodes"]["plugin"]
        .as_object_mut()
        .ok_or("bundled Project template has no plugin node")?;
    plugin
        .get_mut("parameters")
        .ok_or("bundled plugin node has no parameters")?["plugin_id"]["value"] =
        json!(entry.plugin_id);
    plugin["parameters"]["plugin_version"]["value"] = json!(entry.plugin_version);
    plugin["parameters"]["module_sha256"]["value"] = json!(entry.module_sha256);
    let nodes = project["graphs"]["plugin_voice"]["nodes"]
        .as_object_mut()
        .unwrap();
    nodes.retain(|id, _| id == "plugin");
    project["graphs"]["plugin_voice"]["outputs"]["audio"]["source"]["node"] = json!("plugin");
    project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]["envelope_attack_frames"]
        ["value"] = json!("1");
    project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]["envelope_release_frames"]
        ["value"] = json!("48000");
    let notes = project["sequences"]["plugin_notes"]["notes"]
        .as_array_mut()
        .ok_or("bundled template has no note sequence")?;
    notes.clear();
    let duration = format!("{duration_numerator}/48000");
    notes.push(json!({"id":"catalog-note","start":"0/1","duration":duration,"gate":duration,"pitch":{"kind":"degree","value":note_key.to_string()},"amplitude":velocity}));
    let sequence_length_numerator = duration_numerator.saturating_add(96_000);
    project["sequences"]["plugin_notes"]["length"] =
        json!(format!("{sequence_length_numerator}/48000"));
    let bytes = serde_json::to_vec_pretty(&project).map_err(|error| error.to_string())?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|error| {
            format!(
                "cannot create Project without overwriting {}: {error}",
                output.display()
            )
        })?;
    file.write_all(&bytes)
        .map_err(|error| format!("cannot write Project: {error}"))?;
    file.write_all(b"\n")
        .map_err(|error| format!("cannot finish Project: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::CatalogEntry;
    #[test]
    fn project_contains_exact_catalog_identity_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.json");
        let entry = CatalogEntry {
            kind: "melodic_program".into(),
            gm_bank: 0,
            program_number: Some(26),
            percussion_note: None,
            display_name: "Guitar".into(),
            soundfont_preset_name: "Synthetic Guitar".into(),
            soundfont_bank: 0,
            soundfont_program: 26,
            program_number_1_based: Some(27),
            plugin_id: "org.functone.sf2.fixture".into(),
            plugin_version: "0.1.0".into(),
            module_sha256: "a".repeat(64),
            manifest_sha256: "b".repeat(64),
            bundle_ref: "nix-store:/nix/store/aaaaaaaa-bundle".into(),
            key_ranges: vec![[0, 127]],
            velocity_ranges: vec![[0, 127]],
            zone_count: 1,
            maximum_simultaneous_layers: 1,
            module_bytes: 100,
            maximum_sample_frames_at_48khz: 16,
            playback_engine_version: "sf4-zone-engine-1".into(),
            approximations: vec![],
            unsupported_features: vec![],
            loop_modes: vec!["no_loop".into()],
            envelope_supported: true,
            stereo_downmixed: false,
            plugin_source_usable: true,
            required_host_features: vec!["plugin-wasmtime".into()],
            build_identity_sha256: "c".repeat(64),
            provenance_ref: "nix-store:/nix/store/aaaaaaaa-bundle/provenance.json".into(),
            provenance_sha256: "d".repeat(64),
        };
        write_template(&entry, &path).unwrap();
        let project: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            project["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]["plugin_id"]
                ["value"],
            entry.plugin_id
        );
        assert_eq!(
            project["graphs"]["plugin_voice"]["nodes"]
                .as_object()
                .unwrap()
                .len(),
            1
        );
        assert!(write_template(&entry, &path).is_err());
    }
}
