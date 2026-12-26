use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path, PathBuf},
};

pub const CATALOG_SCHEMA_VERSION: u32 = 1;
const MAX_CATALOG_BYTES: u64 = 1024 * 1024;
const MAX_CATALOG_ENTRIES: usize = 256;
const MAX_CATALOG_ZONES_PER_SELECTION: usize = 512;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub catalog_schema_version: u32,
    pub catalog_kind: String,
    pub source_soundfont_sha256: String,
    pub extraction_profile_version: u32,
    pub compiler_version: String,
    pub entries: Vec<CatalogEntry>,
    pub skipped_selections: Vec<SkippedSelection>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogEntry {
    pub kind: String,
    pub gm_bank: u16,
    pub program_number: Option<u8>,
    pub percussion_note: Option<u8>,
    pub display_name: String,
    pub soundfont_preset_name: String,
    pub soundfont_bank: u16,
    pub soundfont_program: u8,
    pub program_number_1_based: Option<u8>,
    pub plugin_id: String,
    pub plugin_version: String,
    pub module_sha256: String,
    pub manifest_sha256: String,
    pub bundle_ref: String,
    pub key_ranges: Vec<[u8; 2]>,
    pub velocity_ranges: Vec<[u8; 2]>,
    pub zone_count: usize,
    pub maximum_simultaneous_layers: usize,
    pub module_bytes: u64,
    pub maximum_sample_frames_at_48khz: u64,
    pub playback_engine_version: String,
    pub approximations: Vec<String>,
    pub unsupported_features: Vec<String>,
    pub loop_modes: Vec<String>,
    pub envelope_supported: bool,
    pub stereo_downmixed: bool,
    pub plugin_source_usable: bool,
    pub required_host_features: Vec<String>,
    pub build_identity_sha256: String,
    pub provenance_ref: String,
    pub provenance_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkippedSelection {
    pub kind: String,
    pub gm_number: u8,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayableZone {
    pub zone_index: usize,
    pub key_range: [u8; 2],
    pub velocity_range: [u8; 2],
    pub effective_frames: u64,
    pub sample_rate: u32,
    pub loop_mode: String,
    pub envelope_enabled: bool,
    pub envelope: [f64; 6],
}

#[derive(Debug, Deserialize)]
struct BundleManifest {
    manifest_version: u32,
    plugin_id: String,
    plugin_version: String,
    abi_version: u32,
    module: String,
    sha256: String,
    kind: String,
}

pub fn load(path: &Path) -> Result<Catalog, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("cannot inspect GM Catalog: {error}"))?;
    if !metadata.is_file() {
        return Err("GM Catalog must be a regular file".into());
    }
    if metadata.len() > MAX_CATALOG_BYTES {
        return Err("GM Catalog exceeds the 1 MiB size limit".into());
    }
    let bytes = fs::read(path).map_err(|error| format!("cannot read GM Catalog: {error}"))?;
    let mut deserializer = serde_json::Deserializer::from_slice(&bytes);
    let _: NoDuplicateValue = serde::Deserialize::deserialize(&mut deserializer)
        .map_err(|error| format!("invalid GM Catalog JSON: {error}"))?;
    deserializer
        .end()
        .map_err(|error| format!("invalid GM Catalog JSON: {error}"))?;
    let catalog: Catalog = serde_json::from_slice(&bytes)
        .map_err(|error| format!("invalid GM Catalog JSON: {error}"))?;
    validate(&catalog)?;
    Ok(catalog)
}

struct NoDuplicateValue;
impl<'de> Deserialize<'de> for NoDuplicateValue {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Check;
        impl<'de> Visitor<'de> for Check {
            type Value = NoDuplicateValue;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON without duplicate object keys")
            }
            fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_string<E: serde::de::Error>(self, _: String) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(NoDuplicateValue)
            }
            fn visit_some<D: serde::Deserializer<'de>>(
                self,
                d: D,
            ) -> Result<Self::Value, D::Error> {
                Deserialize::deserialize(d)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<NoDuplicateValue>()?.is_some() {}
                Ok(NoDuplicateValue)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut keys = BTreeSet::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !keys.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!(
                            "duplicate JSON key {key:?}"
                        )));
                    }
                    map.next_value::<NoDuplicateValue>()?;
                }
                Ok(NoDuplicateValue)
            }
        }
        deserializer.deserialize_any(Check)
    }
}

