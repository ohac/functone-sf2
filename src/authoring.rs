use crate::catalog::{CatalogEntry, PlayableZone};
use serde_json::{json, Value};
use std::{fs::OpenOptions, io::Write, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
struct TemplateChoice {
    key: u8,
    velocity: u8,
    gate_frames: u64,
    host_release_frames: u64,
    active_zone_count: usize,
    has_loop: bool,
    has_guest_envelope: bool,
}

fn midpoint(range: [u8; 2]) -> u8 {
    range[0] + (range[1] - range[0]) / 2
}

fn choose_template(entry: &CatalogEntry, zones: &[PlayableZone]) -> Result<TemplateChoice, String> {
    if zones.is_empty() {
        return Err("Catalog selection has no playable Zones".into());
    }
    let mut keys = Vec::new();
    let mut velocities = Vec::new();
    for zone in zones {
        keys.extend([
            zone.key_range[0],
            midpoint(zone.key_range),
            zone.key_range[1],
        ]);
        velocities.extend([
            zone.velocity_range[0].max(1),
            midpoint(zone.velocity_range).max(1),
            zone.velocity_range[1],
        ]);
    }
    if zones
        .iter()
        .any(|zone| zone.key_range[0] <= 60 && 60 <= zone.key_range[1])
    {
        keys.push(60);
    }
    if zones
        .iter()
        .any(|zone| zone.velocity_range[0] <= 96 && 96 <= zone.velocity_range[1])
    {
        velocities.push(96);
    }
    if let Some(drum) = entry.percussion_note {
        keys = vec![drum];
    }
    keys.sort_unstable();
    keys.dedup();
    velocities.sort_unstable();
    velocities.dedup();
    let mut choices = Vec::new();
    for key in keys {
        for velocity in &velocities {
            let active = zones
                .iter()
                .filter(|zone| {
                    zone.key_range[0] <= key
                        && key <= zone.key_range[1]
                        && zone.velocity_range[0] <= *velocity
                        && *velocity <= zone.velocity_range[1]
                })
                .collect::<Vec<_>>();
            if !active.is_empty() {
                choices.push((key, *velocity, active));
            }
        }
    }
    choices.sort_by(|left, right| {
        right
            .2
            .len()
            .cmp(&left.2.len())
            .then_with(|| left.0.abs_diff(60).cmp(&right.0.abs_diff(60)))
            .then_with(|| left.1.abs_diff(96).cmp(&right.1.abs_diff(96)))
            .then_with(|| left.0.cmp(&right.0))
            .then_with(|| left.1.cmp(&right.1))
    });
    let (key, velocity, active) = choices
        .into_iter()
        .next()
        .ok_or("Catalog selection has no audible Key/Velocity combination")?;
    if active.len() > entry.maximum_simultaneous_layers {
        return Err("Selection Plan simultaneous layers exceed the Catalog limit".into());
    }
    let has_loop = active.iter().any(|zone| zone.loop_mode != "no_loop");
    let has_guest_envelope = active.iter().any(|zone| zone.envelope_enabled);
    let sample_frames = active
        .iter()
        .map(|zone| {
            zone.effective_frames
                .checked_mul(48_000)
                .and_then(|value| value.checked_add(u64::from(zone.sample_rate - 1)))
                .map(|value| value / u64::from(zone.sample_rate))
                .ok_or("Sample frame conversion overflow")
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .max()
        .unwrap_or(1)
        .max(1);
    let gate_frames = if has_loop { 24_000 } else { sample_frames };
    let host_release_frames = if has_loop {
        let guest_release = active
            .iter()
            .filter(|zone| zone.envelope_enabled)
            .map(|zone| (zone.envelope[5] * 48_000.0).ceil() as u64)
            .max()
            .unwrap_or(0);
        guest_release.clamp(12_000, 48_000)
    } else {
        // The Host's explicit Voice Envelope requires a positive frame count.
        // One frame is effectively no extra release at the template's 48 kHz
        // rate, while keeping the generated Project structurally valid.
        1
    };
    Ok(TemplateChoice {
        key,
        velocity,
        gate_frames,
        host_release_frames,
        active_zone_count: active.len(),
        has_loop,
        has_guest_envelope,
    })
}

pub fn write_template(
    entry: &CatalogEntry,
    zones: &[PlayableZone],
    output: &Path,
) -> Result<(), String> {
    let mut project: Value =
        serde_json::from_str(include_str!("../examples/one-shot-project.template.json"))
            .map_err(|error| format!("invalid bundled Project template: {error}"))?;
    let choice = choose_template(entry, zones)?;
    let duration_numerator = choice.gate_frames;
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
        ["value"] = json!(choice.host_release_frames.to_string());
    let description = if choice.has_loop && choice.has_guest_envelope {
        "Starter template: the Plugin applies its SF2 Zone Volume Envelope; the Host release bounds a short loop audition, so looped Envelope levels are multiplied by both envelopes. Adjust after listening."
    } else if choice.has_loop {
        "Starter template: a looped Zone gets a 0.5 second Gate and a bounded Host release; adjust the note for the arrangement."
    } else if choice.has_guest_envelope {
        "Starter template: the Plugin applies its SF2 Zone Volume Envelope; Host Release is one frame to satisfy the Host envelope contract without adding a perceptible second release curve."
    } else {
        "Starter template: one-shot Sample length determines Gate; Host Release is one frame to satisfy the Host envelope contract."
    };
    project["metadata"]["description"] = json!(description);
    let notes = project["sequences"]["plugin_notes"]["notes"]
        .as_array_mut()
        .ok_or("bundled template has no note sequence")?;
    notes.clear();
    let duration = format!("{duration_numerator}/48000");
    notes.push(json!({"id":"catalog-note","start":"0/1","duration":duration,"gate":duration,"pitch":{"kind":"degree","value":choice.key.to_string()},"amplitude":f64::from(choice.velocity)/127.0}));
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
        let zones = vec![PlayableZone {
            zone_index: 0,
            key_range: [0, 127],
            velocity_range: [1, 127],
            effective_frames: 16,
            sample_rate: 48_000,
            loop_mode: "no_loop".into(),
            envelope_enabled: false,
            envelope: [0.0; 6],
        }];
        write_template(&entry, &zones, &path).unwrap();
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
        assert_eq!(
            project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]
                ["envelope_release_frames"]["value"],
            "1"
        );
        assert!(write_template(&entry, &zones, &path).is_err());
    }

    #[test]
    fn chooses_a_real_key_velocity_pair_and_maximizes_layers() {
        let entry = CatalogEntry {
            kind: "melodic_program".into(),
            gm_bank: 0,
            program_number: Some(0),
            percussion_note: None,
            display_name: "Piano".into(),
            soundfont_preset_name: "Piano".into(),
            soundfont_bank: 0,
            soundfont_program: 0,
            program_number_1_based: Some(1),
            plugin_id: "org.functone.sf2.test".into(),
            plugin_version: "0.1.0".into(),
            module_sha256: "a".repeat(64),
            manifest_sha256: "b".repeat(64),
            bundle_ref: "nix-store:/nix/store/aaaaaaaa-bundle".into(),
            key_ranges: vec![[40, 50], [70, 80]],
            velocity_ranges: vec![[1, 20], [90, 127]],
            zone_count: 2,
            maximum_simultaneous_layers: 1,
            module_bytes: 100,
            maximum_sample_frames_at_48khz: 100,
            playback_engine_version: "sf4-multizone-engine-1".into(),
            approximations: vec![],
            unsupported_features: vec![],
            loop_modes: vec!["no_loop".into()],
            envelope_supported: false,
            stereo_downmixed: false,
            plugin_source_usable: true,
            required_host_features: vec![],
            build_identity_sha256: "c".repeat(64),
            provenance_ref: "nix-store:/nix/store/aaaaaaaa-bundle/provenance.json".into(),
            provenance_sha256: "d".repeat(64),
        };
        let zones = vec![
            PlayableZone {
                zone_index: 0,
                key_range: [40, 50],
                velocity_range: [90, 127],
                effective_frames: 96,
                sample_rate: 48_000,
                loop_mode: "no_loop".into(),
                envelope_enabled: false,
                envelope: [0.0; 6],
            },
            PlayableZone {
                zone_index: 1,
                key_range: [70, 80],
                velocity_range: [1, 20],
                effective_frames: 192,
                sample_rate: 48_000,
                loop_mode: "no_loop".into(),
                envelope_enabled: false,
                envelope: [0.0; 6],
            },
        ];
        let choice = choose_template(&entry, &zones).unwrap();
        assert!(zones.iter().any(|z| z.key_range[0] <= choice.key
            && choice.key <= z.key_range[1]
            && z.velocity_range[0] <= choice.velocity
            && choice.velocity <= z.velocity_range[1]));
        assert_eq!(choice.active_zone_count, 1);
        assert_eq!(choice.gate_frames, 96);
        assert_eq!(choice.host_release_frames, 1);
    }

    #[test]
    fn loop_gate_is_bounded_and_guest_envelope_release_is_reported() {
        let entry = CatalogEntry {
            kind: "melodic_program".into(),
            gm_bank: 0,
            program_number: Some(0),
            percussion_note: None,
            display_name: "Piano".into(),
            soundfont_preset_name: "Piano".into(),
            soundfont_bank: 0,
            soundfont_program: 0,
            program_number_1_based: Some(1),
            plugin_id: "org.functone.sf2.test".into(),
            plugin_version: "0.1.0".into(),
            module_sha256: "a".repeat(64),
            manifest_sha256: "b".repeat(64),
            bundle_ref: "nix-store:/nix/store/aaaaaaaa-bundle".into(),
            key_ranges: vec![[60, 60]],
            velocity_ranges: vec![[1, 127]],
            zone_count: 1,
            maximum_simultaneous_layers: 1,
            module_bytes: 100,
            maximum_sample_frames_at_48khz: 500_000,
            playback_engine_version: "sf4-multizone-engine-1".into(),
            approximations: vec![],
            unsupported_features: vec![],
            loop_modes: vec!["continuous_loop".into()],
            envelope_supported: true,
            stereo_downmixed: false,
            plugin_source_usable: true,
            required_host_features: vec![],
            build_identity_sha256: "c".repeat(64),
            provenance_ref: "nix-store:/nix/store/aaaaaaaa-bundle/provenance.json".into(),
            provenance_sha256: "d".repeat(64),
        };
        let zones = vec![PlayableZone {
            zone_index: 0,
            key_range: [60, 60],
            velocity_range: [1, 127],
            effective_frames: 500_000,
            sample_rate: 48_000,
            loop_mode: "continuous_loop".into(),
            envelope_enabled: true,
            envelope: [0.0, 0.01, 0.0, 0.0, 0.0, 0.75],
        }];
        let choice = choose_template(&entry, &zones).unwrap();
        assert_eq!(choice.gate_frames, 24_000);
        assert_eq!(choice.host_release_frames, 36_000);
        assert!(choice.has_guest_envelope && choice.has_loop);
    }
}