pub fn validate(catalog: &Catalog) -> Result<(), String> {
    if catalog.catalog_schema_version != CATALOG_SCHEMA_VERSION {
        return Err(format!(
            "unsupported GM Catalog Schema Version {}",
            catalog.catalog_schema_version
        ));
    }
    if !matches!(catalog.catalog_kind.as_str(), "portable" | "deployment") {
        return Err("catalog_kind must be portable or deployment".into());
    }
    validate_hash(&catalog.source_soundfont_sha256, "source SoundFont")?;
    if catalog.compiler_version.is_empty() || catalog.extraction_profile_version == 0 {
        return Err("Catalog Compiler and Extraction Profile versions are required".into());
    }
    if catalog.entries.len() > MAX_CATALOG_ENTRIES {
        return Err("GM Catalog exceeds the 256 entry limit".into());
    }
    let mut assignments = BTreeSet::new();
    let mut identities = BTreeSet::new();
    for entry in &catalog.entries {
        let assignment = match entry.kind.as_str() {
            "melodic_program" => {
                let program = entry
                    .program_number
                    .ok_or("melodic Catalog entry is missing program_number")?;
                if entry.percussion_note.is_some() || program > 127 {
                    return Err("melodic Catalog entry has an invalid GM assignment".into());
                }
                if entry.program_number_1_based != Some(program + 1) {
                    return Err("melodic Catalog 1-based display Program is inconsistent".into());
                }
                if entry.gm_bank != 0 || entry.soundfont_program != program {
                    return Err(
                        "melodic GM Bank/Program must map to SoundFont Bank/Program metadata"
                            .into(),
                    );
                }
                format!("p:{}:{program}", entry.gm_bank)
            }
            "percussion_note" => {
                let note = entry
                    .percussion_note
                    .ok_or("percussion Catalog entry is missing percussion_note")?;
                if entry.program_number.is_some() || note > 127 {
                    return Err("percussion Catalog entry has an invalid GM assignment".into());
                }
                if entry.program_number_1_based.is_some() {
                    return Err("percussion Catalog entry must not include a melodic Program display number".into());
                }
                if entry.gm_bank != 128 {
                    return Err("GM percussion Catalog entries must use Bank 128".into());
                }
                format!("d:{}:{note}", entry.gm_bank)
            }
            _ => {
                return Err("Catalog entry kind must be melodic_program or percussion_note".into())
            }
        };
        if !assignments.insert(assignment) {
            return Err("GM Catalog contains a duplicate GM assignment".into());
        }
        if !identities.insert((entry.plugin_id.clone(), entry.plugin_version.clone())) {
            return Err("GM Catalog contains a duplicate Plugin ID/Version identity".into());
        }
        if entry.display_name.is_empty()
            || entry.soundfont_preset_name.is_empty()
            || entry.soundfont_program > 127
            || entry.zone_count == 0
            || entry.zone_count > MAX_CATALOG_ZONES_PER_SELECTION
            || entry.maximum_simultaneous_layers == 0
            || entry.maximum_simultaneous_layers > 8
            || entry.maximum_simultaneous_layers > entry.zone_count
            || entry.module_bytes == 0
            || entry.module_bytes > 32 * 1024 * 1024
            || entry.maximum_sample_frames_at_48khz == 0
            || !entry.plugin_source_usable
        {
            return Err("Catalog entry has invalid name, Program, Zone, or Layer metadata".into());
        }
        validate_id(&entry.plugin_id)?;
        if !entry
            .plugin_version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            || entry.plugin_version.split('.').count() != 3
        {
            return Err("Catalog Plugin Version must be a numeric three-part version".into());
        }
        if entry.approximations.len() > 128
            || entry.unsupported_features.len() > 128
            || entry
                .approximations
                .iter()
                .chain(&entry.unsupported_features)
                .any(|s| s.len() > 512)
        {
            return Err("Catalog feature/approximation metadata exceeds its bounds".into());
        }
        for (value, label) in [
            (&entry.module_sha256, "Module"),
            (&entry.manifest_sha256, "Manifest"),
            (&entry.build_identity_sha256, "Build Identity"),
            (&entry.provenance_sha256, "Provenance"),
        ] {
            validate_hash(value, label)?;
        }
        validate_ranges(&entry.key_ranges, "Key")?;
        validate_ranges(&entry.velocity_ranges, "Velocity")?;
        if entry.key_ranges.is_empty()
            || entry.velocity_ranges.is_empty()
            || entry.key_ranges.len() > MAX_CATALOG_ZONES_PER_SELECTION
            || entry.velocity_ranges.len() > MAX_CATALOG_ZONES_PER_SELECTION
        {
            return Err("Catalog entry must declare Key and Velocity ranges".into());
        }
        validate_reference(catalog.catalog_kind.as_str(), &entry.bundle_ref, "Bundle")?;
        validate_reference(
            catalog.catalog_kind.as_str(),
            &entry.provenance_ref,
            "Provenance",
        )?;
    }
    if !catalog
        .entries
        .windows(2)
        .all(|pair| entry_key(&pair[0]) < entry_key(&pair[1]))
    {
        return Err("GM Catalog entries are duplicated or not in deterministic order".into());
    }
    for skipped in &catalog.skipped_selections {
        if !matches!(skipped.kind.as_str(), "melodic_program" | "percussion_note")
            || skipped.gm_number > 127
            || skipped.reason.is_empty()
        {
            return Err("Skipped Selection report contains an invalid record".into());
        }
    }
    Ok(())
}

fn entry_key(entry: &CatalogEntry) -> (u8, u16, u8, String) {
    match entry.kind.as_str() {
        "melodic_program" => (
            0,
            entry.gm_bank,
            entry.program_number.unwrap_or(0),
            String::new(),
        ),
        _ => (
            1,
            entry.gm_bank,
            entry.percussion_note.unwrap_or(0),
            String::new(),
        ),
    }
}

fn validate_ranges(ranges: &[[u8; 2]], label: &str) -> Result<(), String> {
    if ranges.iter().any(|range| range[0] > range[1]) {
        return Err(format!("Catalog contains an invalid {label} Range"));
    }
    Ok(())
}

fn validate_id(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 64
        || !value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
        })
    {
        return Err("Catalog Plugin ID is invalid".into());
    }
    Ok(())
}

fn validate_hash(value: &str, label: &str) -> Result<(), String> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(format!(
            "{label} SHA-256 must be 64 lowercase hexadecimal characters"
        ));
    }
    Ok(())
}

fn validate_reference(kind: &str, reference: &str, label: &str) -> Result<(), String> {
    if reference.len() > 4096 {
        return Err(format!(
            "Catalog {label} reference exceeds the 4096-byte path limit"
        ));
    }
    if kind == "portable" {
        if reference.starts_with("content:sha256:") && reference.len() == 79 {
            return validate_hash(&reference[15..], label);
        }
        return Err(format!(
            "Portable Catalog {label} reference must be content:sha256:<hash>"
        ));
    }
    let path = reference
        .strip_prefix("nix-store:")
        .ok_or_else(|| format!("Deployment Catalog {label} reference must use nix-store:"))?;
    let path = Path::new(path);
    if !path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::CurDir | Component::Prefix(_)
            )
        })
        || !path.starts_with("/nix/store")
    {
        return Err(format!(
            "Deployment Catalog {label} reference is not a safe Nix Store path"
        ));
    }
    Ok(())
}

pub fn verify(catalog: &Catalog) -> Result<(), String> {
    validate(catalog)?;
    if catalog.catalog_kind == "portable" {
        return Ok(());
    }
    for entry in &catalog.entries {
        let bundle = PathBuf::from(entry.bundle_ref.strip_prefix("nix-store:").unwrap());
        verify_bundle(&bundle, entry, &catalog.source_soundfont_sha256)?;
    }
    Ok(())
}

pub fn playable_zones(
    catalog: &Catalog,
    entry: &CatalogEntry,
) -> Result<Vec<PlayableZone>, String> {
    if catalog.catalog_kind != "deployment" {
        return Err(
            "Project template needs a Deployment Catalog with a verifiable Bundle plan".into(),
        );
    }
    let bundle = PathBuf::from(
        entry
            .bundle_ref
            .strip_prefix("nix-store:")
            .ok_or("Deployment Catalog Bundle reference must use nix-store:")?,
    );
    verify_bundle(&bundle, entry, &catalog.source_soundfont_sha256)?;
    let plan_path = bundle
        .parent()
        .ok_or("Catalog Bundle path has no parent Build output")?
        .join("selection-plan.json");
    let metadata = fs::symlink_metadata(&plan_path)
        .map_err(|error| format!("cannot inspect selection Plan: {error}"))?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > MAX_CATALOG_BYTES
    {
        return Err("selection-plan.json must be a regular file no larger than 1 MiB".into());
    }
    let bytes =
        fs::read(&plan_path).map_err(|error| format!("cannot read selection Plan: {error}"))?;
    let plan = parse_unique_json(&bytes, "selection Plan")?;
    let provenance_bytes = fs::read(bundle.join("provenance.json"))
        .map_err(|error| format!("cannot read Plugin Provenance: {error}"))?;
    let provenance = parse_unique_json(&provenance_bytes, "Plugin Provenance")?;
    if plan.get("plugin_id").and_then(serde_json::Value::as_str) != Some(entry.plugin_id.as_str())
        || plan
            .get("plugin_build_identity_sha256")
            .and_then(serde_json::Value::as_str)
            != Some(entry.build_identity_sha256.as_str())
        || plan
            .get("selection_identity_sha256")
            .and_then(serde_json::Value::as_str)
            != provenance
                .get("selection_identity_sha256")
                .and_then(serde_json::Value::as_str)
    {
        return Err("Catalog entry and selection Plan Build Identity mismatch".into());
    }
    let zones = match plan
        .get("zone_ranges")
        .and_then(serde_json::Value::as_array)
    {
        Some(zones) => zones,
        None if entry.zone_count == 1
            && entry.key_ranges.len() == 1
            && entry.velocity_ranges.len() == 1 =>
        {
            return Ok(vec![PlayableZone {
                zone_index: 0,
                key_range: entry.key_ranges[0],
                velocity_range: entry.velocity_ranges[0],
                effective_frames: entry.maximum_sample_frames_at_48khz,
                sample_rate: 48_000,
                loop_mode: entry
                    .loop_modes
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "no_loop".into()),
                envelope_enabled: entry.envelope_supported,
                envelope: [0.0; 6],
            }]);
        }
        None => return Err("multi-Zone Catalog entry has no correlated Key/Velocity Plan".into()),
    };
    if zones.is_empty()
        || zones.len() > MAX_CATALOG_ZONES_PER_SELECTION
        || zones.len() != entry.zone_count
    {
        return Err("selection Plan Zone count does not match the Catalog entry".into());
    }
    let mut result = Vec::with_capacity(zones.len());
    for zone in zones {
        let zone_index = zone
            .get("zone_index")
            .and_then(serde_json::Value::as_u64)
            .ok_or("selection Plan Zone index is invalid")? as usize;
        let key_range = json_range(zone.get("key_range"), "Key")?;
        let velocity_range = json_range(zone.get("velocity_range"), "Velocity")?;
        let effective_frames = zone
            .get("effective_frames")
            .and_then(serde_json::Value::as_u64)
            .filter(|value| *value > 0)
            .ok_or("selection Plan effective Sample length is invalid")?;
        let sample_rate = zone
            .get("sample_rate")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| *value > 0)
            .ok_or("selection Plan Sample Rate is invalid")?;
        let loop_mode = zone
            .get("loop_mode")
            .and_then(serde_json::Value::as_str)
            .ok_or("selection Plan Loop Mode is invalid")?
            .to_owned();
        if !matches!(
            loop_mode.as_str(),
            "no_loop" | "continuous_loop" | "loop_until_release"
        ) {
            return Err("selection Plan contains an unknown Loop Mode".into());
        }
        let envelope_enabled = zone
            .get("envelope_enabled")
            .and_then(serde_json::Value::as_bool)
            .ok_or("selection Plan Envelope flag is invalid")?;
        let envelope =
            if let Some(values) = zone.get("envelope").and_then(serde_json::Value::as_array) {
                if values.len() != 6 {
                    return Err("selection Plan Envelope must have six values".into());
                }
                let mut parsed = [0.0; 6];
                for (index, value) in values.iter().enumerate() {
                    parsed[index] = value
                        .as_f64()
                        .filter(|number| number.is_finite())
                        .ok_or("selection Plan Envelope contains a non-finite value")?;
                }
                if parsed[..5].iter().any(|number| *number < 0.0) || parsed[5] < 0.0 {
                    return Err("selection Plan Envelope contains a negative duration".into());
                }
                parsed
            } else {
                [0.0; 6]
            };
        result.push(PlayableZone {
            zone_index,
            key_range,
            velocity_range,
            effective_frames,
            sample_rate,
            loop_mode,
            envelope_enabled,
            envelope,
        });
    }
    result.sort_by_key(|zone| zone.zone_index);
    if result
        .iter()
        .enumerate()
        .any(|(expected, zone)| zone.zone_index != expected)
    {
        return Err("selection Plan Zone indices must be unique and contiguous".into());
    }
    let mut keys = result.iter().map(|zone| zone.key_range).collect::<Vec<_>>();
    let mut velocities = result
        .iter()
        .map(|zone| zone.velocity_range)
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    velocities.sort();
    velocities.dedup();
    if keys != entry.key_ranges || velocities != entry.velocity_ranges {
        return Err(
            "Catalog Key/Velocity ranges disagree with the correlated selection Plan".into(),
        );
    }
    Ok(result)
}

fn json_range(value: Option<&serde_json::Value>, label: &str) -> Result<[u8; 2], String> {
    let values = value
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("selection Plan {label} range is invalid"))?;
    if values.len() != 2 {
        return Err(format!(
            "selection Plan {label} range must have two endpoints"
        ));
    }
    let low = values[0]
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(|| format!("selection Plan {label} lower bound is invalid"))?;
    let high = values[1]
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(|| format!("selection Plan {label} upper bound is invalid"))?;
    if low > high {
        return Err(format!("selection Plan {label} range is reversed"));
    }
    Ok([low, high])
}

fn parse_unique_json(bytes: &[u8], label: &str) -> Result<serde_json::Value, String> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let _: NoDuplicateValue = serde::Deserialize::deserialize(&mut deserializer)
        .map_err(|error| format!("invalid {label} JSON: {error}"))?;
    deserializer
        .end()
        .map_err(|error| format!("invalid {label} JSON: {error}"))?;
    serde_json::from_slice(bytes).map_err(|error| format!("invalid {label} JSON: {error}"))
}

fn verify_bundle(bundle: &Path, entry: &CatalogEntry, source_hash: &str) -> Result<(), String> {
    let metadata = fs::symlink_metadata(bundle)
        .map_err(|error| format!("cannot inspect Bundle {}: {error}", bundle.display()))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(format!(
            "Bundle {} must be a real directory",
            bundle.display()
        ));
    }
    let manifest_path = safe_bundle_file(bundle, "plugin.json")?;
    let module_path = safe_bundle_file(bundle, "module.wasm")?;
    let manifest_bytes = read_limited(&manifest_path, 1024 * 1024, "Plugin Manifest")?;
    if sha256(&manifest_bytes) != entry.manifest_sha256 {
        return Err(format!(
            "Plugin {} Manifest SHA-256 mismatch",
            entry.plugin_id
        ));
    }
    let mut manifest_parser = serde_json::Deserializer::from_slice(&manifest_bytes);
    let _: NoDuplicateValue = serde::Deserialize::deserialize(&mut manifest_parser)
        .map_err(|error| format!("invalid Plugin Manifest JSON: {error}"))?;
    manifest_parser
        .end()
        .map_err(|error| format!("invalid Plugin Manifest JSON: {error}"))?;
    let manifest_value: serde_json::Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| format!("invalid Plugin Manifest: {error}"))?;
    let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| format!("invalid Plugin Manifest: {error}"))?;
    if manifest.manifest_version != 1
        || manifest.abi_version != 1
        || manifest.plugin_id != entry.plugin_id
        || manifest.plugin_version != entry.plugin_version
        || manifest.kind != "source"
        || manifest.module != "module.wasm"
        || manifest.sha256 != entry.module_sha256
    {
        return Err(format!(
            "Plugin {} Manifest identity mismatch",
            entry.plugin_id
        ));
    }
    let audio = manifest_value
        .get("audio")
        .ok_or("Plugin Manifest is missing audio ports")?;
    if audio
        .get("inputs")
        .and_then(serde_json::Value::as_array)
        .is_none_or(|ports| !ports.is_empty())
        || audio
            .get("outputs")
            .and_then(serde_json::Value::as_array)
            .is_none_or(|ports| {
                ports.len() != 1
                    || ports[0]
                        .get("channels")
                        .and_then(serde_json::Value::as_array)
                        .is_none_or(|channels| {
                            !channels.iter().any(|channel| channel.as_u64() == Some(1))
                        })
            })
    {
        return Err(format!(
            "Plugin {} must expose one mono Source output and no inputs",
            entry.plugin_id
        ));
    }
    let module_bytes = read_limited(&module_path, 32 * 1024 * 1024, "Plugin Module")?;
    if sha256(&module_bytes) != entry.module_sha256 {
        return Err(format!(
            "Plugin {} Module SHA-256 mismatch",
            entry.plugin_id
        ));
    }
    let provenance_path = PathBuf::from(entry.provenance_ref.strip_prefix("nix-store:").unwrap());
    if provenance_path.parent() != Some(bundle) {
        return Err("Catalog Provenance reference escapes its Bundle".into());
    }
    let provenance = safe_bundle_file(bundle, "provenance.json")?;
    let bytes = read_limited(&provenance, 1024 * 1024, "Plugin Provenance")?;
    if sha256(&bytes) != entry.provenance_sha256 {
        return Err(format!(
            "Plugin {} Provenance SHA-256 mismatch",
            entry.plugin_id
        ));
    }
    let data = parse_unique_json(&bytes, "Plugin Provenance")?;
    let provenance_kind = data
        .get("selection_kind")
        .and_then(serde_json::Value::as_str);
    let expected_kind = if entry.kind == "melodic_program" {
        "melodic_program"
    } else {
        "percussion_note"
    };
    if data
        .get("source_sf2_sha256")
        .and_then(serde_json::Value::as_str)
        != Some(source_hash)
        || data
            .get("plugin_build_identity_sha256")
            .and_then(serde_json::Value::as_str)
            != Some(entry.build_identity_sha256.as_str())
        || data
            .get("module_sha256")
            .and_then(serde_json::Value::as_str)
            != Some(entry.module_sha256.as_str())
        || data
            .get("manifest_sha256")
            .and_then(serde_json::Value::as_str)
            != Some(entry.manifest_sha256.as_str())
        || data.get("plugin_id").and_then(serde_json::Value::as_str)
            != Some(entry.plugin_id.as_str())
        || data
            .get("plugin_version")
            .and_then(serde_json::Value::as_str)
            != Some(entry.plugin_version.as_str())
        || data
            .get("selection_name")
            .and_then(serde_json::Value::as_str)
            != Some(entry.soundfont_preset_name.as_str())
        || provenance_kind != Some(expected_kind)
        || data
            .get("selection_bank")
            .and_then(serde_json::Value::as_u64)
            != Some(u64::from(entry.soundfont_bank))
        || data
            .get("selection_program")
            .and_then(serde_json::Value::as_u64)
            != Some(u64::from(entry.soundfont_program))
    {
        return Err(format!(
            "Plugin {} Provenance does not match Catalog source, selection, or identities",
            entry.plugin_id
        ));
    }
    if entry.kind == "melodic_program" && entry.program_number != Some(entry.soundfont_program) {
        return Err("GM Program number and SoundFont Program number disagree".into());
    }
    if entry.kind == "percussion_note"
        && data
            .get("selected_percussion_note")
            .and_then(serde_json::Value::as_u64)
            != entry.percussion_note.map(u64::from)
    {
        return Err("GM Percussion Note and SoundFont Selection disagree".into());
    }
    Ok(())
}

fn safe_bundle_file(bundle: &Path, name: &str) -> Result<PathBuf, String> {
    let path = bundle.join(name);
    let metadata = fs::symlink_metadata(&path)
        .map_err(|error| format!("cannot inspect Bundle file {name}: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!("Bundle file {name} must be a regular file"));
    }
    Ok(path)
}

fn read_limited(path: &Path, maximum: u64, label: &str) -> Result<Vec<u8>, String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| format!("cannot inspect {label}: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > maximum {
        return Err(format!(
            "{label} must be a regular file no larger than {maximum} bytes"
        ));
    }
    fs::read(path).map_err(|error| format!("cannot read {label}: {error}"))
}

pub fn find_entry<'a>(
    catalog: &'a Catalog,
    program: Option<u8>,
    drum: Option<u8>,
    bank: Option<u16>,
    name: Option<&str>,
) -> Result<&'a CatalogEntry, String> {
    let mut matches = catalog
        .entries
        .iter()
        .filter(|entry| match (program, drum) {
            (Some(number), None) => {
                entry.kind == "melodic_program" && entry.program_number == Some(number)
            }
            (None, Some(number)) => {
                entry.kind == "percussion_note" && entry.percussion_note == Some(number)
            }
            _ => false,
        })
        .filter(|entry| bank.is_none_or(|value| value == entry.gm_bank))
        .filter(|entry| {
            name.is_none_or(|value| {
                entry
                    .display_name
                    .to_lowercase()
                    .contains(&value.to_lowercase())
            })
        })
        .collect::<Vec<_>>();
    match matches.len() {
        0 => Err("Catalog has no entry matching the requested GM selection".into()),
        1 => Ok(matches.remove(0)),
        _ => Err("Catalog query is ambiguous; specify a GM bank or a numeric assignment".into()),
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(bytes);
    format!("{:x}", digest.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn entry(number: u8) -> CatalogEntry {
        CatalogEntry {
            kind: "melodic_program".into(),
            gm_bank: 0,
            program_number: Some(number),
            percussion_note: None,
            display_name: "Fixture".into(),
            soundfont_preset_name: "Synthetic".into(),
            soundfont_bank: 0,
            soundfont_program: number,
            program_number_1_based: Some(number + 1),
            plugin_id: format!("org.test.p{number}"),
            plugin_version: "1.0.0".into(),
            module_sha256: "a".repeat(64),
            manifest_sha256: "b".repeat(64),
            bundle_ref: format!("content:sha256:{}", "c".repeat(64)),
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
            build_identity_sha256: "d".repeat(64),
            provenance_ref: format!("content:sha256:{}", "e".repeat(64)),
            provenance_sha256: "e".repeat(64),
        }
    }
    #[test]
    fn rejects_duplicate_assignments_and_identity() {
        let mut c = Catalog {
            catalog_schema_version: 1,
            catalog_kind: "portable".into(),
            source_soundfont_sha256: "0".repeat(64),
            extraction_profile_version: 1,
            compiler_version: "0.1.0".into(),
            entries: vec![entry(1), entry(1)],
            skipped_selections: vec![],
        };
        assert!(validate(&c).is_err());
        c.entries[1] = entry(2);
        c.entries[1].plugin_id = c.entries[0].plugin_id.clone();
        assert!(validate(&c).is_err());
    }
    #[test]
    fn rejects_duplicate_json_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("catalog.json");
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(br#"{"catalog_schema_version":1,"catalog_schema_version":1}"#)
            .unwrap();
        assert!(load(&path).unwrap_err().contains("duplicate JSON key"));
    }
    #[test]
    fn rejects_bad_hash_and_unsafe_deployment_reference() {
        let mut c = Catalog {
            catalog_schema_version: 1,
            catalog_kind: "deployment".into(),
            source_soundfont_sha256: "0".repeat(64),
            extraction_profile_version: 1,
            compiler_version: "0.1.0".into(),
            entries: vec![entry(1)],
            skipped_selections: vec![],
        };
        c.entries[0].module_sha256 = "not-a-hash".into();
        assert!(validate(&c).unwrap_err().contains("SHA-256"));
        c.entries[0] = entry(1);
        c.entries[0].bundle_ref = "nix-store:/nix/store/../etc".into();
        assert!(validate(&c).unwrap_err().contains("safe Nix Store path"));
    }

    #[test]
    fn accepts_portable_content_references() {
        let mut c = Catalog {
            catalog_schema_version: 1,
            catalog_kind: "portable".into(),
            source_soundfont_sha256: "0".repeat(64),
            extraction_profile_version: 1,
            compiler_version: "0.1.0".into(),
            entries: vec![entry(1)],
            skipped_selections: vec![],
        };
        c.entries[0].bundle_ref = format!("content:sha256:{}", "f".repeat(64));
        assert!(verify(&c).is_ok());
    }
}
