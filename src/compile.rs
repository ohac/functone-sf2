use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

const IR_SCHEMA_VERSION: u32 = 1;
const ENGINE_VERSION: &str = "sf4-zone-engine-2";
const MULTI_ZONE_ENGINE_VERSION: &str = "sf4-multizone-engine-3";
const ABI_VERSION: u32 = 1;
const MAX_IR_JSON_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_SAMPLE_WAV_BYTES: u64 = 512 * 1024 * 1024;
const MAX_EMBEDDED_PCM_BYTES: u64 = 16 * 1024 * 1024;
const MAX_MODULE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_GUEST_MEMORY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ZONE_COUNT: usize = 512;
const MAX_UNIQUE_SAMPLE_COUNT: usize = 256;
const MAX_SIMULTANEOUS_LAYERS: usize = 8;
const ESTIMATED_ZONE_DESCRIPTOR_BYTES: u64 = 128;
const PLUGIN_VERSION: &str = env!("CARGO_PKG_VERSION");
static STAGE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
pub struct CompileOptions {
    pub selection_index: Option<usize>,
    pub zone_index: Option<usize>,
    pub all_zones: bool,
    pub approximate: bool,
    pub ignore_loop: bool,
    pub downmix_stereo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompilePlan {
    pub ir_schema_version: u32,
    pub selection_index: usize,
    pub zone_index: usize,
    pub zone_count: usize,
    pub available_zone_count: usize,
    pub selection_kind: String,
    pub selection_name: String,
    pub selected_percussion_note: Option<u8>,
    pub selected_key_range: [u8; 2],
    pub selected_velocity_range: [u8; 2],
    pub sample_index: usize,
    pub sample_frames: u32,
    pub effective_frames: u32,
    pub sample_rate: u32,
    pub pcm_bits: u8,
    pub embedded_pcm_bytes: u64,
    pub estimated_module_bytes: u64,
    pub selection_identity_sha256: String,
    pub plugin_build_identity_sha256: String,
    pub plugin_id: String,
    pub approximation_required: bool,
    pub ignored_features: Vec<String>,
    pub supported_generators: Vec<u16>,
    pub unsupported_generators: Vec<u16>,
    pub loop_modes: Vec<String>,
    pub embedded_unique_samples: usize,
    pub stereo_pair_count: usize,
    pub mono_sample_count: usize,
    pub unique_pcm_sample_count: usize,
    pub logical_layer_count: usize,
    pub downmix_method: String,
    pub max_simultaneous_layers: usize,
    pub estimated_descriptor_bytes: u64,
    pub estimated_guest_memory_bytes: u64,
    pub all_zones: bool,
    pub zone_ranges: Vec<ZoneRangePlan>,
    pub max_process_block_frames: u32,
    pub max_embedded_pcm_bytes: u64,
    pub max_module_bytes: u64,
    pub max_guest_memory_bytes: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ZoneRangePlan {
    pub zone_index: usize,
    pub sample_index: usize,
    pub sample_rate: u32,
    pub key_range: [u8; 2],
    pub velocity_range: [u8; 2],
    pub loop_mode: String,
    pub envelope_enabled: bool,
    /// SF2 Volume Envelope stages in seconds, with sustain in centibels.
    pub envelope: [f64; 6],
    pub keynum_to_hold_timecents_per_key: i16,
    pub keynum_to_decay_timecents_per_key: i16,
    pub effective_frames: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompileResult {
    pub plan: CompilePlan,
    pub plugin_version: String,
    pub module_sha256: String,
    pub manifest_sha256: String,
    pub module_bytes: u64,
    pub guest_memory_limit_bytes: u64,
    pub output: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct IrManifest {
    ir_schema_version: u32,
    extraction_profile_version: u32,
    compiler_version: String,
    source_sf2_sha256: String,
    source: IrSource,
    program_bitmap: String,
    percussion_bitmap: String,
    settings: IrSettings,
    selection_identity_sha256: String,
    candidate_plugin_id: String,
    selections: Vec<IrSelection>,
    samples: Vec<IrSampleFile>,
    unsupported_features: Vec<String>,
    warnings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct IrSource {
    name: String,
    version_major: u16,
    version_minor: u16,
    sound_engine: String,
    copyright: Option<String>,
    software: Option<String>,
    has_sm24: bool,
    preset_count: usize,
    instrument_count: usize,
    sample_count: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct IrSettings {
    melodic_bank: u16,
    drum_bank: u16,
    drum_preset: u16,
    sample_encoding: String,
    selected_programs: Vec<u8>,
    selected_drums: Vec<u8>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct IrSelection {
    kind: String,
    bank: u16,
    program: u8,
    name: String,
    preset_index: usize,
    zones: Vec<IrZone>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct IrZone {
    instrument_index: usize,
    instrument_name: String,
    sample_index: usize,
    key_range: [u8; 2],
    velocity_range: [u8; 2],
    preset_global_generators: Vec<IrGenerator>,
    preset_local_generators: Vec<IrGenerator>,
    instrument_global_generators: Vec<IrGenerator>,
    instrument_local_generators: Vec<IrGenerator>,
    generator_resolution_inputs: Vec<IrResolution>,
    sample_header: IrSampleHeader,
    effective_sample_range: [u32; 2],
    effective_loop_range: Option<[u32; 2]>,
    unsupported_modulators: Vec<IrModulator>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct IrGenerator {
    operator: u16,
    amount: IrAmount,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
enum IrAmount {
    Signed(i16),
    Unsigned(u16),
    Range([u8; 2]),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct IrResolution {
    operator: u16,
    contributions: Vec<IrContribution>,
    resolution_rule: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct IrContribution {
    layer: String,
    amount: IrAmount,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct IrModulator {
    source: u16,
    destination: u16,
    amount: i16,
    amount_source: u16,
    transform: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct IrSampleHeader {
    name: String,
    sample_rate: u32,
    original_pitch: u8,
    pitch_correction: i8,
    linked_sample_index: u16,
    sample_type: String,
    source_range: [u32; 2],
    loop_range: [u32; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct IrSampleFile {
    sample_index: usize,
    file: String,
    sample_rate: u32,
    frames: u32,
    pcm_bits: u8,
    sha256: String,
    sample_type: String,
    linked_sample_index: u16,
    source_range: [u32; 2],
    loop_range: [u32; 2],
    #[serde(default)]
    original_pitch: Option<u8>,
    #[serde(default)]
    pitch_correction: Option<i8>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstrumentsDocument {
    ir_schema_version: u32,
    selections: Vec<IrSelection>,
}

#[derive(Serialize)]
struct SelectionIdentityInput<'a> {
    source_sf2_sha256: &'a str,
    program_bitmap: &'a str,
    percussion_bitmap: &'a str,
    melodic_bank: u16,
    percussion_bank: u16,
    percussion_preset: u16,
    extraction_profile_version: u32,
    sample_encoding: &'a str,
}

#[derive(Serialize)]
struct BuildIdentityInput<'a> {
    source_sf2_sha256: &'a str,
    selection_identity_sha256: &'a str,
    selection_index: usize,
    zone_index: usize,
    sample_sha256: &'a str,
    instrument_document_sha256: &'a str,
    playback_engine_version: &'a str,
    compiler_version: &'a str,
    guest_source_sha256: &'a str,
    rustc_version: &'a str,
    target: &'a str,
    approximation_mode: &'a str,
    ignore_loop: bool,
    downmix_stereo: bool,
    abi_version: u32,
}

#[derive(Serialize)]
struct PluginManifest<'a> {
    manifest_version: u32,
    plugin_id: &'a str,
    plugin_version: &'a str,
    abi_version: u32,
    module: &'static str,
    sha256: &'a str,
    kind: &'static str,
    reproducibility: &'static str,
    audio: AudioPorts,
    parameters: Vec<serde_json::Value>,
    capabilities: Vec<&'static str>,
}

#[derive(Serialize)]
struct AudioPorts {
    inputs: Vec<serde_json::Value>,
    outputs: Vec<AudioPort>,
}

#[derive(Serialize)]
struct AudioPort {
    id: &'static str,
    channels: [u32; 1],
}

#[derive(Serialize)]
struct Provenance {
    provenance_version: u32,
    source_sf2_sha256: String,
    selection_identity_sha256: String,
    plugin_build_identity_sha256: String,
    plugin_id: String,
    plugin_version: String,
    module_sha256: String,
    manifest_sha256: String,
    selection_index: usize,
    zone_index: usize,
    all_zones: bool,
    zone_count: usize,
    unique_sample_count: usize,
    stereo_pair_count: usize,
    downmix_method: String,
    selection_kind: String,
    selection_name: String,
    selection_bank: u16,
    selection_program: u8,
    selected_percussion_note: Option<u8>,
    sample_index: usize,
    sample_sha256: String,
    playback_engine_version: String,
    abi_version: u32,
    target: String,
    rustc_version: String,
    approximation_mode: String,
    ignored_features: Vec<String>,
    note_duration_contract: String,
}

struct LoadedIr {
    manifest: IrManifest,
    selection_index: usize,
    zone_index: usize,
    selection: IrSelection,
    selected_percussion_note: Option<u8>,
    zone: IrZone,
    sample: IrSampleFile,
    instruments_document_sha256: String,
    sample_pcm: Vec<u8>,
    root_key: u8,
    scale_tuning: f64,
    tuning_cents: f64,
    attenuation: f64,
    sample_mode: u16,
    effective_loop_range: Option<[u32; 2]>,
    envelope: [f64; 6],
    envelope_enabled: bool,
    ignored_features: Vec<String>,
    warnings: Vec<String>,
    runtime_zones: Vec<RuntimeZone>,
    embedded_pcm: Vec<u8>,
    all_zones: bool,
    multi_zone_engine: bool,
    downmix_stereo: bool,
    paired_sample: Option<IrSampleFile>,
}

#[derive(Clone, Debug, Serialize)]
struct RuntimeZone {
    sample_index: usize,
    pcm_offset_bytes: u32,
    pcm_bits: u8,
    sample_rate: u32,
    sample_frames: u32,
    effective_start: u32,
    effective_end: u32,
    root_key: u8,
    scale_tuning: f64,
    tuning_cents: f64,
    attenuation: f64,
    key_range: [u8; 2],
    velocity_range: [u8; 2],
    sample_mode: u16,
    loop_range: [u32; 2],
    envelope_enabled: bool,
    envelope: [f64; 6],
    keynum_to_hold_timecents_per_key: i16,
    keynum_to_decay_timecents_per_key: i16,
    stereo_pair: bool,
}

impl LoadedIr {
    fn load(root: &Path, options: &CompileOptions) -> Result<Self, String> {
        let metadata = fs::symlink_metadata(root)
            .map_err(|error| format!("cannot inspect IR directory: {error}"))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err("IR input must be a real directory, not a symlink".into());
        }
        // Downstream multi-zone and downmix helpers compare canonical sample
        // paths with this root. Canonicalize once here so relative CLI paths
        // use the same safe boundary checks as absolute paths.
        let root = fs::canonicalize(root)
            .map_err(|error| format!("cannot resolve IR directory: {error}"))?;
        if options.all_zones || options.downmix_stereo {
            if options.all_zones && options.zone_index.is_some() {
                return Err("--all-zones conflicts with --zone-index".into());
            }
            let mut first_options = options.clone();
            first_options.all_zones = false;
            let selection_zone_count = if options.all_zones {
                0
            } else {
                options.zone_index.unwrap_or(0)
            };
            first_options.zone_index = Some(selection_zone_count);
            let mut loaded = Self::load_one(&root, &first_options, true, true)?;
            let selection_count = loaded.selection.zones.len();
            if selection_count == 0 || selection_count > MAX_ZONE_COUNT {
                return Err(format!(
                    "selection has {selection_count} Zones; supported maximum is {MAX_ZONE_COUNT}"
                ));
            }
            let zone_indices = if options.all_zones {
                (0..selection_count).collect::<Vec<_>>()
            } else {
                vec![selection_zone_count]
            };
            let mut sample_storage = Vec::new();
            let mut sample_offsets =
                std::collections::BTreeMap::<usize, (u32, IrSampleFile)>::new();
            let mut runtime_zones = Vec::with_capacity(zone_indices.len());
            let mut source_sample_ids = BTreeSet::new();
            let mut ignored_features = loaded
                .ignored_features
                .iter()
                .cloned()
                .collect::<BTreeSet<_>>();
            let mut consumed = BTreeSet::new();
            for index in zone_indices {
                if !consumed.insert(index) {
                    continue;
                }
                let zone = if index == selection_zone_count {
                    loaded.clone_for_zone()
                } else {
                    let mut zone_options = first_options.clone();
                    zone_options.zone_index = Some(index);
                    Self::load_one(&root, &zone_options, false, true)?
                };
                ignored_features.extend(zone.ignored_features.iter().cloned());
                source_sample_ids.insert(zone.sample.sample_index);
                if let Some(pair) = &zone.paired_sample {
                    source_sample_ids.insert(pair.sample_index);
                }
                if source_sample_ids.len() > MAX_UNIQUE_SAMPLE_COUNT {
                    return Err(format!(
                        "selection references more than {MAX_UNIQUE_SAMPLE_COUNT} unique PCM Samples"
                    ));
                }
                if let Some(pair) = &zone.paired_sample {
                    let companion_indices = loaded
                        .selection
                        .zones
                        .iter()
                        .enumerate()
                        .filter_map(|(candidate, candidate_zone)| {
                            (candidate != index && candidate_zone.sample_index == pair.sample_index)
                                .then_some(candidate)
                        })
                        .collect::<Vec<_>>();
                    let mut matching_companions = Vec::new();
                    for companion_index in companion_indices.iter().copied() {
                        let mut companion_options = first_options.clone();
                        companion_options.zone_index = Some(companion_index);
                        let companion = Self::load_one(&root, &companion_options, false, true)?;
                        if same_stereo_layer_config(
                            &zone.runtime_zones[0],
                            &companion.runtime_zones[0],
                        ) {
                            matching_companions.push(companion_index);
                        }
                    }
                    if matching_companions.len() > 1 {
                        return Err(format!(
                            "Stereo Pair for Zone {index} has multiple matching companion Zones"
                        ));
                    }
                    if let Some(companion_index) = matching_companions.first().copied() {
                        consumed.insert(companion_index);
                    } else if !companion_indices.is_empty() {
                        return Err(format!(
                            "Stereo Pair Zone {index} has linked Zone records {:?}, but none has matching Key/Velocity range, Effective Range, Loop, Tuning, Gain, and Envelope",
                            companion_indices
                        ));
                    }
                }
                append_runtime_zone(
                    &root,
                    &zone,
                    &mut sample_storage,
                    &mut sample_offsets,
                    &mut runtime_zones,
                )?;
            }
            loaded.runtime_zones = runtime_zones;
            loaded.embedded_pcm = sample_storage;
            loaded.ignored_features = ignored_features.into_iter().collect();
            loaded.all_zones = options.all_zones;
            loaded.multi_zone_engine = true;
            loaded.downmix_stereo = options.downmix_stereo;
            return Ok(loaded);
        }
        Self::load_one(&root, options, true, false)
    }

    fn clone_for_zone(&self) -> Self {
        Self {
            manifest: self.manifest.clone(),
            selection_index: self.selection_index,
            zone_index: self.zone_index,
            selection: self.selection.clone(),
            selected_percussion_note: self.selected_percussion_note,
            zone: self.zone.clone(),
            sample: self.sample.clone(),
            instruments_document_sha256: self.instruments_document_sha256.clone(),
            sample_pcm: self.sample_pcm.clone(),
            root_key: self.root_key,
            scale_tuning: self.scale_tuning,
            tuning_cents: self.tuning_cents,
            attenuation: self.attenuation,
            sample_mode: self.sample_mode,
            effective_loop_range: self.effective_loop_range,
            envelope: self.envelope,
            envelope_enabled: self.envelope_enabled,
            ignored_features: self.ignored_features.clone(),
            warnings: self.warnings.clone(),
            runtime_zones: self.runtime_zones.clone(),
            embedded_pcm: self.embedded_pcm.clone(),
            all_zones: self.all_zones,
            multi_zone_engine: self.multi_zone_engine,
            downmix_stereo: self.downmix_stereo,
            paired_sample: self.paired_sample.clone(),
        }
    }

    fn load_one(
        root: &Path,
        options: &CompileOptions,
        validate_all_sample_payloads: bool,
        multi_zone_engine: bool,
    ) -> Result<Self, String> {
        let root_meta = fs::symlink_metadata(root)
            .map_err(|error| format!("cannot inspect IR directory: {error}"))?;
        if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
            return Err("IR input must be a real directory, not a symlink".into());
        }
        let root = fs::canonicalize(root)
            .map_err(|error| format!("cannot resolve IR directory: {error}"))?;
        let manifest_path = checked_ir_file(&root, "manifest.json")?;
        let instruments_path = checked_ir_file(&root, "instruments.json")?;
        let manifest_bytes = read_bounded(&manifest_path, MAX_IR_JSON_BYTES)?;
        let instruments_bytes = read_bounded(&instruments_path, MAX_IR_JSON_BYTES)?;
        let manifest: IrManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|error| format!("invalid IR manifest.json: {error}"))?;
        let instruments: InstrumentsDocument = serde_json::from_slice(&instruments_bytes)
            .map_err(|error| format!("invalid IR instruments.json: {error}"))?;
        if manifest.ir_schema_version != IR_SCHEMA_VERSION
            || instruments.ir_schema_version != IR_SCHEMA_VERSION
        {
            return Err("only IR Schema Version 1 is supported".into());
        }
        if manifest.extraction_profile_version != 1 || manifest.compiler_version.is_empty() {
            return Err(
                "unsupported IR Extraction Profile Version or empty compiler identity".into(),
            );
        }
        let expected_encoding = if manifest.source.has_sm24 {
            "PCM24"
        } else {
            "PCM16"
        };
        if manifest.settings.sample_encoding != expected_encoding
            || manifest.samples.iter().any(|sample| {
                format!("PCM{}", sample.pcm_bits) != manifest.settings.sample_encoding
            })
        {
            return Err(
                "IR sm24 metadata, extraction encoding, and Sample bit depths disagree".into(),
            );
        }
        if !valid_sha(&manifest.source_sf2_sha256)
            || !valid_sha(&manifest.selection_identity_sha256)
            || manifest.selections != instruments.selections
        {
            return Err("IR Manifest and instruments.json identity/content mismatch".into());
        }
        validate_selection_identity(&manifest)?;
        let expected_candidate = format!(
            "org.functone.sf2.{}",
            &manifest.selection_identity_sha256[..47]
        );
        if manifest.candidate_plugin_id != expected_candidate {
            return Err("IR Candidate Plugin ID does not match its Selection Identity".into());
        }
        validate_selection_table(&manifest)?;
        if manifest.selections.is_empty() {
            return Err("IR contains no selected sound".into());
        }
        let selection_index = match options.selection_index {
            Some(index) if index < manifest.selections.len() => index,
            Some(index) => return Err(format!("selection index {index} is out of range")),
            None if manifest.selections.len() == 1 => 0,
            None => {
                return Err(
                    "IR contains multiple selections; choose one with --selection-index".into(),
                );
            }
        };
        let selection = manifest.selections[selection_index].clone();
        let selected_percussion_note = if selection.kind == "percussion_note" {
            let drum_index = selection_index
                .checked_sub(manifest.settings.selected_programs.len())
                .ok_or("IR percussion selection appears before melodic selections")?;
            Some(
                *manifest
                    .settings
                    .selected_drums
                    .get(drum_index)
                    .ok_or("IR percussion selection has no matching selected Note")?,
            )
        } else {
            None
        };
        let zone_index = match options.zone_index {
            Some(index) if index < selection.zones.len() => index,
            Some(index) => return Err(format!("zone index {index} is out of range")),
            None if selection.zones.len() == 1 => 0,
            None => {
                return Err(
                    "selected sound contains multiple Zones; choose one with --zone-index".into(),
                );
            }
        };
        let zone = selection.zones[zone_index].clone();
        if zone.key_range[0] > zone.key_range[1]
            || zone.velocity_range[0] > zone.velocity_range[1]
            || zone.effective_sample_range[0] >= zone.effective_sample_range[1]
        {
            return Err("selected Zone contains an invalid key, velocity, or Sample range".into());
        }
        if selected_percussion_note
            .is_some_and(|note| note < zone.key_range[0] || note > zone.key_range[1])
        {
            return Err("selected percussion Note is outside the selected Zone key range".into());
        }
        let samples_dir = checked_ir_directory(&root, "samples")?;
        let mut unique_samples = BTreeSet::new();
        let mut total_wav_bytes = 0_u64;
        for sample in &manifest.samples {
            if !unique_samples.insert(sample.sample_index)
                || sample.sample_index >= manifest.source.sample_count
                || !valid_sha(&sample.sha256)
                || !(400..=384_000).contains(&sample.sample_rate)
                || !matches!(sample.pcm_bits, 16 | 24)
                || sample.frames == 0
            {
                return Err("IR Sample table contains a duplicate or invalid entry".into());
            }
            let sample_path = checked_sample_path(&root, &samples_dir, &sample.file)?;
            let metadata = fs::metadata(&sample_path)
                .map_err(|error| format!("cannot inspect IR Sample: {error}"))?;
            total_wav_bytes = total_wav_bytes
                .checked_add(metadata.len())
                .ok_or("IR Sample byte count overflow")?;
            if total_wav_bytes > MAX_TOTAL_SAMPLE_WAV_BYTES {
                return Err("IR Sample files exceed the 512 MiB validation limit".into());
            }
            if (validate_all_sample_payloads || sample.sample_index == zone.sample_index)
                && hash_file(&sample_path)? != sample.sha256
            {
                return Err(format!(
                    "IR Sample {} SHA-256 mismatch",
                    sample.sample_index
                ));
            }
            validate_wav_header(&sample_path, sample)?;
        }
        let sample = manifest
            .samples
            .iter()
            .find(|sample| sample.sample_index == zone.sample_index)
            .ok_or("selected Zone references a Sample absent from the Manifest")?
            .clone();
        if sample.sample_rate != zone.sample_header.sample_rate
            || sample.frames
                != zone.sample_header.source_range[1]
                    .checked_sub(zone.sample_header.source_range[0])
                    .ok_or("Sample Header range underflow")?
            || sample.source_range != zone.sample_header.source_range
            || sample.sample_type != zone.sample_header.sample_type
            || sample.linked_sample_index != zone.sample_header.linked_sample_index
            || sample.source_range
                != [
                    zone.sample_header.source_range[0],
                    zone.sample_header.source_range[1],
                ]
            || sample
                .original_pitch
                .is_some_and(|pitch| pitch != zone.sample_header.original_pitch)
            || sample
                .pitch_correction
                .is_some_and(|value| value != zone.sample_header.pitch_correction)
        {
            return Err("selected Zone Sample Header does not match the IR Sample record".into());
        }
        let paired_sample = match sample.sample_type.as_str() {
            "mono" => None,
            "left" | "right" if options.downmix_stereo => {
                Some(resolve_stereo_pair(&sample, &manifest.samples, &root)?)
            }
            "left" | "right" => {
                return Err(format!(
                    "selected Zone references a {} Stereo Sample; pass --downmix-stereo to pair and downmix it",
                    sample.sample_type
                ));
            }
            "linked" => {
                return Err(
                    "Sample Type 'linked' does not identify a Left/Right Stereo Pair".into(),
                );
            }
            other => return Err(format!("unsupported Sample Type '{other}'")),
        };
        let start = zone.effective_sample_range[0]
            .checked_sub(sample.source_range[0])
            .ok_or("effective Sample Start precedes the Sample Header")?;
        let end = zone.effective_sample_range[1]
            .checked_sub(sample.source_range[0])
            .ok_or("effective Sample End precedes the Sample Header")?;
        if end > sample.frames || start >= end {
            return Err("effective Sample range exceeds its Sample Header".into());
        }
        let effective_frames = end - start;
        let pcm_len = u64::from(effective_frames)
            .checked_mul(u64::from(sample.pcm_bits / 8))
            .ok_or("embedded PCM size overflow")?;
        if pcm_len > MAX_EMBEDDED_PCM_BYTES {
            return Err("selected PCM exceeds the 16 MiB per-Plugin embedded Sample limit".into());
        }
        let sample_path = checked_sample_path(&root, &samples_dir, &sample.file)?;
        let byte_start = u64::from(start)
            .checked_mul(u64::from(sample.pcm_bits / 8))
            .and_then(|value| value.checked_add(44))
            .ok_or("WAV Sample Start offset overflow")?;
        let byte_len =
            usize::try_from(pcm_len).map_err(|_| "embedded PCM does not fit this platform")?;
        let mut sample_file = File::open(&sample_path)
            .map_err(|error| format!("cannot open selected Sample WAV: {error}"))?;
        sample_file
            .seek(SeekFrom::Start(byte_start))
            .map_err(|error| format!("cannot seek selected Sample WAV: {error}"))?;
        let mut sample_pcm = vec![0_u8; byte_len];
        sample_file
            .read_exact(&mut sample_pcm)
            .map_err(|error| format!("cannot read selected PCM range: {error}"))?;
        let instruments_document_sha256 = hash_bytes(&instruments_bytes);
        let root_key = generator_substitution(&zone, 58)
            .map(|value| u8::try_from(value).map_err(|_| "root_key generator is outside 0..=127"))
            .transpose()?
            .unwrap_or(zone.sample_header.original_pitch);
        if root_key > 127 {
            return Err("Sample root key is outside 0..=127".into());
        }
        let scale_tuning = f64::from(generator_value(&zone, 56).unwrap_or(100));
        if !(0..=1200).contains(&(scale_tuning as i32)) {
            return Err(
                "Scale Tuning Generator is outside the supported 0..=1200 cents range".into(),
            );
        }
        let coarse = generator_value(&zone, 51).unwrap_or(0);
        let fine = generator_value(&zone, 52).unwrap_or(0);
        let tuning_cents = resolved_tuning_cents(coarse, fine, zone.sample_header.pitch_correction);
        if !(-12_800.0..=12_800.0).contains(&tuning_cents) {
            return Err("resolved tuning exceeds supported bounds".into());
        }
        let attenuation_cb = generator_value(&zone, 48).unwrap_or(0);
        if !(0..=14_400).contains(&attenuation_cb) {
            return Err(
                "Initial Attenuation is outside the supported 0..=14400 centibel range".into(),
            );
        }
        let attenuation = 10.0_f64.powf(-(attenuation_cb as f64) / 200.0);
        let mut ignored_features = BTreeSet::new();
        ignored_features.insert(
            "SF2 standard default Modulators are not evaluated; velocity uses linear amplitude scaling".to_owned(),
        );
        if !zone.unsupported_modulators.is_empty() {
            ignored_features.insert(format!(
                "{} explicit Preset/Instrument Modulator records are not evaluated",
                zone.unsupported_modulators.len()
            ));
        }
        let mode = generator_sample_mode(&zone).unwrap_or(0);
        if !matches!(mode, 0 | 1 | 3) {
            return Err(format!(
                "selected Zone has invalid or unsupported Sample Modes flags: {mode}"
            ));
        }
        // IR v1 records loop positions relative to effective Sample Start.
        let mut effective_loop_range = zone.effective_loop_range;
        if mode != 0 && options.ignore_loop {
            ignored_features
                .insert("Sample loop is explicitly ignored; playback is one-shot".to_owned());
            effective_loop_range = None;
        } else if mode != 0 {
            let range =
                effective_loop_range.ok_or("looping Sample Mode has no resolved Loop Range")?;
            if range[0] >= range[1] || range[1] > effective_frames {
                return Err(
                    "resolved Sample Loop Range is invalid for the effective Sample".into(),
                );
            }
        }
        let ignored_generators = zone
            .generator_resolution_inputs
            .iter()
            .filter(|item| !supported_generator(item.operator, multi_zone_engine))
            .map(|item| item.operator)
            .collect::<BTreeSet<_>>();
        if !ignored_generators.is_empty() {
            ignored_features.insert(format!(
                "Generator operators {ignored_generators:?} are retained but not synthesized"
            ));
        }
        if !options.approximate {
            return Err("the one-shot engine omits the SF2 default Modulator set; pass --approximate to explicitly accept this non-full-SF2 rendering".into());
        }
        let envelope_enabled = (33..=38).any(|operator| generator_value(&zone, operator).is_some());
        let sustain_cb = generator_value(&zone, 37).unwrap_or(0);
        if !(0..=1440).contains(&sustain_cb) {
            return Err(
                "Volume Envelope Sustain is outside the supported 0..=1440 centibel range".into(),
            );
        }
        let envelope = [
            timecents_seconds(
                33,
                generator_value(&zone, 33).unwrap_or(-12_000),
                multi_zone_engine,
            )?,
            timecents_seconds(
                34,
                generator_value(&zone, 34).unwrap_or(-12_000),
                multi_zone_engine,
            )?,
            timecents_seconds(
                35,
                generator_value(&zone, 35).unwrap_or(-12_000),
                multi_zone_engine,
            )?,
            timecents_seconds(
                36,
                generator_value(&zone, 36).unwrap_or(-12_000),
                multi_zone_engine,
            )?,
            f64::from(sustain_cb),
        ];
        let release = timecents_seconds(
            38,
            generator_value(&zone, 38).unwrap_or(-12_000),
            multi_zone_engine,
        )?;
        let keynum_to_hold = generator_value(&zone, 39).unwrap_or(0);
        let keynum_to_decay = generator_value(&zone, 40).unwrap_or(0);
        for (operator, value) in [(39, keynum_to_hold), (40, keynum_to_decay)] {
            if !(-1200..=1200).contains(&value) {
                return Err(format!(
                    "Volume Envelope Generator {operator} value {value} is outside -1200..=1200 timecents/key"
                ));
            }
        }
        let envelope = [
            envelope[0],
            envelope[1],
            envelope[2],
            envelope[3],
            envelope[4],
            release,
        ];
        let mut warnings = manifest.warnings.clone();
        warnings.extend(manifest.unsupported_features.iter().cloned());
        warnings.extend([
            "This is a one-shot Sample approximation, not complete SF2 playback compatibility"
                .into(),
            "The Host controls voice duration; the Plugin cannot extend the Project tail".into(),
        ]);
        warnings.sort();
        warnings.dedup();
        let effective_frames = zone.effective_sample_range[1] - zone.effective_sample_range[0];
        let stereo_pair = paired_sample.is_some();
        let runtime_zones = vec![RuntimeZone {
            sample_index: paired_sample
                .as_ref()
                .map(|pair| sample.sample_index.min(pair.sample_index))
                .unwrap_or(sample.sample_index),
            pcm_offset_bytes: 0,
            pcm_bits: if stereo_pair { 32 } else { sample.pcm_bits },
            sample_rate: sample.sample_rate,
            sample_frames: if stereo_pair {
                sample.frames
            } else {
                effective_frames
            },
            effective_start: if stereo_pair { start } else { 0 },
            effective_end: if stereo_pair { end } else { effective_frames },
            root_key,
            scale_tuning,
            tuning_cents,
            attenuation,
            key_range: zone.key_range,
            velocity_range: zone.velocity_range,
            sample_mode: if options.ignore_loop { 0 } else { mode },
            loop_range: effective_loop_range.unwrap_or([0, 0]),
            envelope_enabled,
            envelope,
            keynum_to_hold_timecents_per_key: if multi_zone_engine {
                keynum_to_hold as i16
            } else {
                0
            },
            keynum_to_decay_timecents_per_key: if multi_zone_engine {
                keynum_to_decay as i16
            } else {
                0
            },
            stereo_pair,
        }];
        let embedded_pcm = sample_pcm.clone();
        Ok(Self {
            manifest,
            selection_index,
            zone_index,
            selection,
            selected_percussion_note,
            zone,
            sample,
            instruments_document_sha256,
            sample_pcm,
            root_key,
            scale_tuning,
            tuning_cents,
            attenuation,
            sample_mode: if options.ignore_loop { 0 } else { mode },
            effective_loop_range,
            envelope,
            envelope_enabled,
            ignored_features: ignored_features.into_iter().collect(),
            warnings,
            runtime_zones,
            embedded_pcm,
            all_zones: false,
            multi_zone_engine: false,
            downmix_stereo: options.downmix_stereo,
            paired_sample,
        })
    }
}

fn append_runtime_zone(
    root: &Path,
    zone: &LoadedIr,
    sample_storage: &mut Vec<u8>,
    sample_offsets: &mut std::collections::BTreeMap<usize, (u32, IrSampleFile)>,
    runtime_zones: &mut Vec<RuntimeZone>,
) -> Result<(), String> {
    let (storage_key, storage_sample, raw) = if let Some(pair) = &zone.paired_sample {
        let (left, right) = if zone.sample.sample_type == "left" {
            (&zone.sample, pair)
        } else {
            (pair, &zone.sample)
        };
        let storage_key = left.sample_index;
        let identity = hash_bytes(
            format!(
                "sf4-q4.28-stereo-average-v1:{}:{}",
                left.sha256, right.sha256
            )
            .as_bytes(),
        );
        let mut storage_sample = left.clone();
        storage_sample.sample_index = storage_key;
        storage_sample.sha256 = identity;
        storage_sample.pcm_bits = 32;
        storage_sample.sample_type = "downmixed_stereo_q4_28".into();
        storage_sample.linked_sample_index = 0;
        storage_sample.original_pitch = left.original_pitch;
        storage_sample.pitch_correction = left.pitch_correction;
        let raw = if sample_offsets.contains_key(&storage_key) {
            Vec::new()
        } else {
            downmix_stereo_samples(root, left, right)?
        };
        (storage_key, storage_sample, raw)
    } else {
        let storage_key = zone.sample.sample_index;
        let raw = if sample_offsets.contains_key(&storage_key) {
            Vec::new()
        } else {
            let canonical_root = fs::canonicalize(root)
                .map_err(|error| format!("cannot resolve IR while embedding PCM: {error}"))?;
            let samples_dir = checked_ir_directory(&canonical_root, "samples")?;
            let sample_path =
                checked_sample_path(&canonical_root, &samples_dir, &zone.sample.file)?;
            if hash_file(&sample_path)? != zone.sample.sha256 {
                return Err(format!(
                    "IR Sample {} changed before embedding",
                    zone.sample.sample_index
                ));
            }
            read_sample_range(root, &zone.sample, 0, zone.sample.frames)?
        };
        (storage_key, zone.sample.clone(), raw)
    };
    let (offset, stored_sample) = if let Some(value) = sample_offsets.get(&storage_key) {
        if value.1.sha256 != storage_sample.sha256
            || value.1.pcm_bits != storage_sample.pcm_bits
            || value.1.sample_rate != storage_sample.sample_rate
            || value.1.frames != storage_sample.frames
            || value.1.source_range != storage_sample.source_range
            || value.1.sample_type != storage_sample.sample_type
            || value.1.loop_range != storage_sample.loop_range
        {
            return Err("one logical Sample resolved to inconsistent PCM metadata".into());
        }
        (value.0, value.1.clone())
    } else {
        if sample_offsets.len() >= MAX_UNIQUE_SAMPLE_COUNT {
            return Err(format!(
                "selection exceeds the {MAX_UNIQUE_SAMPLE_COUNT} unique Sample limit"
            ));
        }
        let offset = u32::try_from(sample_storage.len())
            .map_err(|_| "embedded Sample offset exceeds 32-bit Guest addressability")?;
        let new_total = (sample_storage.len() as u64)
            .checked_add(raw.len() as u64)
            .ok_or("embedded PCM byte count overflow")?;
        if new_total > MAX_EMBEDDED_PCM_BYTES {
            return Err("unique embedded PCM exceeds the 16 MiB per-Plugin limit".into());
        }
        sample_storage.extend_from_slice(&raw);
        sample_offsets.insert(storage_key, (offset, storage_sample.clone()));
        (offset, storage_sample)
    };
    let effective_start = zone.zone.effective_sample_range[0]
        .checked_sub(zone.sample.source_range[0])
        .ok_or("effective Sample Start precedes shared PCM storage")?;
    let effective_end = zone.zone.effective_sample_range[1]
        .checked_sub(zone.sample.source_range[0])
        .ok_or("effective Sample End precedes shared PCM storage")?;
    if effective_start >= effective_end || effective_end > stored_sample.frames {
        return Err("Zone effective range exceeds shared Sample storage".into());
    }
    let mut runtime_zone = zone.runtime_zones[0].clone();
    runtime_zone.sample_index = storage_key;
    runtime_zone.pcm_offset_bytes = offset;
    runtime_zone.pcm_bits = stored_sample.pcm_bits;
    runtime_zone.sample_frames = stored_sample.frames;
    runtime_zone.effective_start = effective_start;
    runtime_zone.effective_end = effective_end;
    runtime_zone.stereo_pair = zone.paired_sample.is_some();
    runtime_zones.push(runtime_zone);
    Ok(())
}

fn same_stereo_layer_config(left: &RuntimeZone, right: &RuntimeZone) -> bool {
    left.sample_rate == right.sample_rate
        && left.sample_frames == right.sample_frames
        && left.effective_start == right.effective_start
        && left.effective_end == right.effective_end
        && left.root_key == right.root_key
        && left.scale_tuning == right.scale_tuning
        && left.tuning_cents == right.tuning_cents
        && left.attenuation == right.attenuation
        && left.key_range == right.key_range
        && left.velocity_range == right.velocity_range
        && left.sample_mode == right.sample_mode
        && left.loop_range == right.loop_range
        && left.envelope_enabled == right.envelope_enabled
        && left.envelope == right.envelope
}

fn resolve_stereo_pair(
    sample: &IrSampleFile,
    samples: &[IrSampleFile],
    root: &Path,
) -> Result<IrSampleFile, String> {
    if !matches!(sample.sample_type.as_str(), "left" | "right") {
        return Err("Stereo downmix requires a Left or Right Sample Type".into());
    }
    let linked_index = usize::from(sample.linked_sample_index);
    if linked_index == sample.sample_index {
        return Err(format!(
            "Stereo Sample {} links to itself",
            sample.sample_index
        ));
    }
    let linked = samples
        .iter()
        .find(|candidate| candidate.sample_index == linked_index)
        .ok_or_else(|| {
            format!(
                "Stereo Sample {} references missing linked Sample {linked_index}",
                sample.sample_index
            )
        })?
        .clone();
    let expected_type = if sample.sample_type == "left" {
        "right"
    } else {
        "left"
    };
    if linked.sample_type != expected_type
        || usize::from(linked.linked_sample_index) != sample.sample_index
    {
        return Err(format!(
            "Stereo Samples {} and {} do not form a reciprocal Left/Right Pair",
            sample.sample_index, linked.sample_index
        ));
    }
    if sample.sample_rate != linked.sample_rate
        || sample.frames != linked.frames
        || sample.source_range[1].checked_sub(sample.source_range[0])
            != linked.source_range[1].checked_sub(linked.source_range[0])
        || sample.loop_range != linked.loop_range
    {
        return Err(format!(
            "Stereo Pair {} / {} disagrees in Sample Rate, Source Range, Length, or Loop Range",
            sample.sample_index, linked.sample_index
        ));
    }
    let sample_pitch = sample.original_pitch.ok_or_else(|| {
        "legacy IR does not preserve linked Sample Root Key; re-extract for strict Stereo Pair validation".to_owned()
    })?;
    let linked_pitch = linked.original_pitch.ok_or_else(|| {
        "legacy IR does not preserve linked Sample Root Key; re-extract for strict Stereo Pair validation".to_owned()
    })?;
    let sample_correction = sample.pitch_correction.ok_or_else(|| {
        "legacy IR does not preserve linked Sample Pitch Correction; re-extract for strict Stereo Pair validation".to_owned()
    })?;
    let linked_correction = linked.pitch_correction.ok_or_else(|| {
        "legacy IR does not preserve linked Sample Pitch Correction; re-extract for strict Stereo Pair validation".to_owned()
    })?;
    if sample_pitch != linked_pitch || sample_correction != linked_correction {
        return Err(format!(
            "Stereo Pair {} / {} disagrees in Original Pitch or Pitch Correction",
            sample.sample_index, linked.sample_index
        ));
    }
    if !matches!(sample.pcm_bits, 16 | 24) || !matches!(linked.pcm_bits, 16 | 24) {
        return Err("Stereo Pair PCM must be 16-bit or 24-bit".into());
    }
    let samples_dir = checked_ir_directory(root, "samples")?;
    for item in [sample, &linked] {
        let path = checked_sample_path(root, &samples_dir, &item.file)?;
        if hash_file(&path)? != item.sha256 {
            return Err(format!(
                "Stereo Pair Sample {} SHA-256 mismatch",
                item.sample_index
            ));
        }
        validate_wav_header(&path, item)?;
    }
    Ok(linked)
}

fn downmix_stereo_samples(
    root: &Path,
    first: &IrSampleFile,
    second: &IrSampleFile,
) -> Result<Vec<u8>, String> {
    let (left, right) = if first.sample_type == "left" && second.sample_type == "right" {
        (first, second)
    } else if second.sample_type == "left" && first.sample_type == "right" {
        (second, first)
    } else {
        return Err("downmix requires one Left and one Right Sample".into());
    };
    let samples_dir = checked_ir_directory(root, "samples")?;
    for sample in [left, right] {
        let path = checked_sample_path(root, &samples_dir, &sample.file)?;
        if hash_file(&path)? != sample.sha256 {
            return Err(format!(
                "Stereo Pair Sample {} changed before downmix",
                sample.sample_index
            ));
        }
    }
    let left_bytes = read_sample_range(root, left, 0, left.frames)?;
    let right_bytes = read_sample_range(root, right, 0, right.frames)?;
    let left_values = decode_source_pcm_q28(&left_bytes, left.pcm_bits)?;
    let right_values = decode_source_pcm_q28(&right_bytes, right.pcm_bits)?;
    if left_values.len() != right_values.len() {
        return Err("Stereo Pair PCM lengths differ during downmix".into());
    }
    let mut output = Vec::with_capacity(left_values.len() * 4);
    for (left, right) in left_values.into_iter().zip(right_values) {
        let average = divide_ties_even_i128(i128::from(left) + i128::from(right), 2);
        let average = i32::try_from(average).map_err(|_| "Q4.28 downmix overflow")?;
        output.extend_from_slice(&average.to_le_bytes());
    }
    Ok(output)
}

fn decode_source_pcm_q28(bytes: &[u8], bits: u8) -> Result<Vec<i32>, String> {
    let mut output = Vec::new();
    match bits {
        16 if bytes.len() % 2 == 0 => {
            output.reserve(bytes.len() / 2);
            for value in bytes.chunks_exact(2) {
                let value = i16::from_le_bytes([value[0], value[1]]) as i32;
                output.push(value << 13);
            }
        }
        24 if bytes.len() % 3 == 0 => {
            output.reserve(bytes.len() / 3);
            for value in bytes.chunks_exact(3) {
                let raw =
                    i32::from(value[0]) | (i32::from(value[1]) << 8) | (i32::from(value[2]) << 16);
                // Convert the 24-bit two's-complement value to i32 without
                // overflowing during sign extension in debug builds.
                let signed = ((raw as u32) << 8) as i32 >> 8;
                output.push(signed << 5);
            }
        }
        _ => return Err("Stereo Pair PCM has an invalid 16/24-bit byte length".into()),
    }
    Ok(output)
}

fn divide_ties_even_i128(value: i128, divisor: i128) -> i128 {
    let quotient = value / divisor;
    let remainder = value % divisor;
    if remainder == 0 {
        return quotient;
    }
    let magnitude = remainder.abs() * 2;
    if magnitude < divisor || (magnitude == divisor && quotient % 2 == 0) {
        quotient
    } else {
        quotient + value.signum()
    }
}

pub fn plan(root: &Path, options: &CompileOptions) -> Result<CompilePlan, String> {
    // Planning always reports the approximation requirements; only a real
    // compilation requires the caller to opt in explicitly.
    let mut planning_options = options.clone();
    planning_options.approximate = true;
    let loaded = LoadedIr::load(root, &planning_options)?;
    make_plan(
        &loaded,
        options,
        &command_version("rustc")?,
        "wasm32-unknown-unknown",
    )
}

pub fn compile(
    root: &Path,
    output: &Path,
    options: &CompileOptions,
) -> Result<CompileResult, String> {
    let loaded = LoadedIr::load(root, options)?;
    let rustc_version = command_version("rustc")?;
    if !rustc_version.starts_with("rustc 1.85.1 ") {
        return Err(format!(
            "Guest builds require pinned rustc 1.85.1; found {rustc_version}"
        ));
    }
    let plan = make_plan(&loaded, options, &rustc_version, "wasm32-unknown-unknown")?;
    let out_parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let out_parent = fs::canonicalize(out_parent)
        .map_err(|error| format!("cannot resolve Bundle output parent: {error}"))?;
    if !out_parent.is_dir() {
        return Err("Bundle output parent is not a directory".into());
    }
    let leaf = output
        .file_name()
        .ok_or("Bundle output must name a new directory")?;
    let final_path = out_parent.join(leaf);
    if fs::symlink_metadata(&final_path).is_ok() {
        return Err(format!(
            "Bundle output already exists; refusing overwrite: {}",
            final_path.display()
        ));
    }
    let stage = make_stage(&out_parent, leaf)?;
    let result = build_bundle(&loaded, &plan, options, &rustc_version, &stage);
    match result {
        Ok(result) => {
            if fs::symlink_metadata(&final_path).is_ok() {
                let _ = fs::remove_dir_all(&stage);
                return Err("Bundle output appeared concurrently; refusing overwrite".into());
            }
            if let Err(error) = fs::remove_dir_all(stage.join("guest-build")) {
                let _ = fs::remove_dir_all(&stage);
                return Err(format!(
                    "cannot remove temporary Guest build files: {error}"
                ));
            }
            fs::rename(&stage, &final_path).map_err(|error| {
                let _ = fs::remove_dir_all(&stage);
                format!("cannot publish Bundle: {error}")
            })?;
            Ok(CompileResult {
                output: final_path,
                ..result
            })
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&stage);
            Err(error)
        }
    }
}

fn make_plan(
    loaded: &LoadedIr,
    options: &CompileOptions,
    rustc_version: &str,
    target: &str,
) -> Result<CompilePlan, String> {
    let guest_source_sha256 = guest_source_hash()?;
    let identity_input = BuildIdentityInput {
        source_sf2_sha256: &loaded.manifest.source_sf2_sha256,
        selection_identity_sha256: &loaded.manifest.selection_identity_sha256,
        selection_index: loaded.selection_index,
        zone_index: loaded.zone_index,
        sample_sha256: &loaded.sample.sha256,
        instrument_document_sha256: &loaded.instruments_document_sha256,
        playback_engine_version: if loaded.multi_zone_engine {
            MULTI_ZONE_ENGINE_VERSION
        } else {
            ENGINE_VERSION
        },
        compiler_version: env!("CARGO_PKG_VERSION"),
        guest_source_sha256: &guest_source_sha256,
        rustc_version,
        target,
        approximation_mode: if loaded.multi_zone_engine {
            "sf4-multizone-engine-2-explicit-approximation"
        } else {
            "sf4-zone-engine-1-explicit-approximation"
        },
        ignore_loop: options.ignore_loop,
        downmix_stereo: options.downmix_stereo,
        abi_version: ABI_VERSION,
    };
    let bytes = serde_json::to_vec(&identity_input).map_err(|error| error.to_string())?;
    let mut build_identity = hash_bytes(&bytes);
    if loaded.multi_zone_engine {
        let zone_hash = hash_bytes(
            &serde_json::to_vec(&loaded.runtime_zones).map_err(|error| error.to_string())?,
        );
        let pcm_hash = hash_bytes(&loaded.embedded_pcm);
        build_identity = hash_bytes(
            format!("{MULTI_ZONE_ENGINE_VERSION}:{build_identity}:{zone_hash}:{pcm_hash}")
                .as_bytes(),
        );
    }
    let plugin_id = format!("org.functone.sf2.{}", &build_identity[..47]);
    if plugin_id.len() != 64 {
        return Err("generated Plugin ID is outside the ABI v1 identifier limit".into());
    }
    let pcm_bytes = loaded.embedded_pcm.len() as u64;
    let unique_sample_count = loaded
        .runtime_zones
        .iter()
        .map(|zone| zone.sample_index)
        .collect::<BTreeSet<_>>()
        .len();
    let stereo_pair_count = loaded
        .runtime_zones
        .iter()
        .filter(|zone| zone.stereo_pair)
        .count();
    let mut unique_source_samples = BTreeSet::new();
    let mut mono_samples = BTreeSet::new();
    for zone in &loaded.runtime_zones {
        if zone.stereo_pair {
            unique_source_samples.insert(zone.sample_index);
            let left = loaded
                .manifest
                .samples
                .iter()
                .find(|sample| sample.sample_index == zone.sample_index)
                .ok_or("downmixed Pair left Sample is missing from Manifest")?;
            unique_source_samples.insert(usize::from(left.linked_sample_index));
        } else {
            unique_source_samples.insert(zone.sample_index);
            mono_samples.insert(zone.sample_index);
        }
    }
    let plan_zones = if loaded.all_zones {
        loaded.selection.zones.iter().collect::<Vec<_>>()
    } else {
        vec![&loaded.zone]
    };
    let generator_ids = plan_zones
        .iter()
        .flat_map(|zone| zone.generator_resolution_inputs.iter())
        .map(|item| item.operator)
        .collect::<BTreeSet<_>>();
    let supported_generators = generator_ids
        .iter()
        .copied()
        .filter(|operator| supported_generator(*operator, loaded.multi_zone_engine))
        .collect::<Vec<_>>();
    let unsupported_generators = generator_ids
        .iter()
        .copied()
        .filter(|operator| !supported_generator(*operator, loaded.multi_zone_engine))
        .collect::<Vec<_>>();
    let max_simultaneous_layers = max_simultaneous_layers(&loaded.runtime_zones);
    if max_simultaneous_layers > MAX_SIMULTANEOUS_LAYERS {
        return Err(format!(
            "selection can trigger {max_simultaneous_layers} simultaneous layers; supported maximum is {MAX_SIMULTANEOUS_LAYERS}"
        ));
    }
    let estimated_descriptor_bytes = (loaded.runtime_zones.len() as u64)
        .checked_mul(ESTIMATED_ZONE_DESCRIPTOR_BYTES)
        .ok_or("Zone descriptor estimate overflow")?;
    let estimated_guest_memory_bytes = pcm_bytes
        .checked_add(estimated_descriptor_bytes)
        .and_then(|bytes| bytes.checked_add(256 * 1024))
        .ok_or("Guest Memory estimate overflow")?;
    if estimated_guest_memory_bytes > MAX_GUEST_MEMORY_BYTES {
        return Err(format!(
            "estimated Guest Memory {} exceeds Host limit {}",
            estimated_guest_memory_bytes, MAX_GUEST_MEMORY_BYTES
        ));
    }
    Ok(CompilePlan {
        ir_schema_version: IR_SCHEMA_VERSION,
        selection_index: loaded.selection_index,
        zone_index: loaded.zone_index,
        zone_count: loaded.runtime_zones.len(),
        available_zone_count: loaded.selection.zones.len(),
        selection_kind: loaded.selection.kind.clone(),
        selection_name: loaded.selection.name.clone(),
        selected_percussion_note: loaded.selected_percussion_note,
        selected_key_range: loaded.zone.key_range,
        selected_velocity_range: loaded.zone.velocity_range,
        sample_index: loaded.sample.sample_index,
        sample_frames: loaded.sample.frames,
        effective_frames: loaded.zone.effective_sample_range[1]
            - loaded.zone.effective_sample_range[0],
        sample_rate: loaded.sample.sample_rate,
        pcm_bits: loaded.sample.pcm_bits,
        embedded_pcm_bytes: pcm_bytes,
        estimated_module_bytes: pcm_bytes.saturating_add(512 * 1024),
        selection_identity_sha256: loaded.manifest.selection_identity_sha256.clone(),
        plugin_build_identity_sha256: build_identity,
        plugin_id,
        approximation_required: true,
        ignored_features: loaded.ignored_features.clone(),
        supported_generators,
        unsupported_generators,
        loop_modes: loaded
            .runtime_zones
            .iter()
            .map(|zone| match zone.sample_mode {
                0 => "no_loop".into(),
                1 => "continuous_loop".into(),
                3 => "loop_until_release".into(),
                _ => "invalid".into(),
            })
            .collect(),
        embedded_unique_samples: unique_sample_count,
        stereo_pair_count,
        mono_sample_count: mono_samples.len(),
        unique_pcm_sample_count: unique_source_samples.len(),
        logical_layer_count: loaded.runtime_zones.len(),
        downmix_method: if loaded.downmix_stereo {
            if stereo_pair_count == 0 {
                "requested_but_no_stereo_pair_selected".into()
            } else {
                "q4_28_left_plus_right_divided_by_two_ties_even".into()
            }
        } else {
            "none".into()
        },
        max_simultaneous_layers,
        estimated_descriptor_bytes,
        estimated_guest_memory_bytes,
        all_zones: loaded.all_zones,
        zone_ranges: loaded
            .runtime_zones
            .iter()
            .enumerate()
            .map(|(zone_index, zone)| ZoneRangePlan {
                zone_index,
                sample_index: zone.sample_index,
                sample_rate: zone.sample_rate,
                key_range: zone.key_range,
                velocity_range: zone.velocity_range,
                loop_mode: match zone.sample_mode {
                    0 => "no_loop",
                    1 => "continuous_loop",
                    3 => "loop_until_release",
                    _ => "invalid",
                }
                .into(),
                envelope_enabled: zone.envelope_enabled,
                envelope: zone.envelope,
                keynum_to_hold_timecents_per_key: zone.keynum_to_hold_timecents_per_key,
                keynum_to_decay_timecents_per_key: zone.keynum_to_decay_timecents_per_key,
                effective_frames: zone.effective_end - zone.effective_start,
            })
            .collect(),
        max_process_block_frames: 4096,
        max_embedded_pcm_bytes: MAX_EMBEDDED_PCM_BYTES,
        max_module_bytes: MAX_MODULE_BYTES,
        max_guest_memory_bytes: MAX_GUEST_MEMORY_BYTES,
        warnings: loaded.warnings.clone(),
    })
}

fn max_simultaneous_layers(zones: &[RuntimeZone]) -> usize {
    (0_u16..=127)
        .flat_map(|key| (0_u16..=127).map(move |velocity| (key, velocity)))
        .map(|(key, velocity)| {
            zones
                .iter()
                .filter(|zone| {
                    key >= u16::from(zone.key_range[0])
                        && key <= u16::from(zone.key_range[1])
                        && velocity >= u16::from(zone.velocity_range[0])
                        && velocity <= u16::from(zone.velocity_range[1])
                })
                .count()
        })
        .max()
        .unwrap_or(0)
}

fn build_bundle(
    loaded: &LoadedIr,
    plan: &CompilePlan,
    options: &CompileOptions,
    rustc_version: &str,
    stage: &Path,
) -> Result<CompileResult, String> {
    let source_root = compiler_source_root();
    let guest_dir = stage.join("guest-build/project/guest");
    fs::create_dir_all(guest_dir.join("src"))
        .map_err(|error| format!("cannot create Guest staging directory: {error}"))?;
    for (source, destination) in [
        ("guest/Cargo.toml", guest_dir.join("Cargo.toml")),
        ("guest/Cargo.lock", guest_dir.join("Cargo.lock")),
        ("guest/src/lib.rs", guest_dir.join("src/lib.rs")),
    ] {
        fs::copy(source_root.join(source), &destination).map_err(|error| {
            format!(
                "cannot stage Guest input {}: {error}",
                destination.display()
            )
        })?;
    }
    let vendor_dir = guest_dir
        .parent()
        .ok_or("staged Guest parent path is missing")?
        .join("vendor");
    for (source, destination) in [
        (
            "vendor/functone-plugin-api/Cargo.toml",
            vendor_dir.join("functone-plugin-api/Cargo.toml"),
        ),
        (
            "vendor/functone-plugin-api/src/lib.rs",
            vendor_dir.join("functone-plugin-api/src/lib.rs"),
        ),
        (
            "vendor/functone-plugin-sdk/Cargo.toml",
            vendor_dir.join("functone-plugin-sdk/Cargo.toml"),
        ),
        (
            "vendor/functone-plugin-sdk/src/lib.rs",
            vendor_dir.join("functone-plugin-sdk/src/lib.rs"),
        ),
    ] {
        let parent = destination
            .parent()
            .ok_or("Guest vendor destination has no parent")?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create vendored SDK directory: {error}"))?;
        fs::copy(source_root.join(source), &destination)
            .map_err(|error| format!("cannot stage vendored SDK input: {error}"))?;
    }
    write_guest_data(loaded, &guest_dir.join("src"))?;
    let target_dir = guest_dir.join("target");
    let mut command = Command::new("cargo");
    command
        .arg("build")
        .arg("--offline")
        .arg("--locked")
        .arg("--release")
        .arg("--target")
        .arg("wasm32-unknown-unknown")
        .arg("--manifest-path")
        .arg(guest_dir.join("Cargo.toml"))
        .env("RUSTC", "rustc")
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("CARGO_INCREMENTAL", "0")
        .env("SOURCE_DATE_EPOCH", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .env(
            "RUSTFLAGS",
            "-C link-arg=--export-memory -C link-arg=--max-memory=67108864 -C strip=symbols",
        );
    let result = command
        .output()
        .map_err(|error| format!("cannot execute offline Guest Cargo build: {error}"))?;
    if !result.status.success() {
        return Err(format!(
            "Guest WASM build failed:\n{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    let built_module =
        target_dir.join("wasm32-unknown-unknown/release/functone_sf2_one_shot_guest.wasm");
    let module_bytes = fs::read(&built_module)
        .map_err(|error| format!("cannot read built WASM module: {error}"))?;
    if module_bytes.is_empty() || module_bytes.len() as u64 > MAX_MODULE_BYTES {
        return Err(format!(
            "Guest Module size {} exceeds the Host's 32 MiB limit",
            module_bytes.len()
        ));
    }
    let module_sha256 = hash_bytes(&module_bytes);
    let plugin_version = PLUGIN_VERSION.to_owned();
    let manifest = PluginManifest {
        manifest_version: 1,
        plugin_id: &plan.plugin_id,
        plugin_version: &plugin_version,
        abi_version: ABI_VERSION,
        module: "module.wasm",
        sha256: &module_sha256,
        kind: "source",
        reproducibility: "impure",
        audio: AudioPorts {
            inputs: Vec::new(),
            outputs: vec![AudioPort {
                id: "audio",
                channels: [1],
            }],
        },
        parameters: Vec::new(),
        capabilities: vec!["source", "sf2_zone_sample_playback"],
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    let manifest_sha256 = hash_bytes(&manifest_bytes);
    write_new(stage.join("module.wasm"), &module_bytes)?;
    write_new(stage.join("plugin.json"), &manifest_bytes)?;
    let provenance = Provenance {
        provenance_version: 1,
        source_sf2_sha256: loaded.manifest.source_sf2_sha256.clone(),
        selection_identity_sha256: loaded.manifest.selection_identity_sha256.clone(),
        plugin_build_identity_sha256: plan.plugin_build_identity_sha256.clone(),
        plugin_id: plan.plugin_id.clone(),
        plugin_version: plugin_version.clone(),
        module_sha256: module_sha256.clone(),
        manifest_sha256: manifest_sha256.clone(),
        selection_index: loaded.selection_index,
        zone_index: loaded.zone_index,
        all_zones: loaded.all_zones,
        zone_count: loaded.runtime_zones.len(),
        unique_sample_count: loaded
            .runtime_zones
            .iter()
            .map(|zone| zone.sample_index)
            .collect::<BTreeSet<_>>()
            .len(),
        stereo_pair_count: plan.stereo_pair_count,
        downmix_method: plan.downmix_method.clone(),
        selection_kind: loaded.selection.kind.clone(),
        selection_name: loaded.selection.name.clone(),
        selection_bank: loaded.selection.bank,
        selection_program: loaded.selection.program,
        selected_percussion_note: loaded.selected_percussion_note,
        sample_index: loaded.sample.sample_index,
        sample_sha256: loaded.sample.sha256.clone(),
        playback_engine_version: if loaded.multi_zone_engine {
            MULTI_ZONE_ENGINE_VERSION
        } else {
            ENGINE_VERSION
        }
        .into(),
        abi_version: ABI_VERSION,
        target: "wasm32-unknown-unknown".into(),
        rustc_version: rustc_version.to_owned(),
        approximation_mode: if loaded.multi_zone_engine {
            "sf4-multizone-engine-2-explicit-approximation"
        } else {
            "sf4-zone-engine-1-explicit-approximation"
        }
        .into(),
        ignored_features: plan.ignored_features.clone(),
        note_duration_contract: "Host frames determine output extent. The Plugin cannot extend the Note or Project tail; bind frames to gate_frames plus a Release Envelope when the Sample should continue through release.".into(),
    };
    let provenance_bytes =
        serde_json::to_vec_pretty(&provenance).map_err(|error| error.to_string())?;
    write_new(stage.join("provenance.json"), &provenance_bytes)?;
    let _ = options;
    Ok(CompileResult {
        plan: plan.clone(),
        plugin_version,
        module_sha256,
        manifest_sha256,
        module_bytes: module_bytes.len() as u64,
        guest_memory_limit_bytes: MAX_GUEST_MEMORY_BYTES,
        output: stage.to_path_buf(),
    })
}

fn write_guest_data(loaded: &LoadedIr, source_dir: &Path) -> Result<(), String> {
    let pcm = if loaded.multi_zone_engine {
        &loaded.embedded_pcm
    } else {
        &loaded.sample_pcm
    };
    write_new(source_dir.join("sample.raw"), pcm)?;
    let zones = if loaded.multi_zone_engine {
        loaded
            .runtime_zones
            .iter()
            .map(|zone| {
                format!(
                    "crate::ZoneDescriptor {{ pcm_offset_bytes: {}, pcm_bits: {}, sample_rate: {}, sample_frames: {}, effective_start: {}, effective_end: {}, root_key: {}, scale_tuning: {:.17}, tuning_cents: {:.17}, attenuation: {:.17}, key_range: [{}, {}], velocity_range: [{}, {}], sample_mode: {}, loop_range: [{}, {}], envelope_enabled: {}, envelope: [{:.17}, {:.17}, {:.17}, {:.17}, {:.17}, {:.17}], keynum_to_hold_timecents_per_key: {}, keynum_to_decay_timecents_per_key: {} }}",
                    zone.pcm_offset_bytes,
                    zone.pcm_bits,
                    zone.sample_rate,
                    zone.sample_frames,
                    zone.effective_start,
                    zone.effective_end,
                    zone.root_key,
                    zone.scale_tuning,
                    zone.tuning_cents,
                    zone.attenuation,
                    zone.key_range[0],
                    zone.key_range[1],
                    zone.velocity_range[0],
                    zone.velocity_range[1],
                    zone.sample_mode,
                    zone.loop_range[0],
                    zone.loop_range[1],
                    zone.envelope_enabled,
                    zone.envelope[0],
                    zone.envelope[1],
                    zone.envelope[2],
                    zone.envelope[3],
                    zone.envelope[4],
                    zone.envelope[5],
                    zone.keynum_to_hold_timecents_per_key,
                    zone.keynum_to_decay_timecents_per_key,
                )
            })
            .collect::<Vec<_>>()
            .join(",\n")
    } else {
        String::new()
    };
    let constants = format!(
        "pub const PCM_BITS: u8 = {};\npub const PCM_SAMPLE_RATE: u32 = {};\npub const PCM_FRAMES: u32 = {};\npub const ROOT_KEY: f64 = {:.17};\npub const SCALE_TUNING: f64 = {:.17};\npub const TUNING_CENTS: f64 = {:.17};\npub const ATTENUATION: f64 = {:.17};\npub const VELOCITY_RANGE: [u8; 2] = [{}, {}];\npub const KEY_RANGE: [u8; 2] = [{}, {}];\npub const SAMPLE_MODE: u16 = {};\npub const LOOP_RANGE: [u32; 2] = [{}, {}];\npub const ENVELOPE_ENABLED: bool = {};\npub const ENVELOPE_SECONDS: [f64; 6] = [{:.17}, {:.17}, {:.17}, {:.17}, {:.17}, {:.17}];\npub const MULTI_ZONE: bool = {};\npub static ZONES: &[crate::ZoneDescriptor] = &[{}];\npub static PCM: &[u8] = include_bytes!(\"sample.raw\");\n",
        loaded.sample.pcm_bits,
        loaded.sample.sample_rate,
        loaded.zone.effective_sample_range[1] - loaded.zone.effective_sample_range[0],
        f64::from(loaded.root_key),
        loaded.scale_tuning,
        loaded.tuning_cents,
        loaded.attenuation,
        loaded.zone.velocity_range[0],
        loaded.zone.velocity_range[1],
        loaded.zone.key_range[0],
        loaded.zone.key_range[1],
        loaded.sample_mode,
        loaded.effective_loop_range.map_or(0, |range| range[0]),
        loaded.effective_loop_range.map_or(0, |range| range[1]),
        loaded.envelope_enabled,
        loaded.envelope[0],
        loaded.envelope[1],
        loaded.envelope[2],
        loaded.envelope[3],
        loaded.envelope[4],
        loaded.envelope[5],
        loaded.multi_zone_engine,
        zones,
    );
    write_new(source_dir.join("embedded.rs"), constants.as_bytes())
}

fn validate_selection_identity(manifest: &IrManifest) -> Result<(), String> {
    let mut programs = manifest.settings.selected_programs.clone();
    let mut drums = manifest.settings.selected_drums.clone();
    if programs.iter().any(|value| *value > 127) || drums.iter().any(|value| *value > 127) {
        return Err("IR selection bitmap contains a value outside MIDI 0..=127".into());
    }
    let original_programs = programs.clone();
    let original_drums = drums.clone();
    programs.sort_unstable();
    programs.dedup();
    drums.sort_unstable();
    drums.dedup();
    if programs != original_programs || drums != original_drums {
        return Err("IR selection lists are not canonical sorted unique values".into());
    }
    if hex(&make_bitmap(&programs)) != manifest.program_bitmap
        || hex(&make_bitmap(&drums)) != manifest.percussion_bitmap
    {
        return Err("IR bitmap does not match its normalized selection list".into());
    }
    let input = SelectionIdentityInput {
        source_sf2_sha256: &manifest.source_sf2_sha256,
        program_bitmap: &manifest.program_bitmap,
        percussion_bitmap: &manifest.percussion_bitmap,
        melodic_bank: manifest.settings.melodic_bank,
        percussion_bank: manifest.settings.drum_bank,
        percussion_preset: manifest.settings.drum_preset,
        extraction_profile_version: manifest.extraction_profile_version,
        sample_encoding: &manifest.settings.sample_encoding,
    };
    let identity = hash_bytes(&serde_json::to_vec(&input).map_err(|error| error.to_string())?);
    // SF1 v1 stored PCM16/PCM24 in upper case in the Manifest but used a
    // lower-case string in the Selection Identity input. Accept both exact
    // historical encodings while continuing to verify every other field.
    let lower_encoding = manifest.settings.sample_encoding.to_ascii_lowercase();
    let legacy_identity = hash_bytes(
        &serde_json::to_vec(&SelectionIdentityInput {
            source_sf2_sha256: &manifest.source_sf2_sha256,
            program_bitmap: &manifest.program_bitmap,
            percussion_bitmap: &manifest.percussion_bitmap,
            melodic_bank: manifest.settings.melodic_bank,
            percussion_bank: manifest.settings.drum_bank,
            percussion_preset: manifest.settings.drum_preset,
            extraction_profile_version: manifest.extraction_profile_version,
            sample_encoding: &lower_encoding,
        })
        .map_err(|error| error.to_string())?,
    );
    if identity != manifest.selection_identity_sha256
        && legacy_identity != manifest.selection_identity_sha256
    {
        return Err("IR Selection Identity SHA-256 mismatch".into());
    }
    let selected_identity = &manifest.selection_identity_sha256;
    if manifest.candidate_plugin_id != format!("org.functone.sf2.{}", &selected_identity[..47]) {
        return Err("IR Candidate Plugin ID does not match Selection Identity".into());
    }
    Ok(())
}

fn validate_selection_table(manifest: &IrManifest) -> Result<(), String> {
    let expected_count = manifest
        .settings
        .selected_programs
        .len()
        .checked_add(manifest.settings.selected_drums.len())
        .ok_or("IR selected sound count overflow")?;
    if manifest.selections.len() != expected_count {
        return Err("IR selection table does not match its Program/Drum selection lists".into());
    }
    for (index, selection) in manifest.selections.iter().enumerate() {
        let valid = if let Some(program) = manifest.settings.selected_programs.get(index) {
            selection.kind == "melodic_program"
                && selection.bank == manifest.settings.melodic_bank
                && selection.program == *program
        } else {
            let drum_index = index - manifest.settings.selected_programs.len();
            selection.kind == "percussion_note"
                && selection.bank == manifest.settings.drum_bank
                && u16::from(selection.program) == manifest.settings.drum_preset
                && manifest.settings.selected_drums.get(drum_index).is_some()
        };
        if !valid {
            return Err(format!(
                "IR selection {index} does not match its declared Program or percussion Preset"
            ));
        }
    }
    Ok(())
}

fn validate_wav_header(path: &Path, sample: &IrSampleFile) -> Result<(), String> {
    let mut file = File::open(path).map_err(|error| format!("cannot read Sample WAV: {error}"))?;
    let mut header = [0_u8; 44];
    file.read_exact(&mut header)
        .map_err(|error| format!("truncated Sample WAV: {error}"))?;
    let u16_at = |offset| u16::from_le_bytes([header[offset], header[offset + 1]]);
    let u32_at =
        |offset| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap_or([0; 4]));
    let data_bytes = sample
        .frames
        .checked_mul(u32::from(sample.pcm_bits / 8))
        .ok_or("WAV data length overflow")?;
    let expected_size = 44_u64 + u64::from(data_bytes) + u64::from(data_bytes % 2);
    let file_size = file.metadata().map_err(|error| error.to_string())?.len();
    if &header[..4] != b"RIFF"
        || &header[8..12] != b"WAVE"
        || &header[12..16] != b"fmt "
        || &header[36..40] != b"data"
        || u64::from(u32_at(4)) + 8 != file_size
        || u32_at(16) != 16
        || u16_at(20) != 1
        || u16_at(22) != 1
        || u32_at(24) != sample.sample_rate
        || u16_at(34) != u16::from(sample.pcm_bits)
        || u32_at(40) != data_bytes
        || expected_size != file_size
    {
        return Err(format!(
            "Sample {} WAV format/size differs from IR metadata",
            sample.sample_index
        ));
    }
    Ok(())
}

fn checked_ir_file(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = root.join(name);
    let meta =
        fs::symlink_metadata(&path).map_err(|error| format!("cannot inspect {name}: {error}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_IR_JSON_BYTES {
        return Err(format!(
            "{name} must be a bounded regular file, not a symlink"
        ));
    }
    Ok(path)
}

fn checked_ir_directory(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = root.join(name);
    let meta =
        fs::symlink_metadata(&path).map_err(|error| format!("cannot inspect {name}: {error}"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!("{name} must be a real directory, not a symlink"));
    }
    Ok(path)
}

fn checked_sample_path(root: &Path, samples_dir: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("IR Sample path must be a normalized relative path".into());
    }
    let mut current = root.to_path_buf();
    for component in path.components() {
        let Component::Normal(part) = component else {
            return Err("invalid Sample path component".into());
        };
        current.push(part);
        let meta = fs::symlink_metadata(&current)
            .map_err(|error| format!("cannot inspect IR Sample path: {error}"))?;
        if meta.file_type().is_symlink() {
            return Err("IR Sample paths may not contain symlinks".into());
        }
    }
    let canonical = fs::canonicalize(&current)
        .map_err(|error| format!("cannot resolve IR Sample path: {error}"))?;
    if !canonical.starts_with(root) || !canonical.starts_with(samples_dir) || !canonical.is_file() {
        return Err("IR Sample resolves outside its samples directory".into());
    }
    Ok(canonical)
}

fn read_sample_range(
    root: &Path,
    sample: &IrSampleFile,
    start: u32,
    end: u32,
) -> Result<Vec<u8>, String> {
    if start >= end || end > sample.frames || !matches!(sample.pcm_bits, 16 | 24) {
        return Err("requested Sample PCM range is invalid".into());
    }
    let samples_dir = checked_ir_directory(root, "samples")?;
    let path = checked_sample_path(root, &samples_dir, &sample.file)?;
    let bytes_per_frame = u64::from(sample.pcm_bits / 8);
    let byte_start = u64::from(start)
        .checked_mul(bytes_per_frame)
        .and_then(|value| value.checked_add(44))
        .ok_or("WAV Sample Start offset overflow")?;
    let byte_len = u64::from(end - start)
        .checked_mul(bytes_per_frame)
        .ok_or("embedded PCM size overflow")?;
    let mut file = File::open(path).map_err(|error| format!("cannot open Sample PCM: {error}"))?;
    file.seek(SeekFrom::Start(byte_start))
        .map_err(|error| format!("cannot seek Sample PCM: {error}"))?;
    let mut bytes = vec![0; usize::try_from(byte_len).map_err(|_| "PCM range exceeds platform")?];
    file.read_exact(&mut bytes)
        .map_err(|error| format!("cannot read Sample PCM: {error}"))?;
    Ok(bytes)
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut file =
        File::open(path).map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    let length = file.metadata().map_err(|error| error.to_string())?.len();
    if length > limit || length > usize::MAX as u64 {
        return Err(format!(
            "{} exceeds the configured input limit",
            path.display()
        ));
    }
    let mut bytes = Vec::with_capacity(length as usize);
    file.read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    if bytes.len() as u64 != length {
        return Err(format!("{} changed while being read", path.display()));
    }
    Ok(bytes)
}

fn hash_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot hash {}: {error}", path.display()))?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn hash_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn valid_sha(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn make_bitmap(values: &[u8]) -> [u8; 16] {
    let mut bitmap = [0_u8; 16];
    for value in values {
        bitmap[usize::from(*value) / 8] |= 1 << (*value % 8);
    }
    bitmap
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn find_generator(generators: &[IrGenerator], operator: u16) -> Option<&IrGenerator> {
    generators
        .iter()
        .find(|generator| generator.operator == operator)
}

/// Total playback tuning offset in cents for one Zone.
///
/// The Sample Header `chPitchCorrection` is, per the SF2 specification,
/// "a pitch correction in cents that should be applied to the sample on
/// playback" (a sample recorded 4 cents sharp carries a correction of
/// -4), so it is *added* with its sign, exactly like the coarseTune and
/// fineTune generators. Subtracting it doubles the recorded pitch error
/// instead of cancelling it.
fn resolved_tuning_cents(coarse_tune: i32, fine_tune: i32, pitch_correction: i8) -> f64 {
    f64::from(coarse_tune) * 100.0 + f64::from(fine_tune) + f64::from(pitch_correction)
}

fn generator_value(zone: &IrZone, operator: u16) -> Option<i32> {
    let instrument = find_generator(&zone.instrument_local_generators, operator)
        .or_else(|| find_generator(&zone.instrument_global_generators, operator));
    let preset = find_generator(&zone.preset_local_generators, operator)
        .or_else(|| find_generator(&zone.preset_global_generators, operator));
    let convert = |generator: &IrGenerator| match generator.amount {
        IrAmount::Signed(value) => Some(i32::from(value)),
        IrAmount::Unsigned(value) => Some(i32::from(value)),
        IrAmount::Range(_) => None,
    };
    match (instrument.and_then(convert), preset.and_then(convert)) {
        (Some(base), Some(add)) => base.checked_add(add),
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}

fn generator_substitution(zone: &IrZone, operator: u16) -> Option<i32> {
    find_generator(&zone.instrument_local_generators, operator)
        .or_else(|| find_generator(&zone.instrument_global_generators, operator))
        .and_then(|generator| match generator.amount {
            IrAmount::Signed(value) => Some(i32::from(value)),
            IrAmount::Unsigned(value) => Some(i32::from(value)),
            IrAmount::Range(_) => None,
        })
}

fn generator_sample_mode(zone: &IrZone) -> Option<u16> {
    generator_substitution(zone, 54).and_then(|value| u16::try_from(value).ok())
}

fn supported_generator(operator: u16, multi_zone_engine: bool) -> bool {
    matches!(
        operator,
        0..=4 | 12 | 33..=38 | 41 | 43 | 44 | 45 | 48 | 50 | 51 | 52 | 53 | 54 | 56 | 58
    ) || (multi_zone_engine && matches!(operator, 39 | 40))
}

fn timecents_seconds(operator: u16, value: i32, exact_endpoint: bool) -> Result<f64, String> {
    let max = match operator {
        33 | 35 => 5_000,
        34 | 36 | 38 => 8_000,
        _ => {
            return Err(format!(
                "Generator {operator} is not a Volume Envelope time"
            ))
        }
    };
    if value == i16::MIN as i32 && matches!(operator, 33..=35) {
        return Ok(0.0);
    }
    if !(-12_000..=max).contains(&value) {
        return Err(format!(
            "Volume Envelope Generator {operator} timecents value {value} is outside -12000..={max}"
        ));
    }
    let seconds = 2.0_f64.powf(f64::from(value) / 1200.0);
    if !seconds.is_finite() {
        return Err(format!(
            "Volume Envelope Generator {operator} time is non-finite"
        ));
    }
    // Engine 1 historically collapsed the legal <1 ms endpoint to zero.
    // Engine 2 uses the specified exponential time conversion.
    Ok(if value == -12_000 && !exact_endpoint {
        0.0
    } else {
        seconds
    })
}

fn guest_source_hash() -> Result<String, String> {
    let source_root = compiler_source_root();
    let mut paths = vec![
        PathBuf::from("guest/Cargo.toml"),
        PathBuf::from("guest/Cargo.lock"),
        PathBuf::from("guest/src/lib.rs"),
        PathBuf::from("vendor/functone-plugin-api/Cargo.toml"),
        PathBuf::from("vendor/functone-plugin-api/src/lib.rs"),
        PathBuf::from("vendor/functone-plugin-sdk/Cargo.toml"),
        PathBuf::from("vendor/functone-plugin-sdk/src/lib.rs"),
    ];
    paths.sort();
    let mut hash = Sha256::new();
    for path in paths {
        let bytes = fs::read(source_root.join(&path))
            .map_err(|error| format!("cannot read Guest source {}: {error}", path.display()))?;
        let name = path.to_string_lossy();
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn compiler_source_root() -> PathBuf {
    if let Some(path) = std::env::var_os("FUNCTONE_SF2_COMPILER_SOURCE_DIR") {
        return PathBuf::from(path);
    }
    if let Ok(executable) = std::env::current_exe() {
        if let Some(prefix) = executable.parent().and_then(Path::parent) {
            let installed = prefix.join("share/functone-sf2/compiler");
            if installed.join("guest/Cargo.toml").is_file() {
                return installed;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn command_version(command: &str) -> Result<String, String> {
    let result = Command::new(command)
        .arg("--version")
        .output()
        .map_err(|error| format!("cannot run {command} --version: {error}"))?;
    if !result.status.success() {
        return Err(format!("{command} --version failed"));
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

fn make_stage(parent: &Path, leaf: &std::ffi::OsStr) -> Result<PathBuf, String> {
    let name = leaf.to_string_lossy();
    for _ in 0..32 {
        let index = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".{name}.sf2-build-{}-{index}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("cannot create Bundle staging directory: {error}")),
        }
    }
    Err("cannot allocate unique Bundle staging directory".into())
}

fn write_new(path: PathBuf, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    file.sync_all()
        .map_err(|error| format!("cannot sync {}: {error}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn pitch_correction_is_added_with_its_sign() {
        // SF2: chPitchCorrection is applied on playback with its sign
        // (recorded 4 cents sharp -> correction -4 -> play 4 cents flat).
        assert_eq!(resolved_tuning_cents(0, 0, -4), -4.0);
        assert_eq!(resolved_tuning_cents(0, 0, 49), 49.0);
        assert_eq!(resolved_tuning_cents(1, -15, 0), 85.0);
        assert_eq!(resolved_tuning_cents(-2, 30, -47), -217.0);
    }

    fn set_synthetic_pitch_metadata(root: &Path, pitch_correction: i8, coarse: i16, fine: i16) {
        for name in ["manifest.json", "instruments.json"] {
            let path = root.join(name);
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let zone = &mut document["selections"][0]["zones"][0];
            zone["sample_header"]["pitch_correction"] = serde_json::json!(pitch_correction);
            zone["instrument_local_generators"] = serde_json::json!([
                {"operator": 51, "amount": {"kind": "signed", "value": coarse}},
                {"operator": 52, "amount": {"kind": "signed", "value": fine}}
            ]);
            if name == "manifest.json" {
                document["samples"][0]["pitch_correction"] = serde_json::json!(pitch_correction);
            }
            fs::write(path, serde_json::to_vec(&document).unwrap()).unwrap();
        }
    }

    fn read_pcm24(bytes: &[u8]) -> Vec<i32> {
        assert_eq!(&bytes[..4], b"RIFF");
        bytes[44..]
            .chunks_exact(3)
            .map(|sample| {
                let raw = u32::from(sample[0])
                    | (u32::from(sample[1]) << 8)
                    | (u32::from(sample[2]) << 16);
                ((raw << 8) as i32) >> 8
            })
            .collect()
    }

    fn estimate_positive_crossing_hz(samples: &[i32], sample_rate: u32) -> f64 {
        let start = 1_000;
        let end = samples
            .iter()
            .rposition(|sample| sample.abs() > 1_000)
            .unwrap_or(samples.len())
            .saturating_sub(1_000);
        let crossings = samples[start..end]
            .windows(2)
            .filter(|pair| pair[0] <= 0 && pair[1] > 0)
            .count();
        crossings as f64 * f64::from(sample_rate) / (end - start) as f64
    }

    #[test]
    fn relative_ir_root_works_for_multizone_plan_and_absolute_root_remains_valid() {
        let source = TempDir::new_in(".").unwrap();
        synthetic_ir(source.path(), &[0, 100, -100]).unwrap();
        let options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: true,
            approximate: true,
            ignore_loop: false,
            downmix_stereo: false,
        };
        let relative = source
            .path()
            .strip_prefix(std::env::current_dir().unwrap())
            .unwrap();
        assert!(!relative.is_absolute());
        assert_eq!(plan(relative, &options).unwrap().zone_count, 1);
        assert_eq!(plan(source.path(), &options).unwrap().zone_count, 1);
    }

    #[cfg(unix)]
    #[test]
    fn relative_ir_root_does_not_weaken_sample_symlink_rejection() {
        use std::os::unix::fs::symlink;

        let source = TempDir::new_in(".").unwrap();
        synthetic_ir(source.path(), &[0, 100, -100]).unwrap();
        let outside = source.path().join("outside.wav");
        fs::copy(source.path().join("samples/sample-00000.wav"), &outside).unwrap();
        fs::remove_file(source.path().join("samples/sample-00000.wav")).unwrap();
        symlink(&outside, source.path().join("samples/sample-00000.wav")).unwrap();
        let relative = source
            .path()
            .strip_prefix(std::env::current_dir().unwrap())
            .unwrap();
        let error = plan(
            relative,
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: true,
                approximate: true,
                ignore_loop: false,
                downmix_stereo: false,
            },
        )
        .unwrap_err();
        assert!(error.contains("may not contain symlinks"));
    }

    #[test]
    fn pitch_correction_synthetic_tone_is_verified_through_plugin_host() {
        let Ok(host) = std::env::var("SF2_FUNCTONE_BIN") else {
            return;
        };
        for (correction, coarse, fine) in
            [(0_i8, 0_i16, 0_i16), (49, 0, 0), (-47, 0, 0), (33, 1, -15)]
        {
            let total = resolved_tuning_cents(coarse.into(), fine.into(), correction);
            let source_hz = 440.0 * 2.0_f64.powf(-total / 1200.0);
            let pcm = (0..48_000)
                .map(|frame| {
                    (15_000.0 * (std::f64::consts::TAU * source_hz * frame as f64 / 48_000.0).sin())
                        .round() as i16
                })
                .collect::<Vec<_>>();
            let source = TempDir::new().unwrap();
            synthetic_ir(source.path(), &pcm).unwrap();
            set_synthetic_pitch_metadata(source.path(), correction, coarse, fine);
            let bundle = source.path().join("pitch-plugin");
            let result = compile(
                source.path(),
                &bundle,
                &CompileOptions {
                    selection_index: None,
                    zone_index: None,
                    all_zones: false,
                    approximate: true,
                    ignore_loop: false,
                    downmix_stereo: false,
                },
            )
            .unwrap();
            assert_eq!(result.plan.zone_ranges[0].effective_frames, 48_000);
            let loaded = LoadedIr::load(
                source.path(),
                &CompileOptions {
                    selection_index: None,
                    zone_index: None,
                    all_zones: false,
                    approximate: true,
                    ignore_loop: false,
                    downmix_stereo: false,
                },
            )
            .unwrap();
            assert_eq!(loaded.tuning_cents, total);
            let wav = source.path().join("pitch-test.wav");
            let output = Command::new(&host)
                .args(["plugin", "test"])
                .arg(&bundle)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "48000",
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "0",
                    "-o",
                ])
                .arg(&wav)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let samples = read_pcm24(&fs::read(wav).unwrap());
            let measured = estimate_positive_crossing_hz(&samples, 48_000);
            let cents_error = 1200.0 * (measured / 440.0).log2();
            assert!(cents_error.abs() < 3.0, "correction={correction}, coarse={coarse}, fine={fine}, measured={measured:.3} Hz ({cents_error:+.2} cents)");
            eprintln!("synthetic Plugin pitch: correction={correction}, coarse={coarse}, fine={fine}, measured={measured:.3} Hz, error={cents_error:+.2} cents");
        }
    }

    fn synthetic_ir(root: &Path, pcm: &[i16]) -> Result<(), String> {
        let samples_dir = root.join("samples");
        fs::create_dir_all(&samples_dir).map_err(|error| error.to_string())?;
        let sample_path = samples_dir.join("sample-00000.wav");
        let data = pcm
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36_u32 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&48_000_u32.to_le_bytes());
        wav.extend_from_slice(&96_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        fs::write(&sample_path, &wav).map_err(|error| error.to_string())?;
        let sample_sha256 = hash_bytes(&wav);
        let mut programs = [0_u8; 16];
        programs[0] = 1;
        let percussion = [0_u8; 16];
        let program_bitmap = hex(&programs);
        let percussion_bitmap = hex(&percussion);
        let identity = hash_bytes(
            &serde_json::to_vec(&SelectionIdentityInput {
                source_sf2_sha256: &"11".repeat(32),
                program_bitmap: &program_bitmap,
                percussion_bitmap: &percussion_bitmap,
                melodic_bank: 0,
                percussion_bank: 128,
                percussion_preset: 0,
                extraction_profile_version: 1,
                sample_encoding: "PCM16",
            })
            .map_err(|error| error.to_string())?,
        );
        let zone = IrZone {
            instrument_index: 0,
            instrument_name: "synthetic".into(),
            sample_index: 0,
            key_range: [0, 127],
            velocity_range: [1, 127],
            preset_global_generators: Vec::new(),
            preset_local_generators: Vec::new(),
            instrument_global_generators: Vec::new(),
            instrument_local_generators: Vec::new(),
            generator_resolution_inputs: Vec::new(),
            sample_header: IrSampleHeader {
                name: "synthetic".into(),
                sample_rate: 48_000,
                original_pitch: 69,
                pitch_correction: 0,
                linked_sample_index: 0,
                sample_type: "mono".into(),
                source_range: [0, pcm.len() as u32],
                loop_range: [0, pcm.len() as u32],
            },
            effective_sample_range: [0, pcm.len() as u32],
            effective_loop_range: None,
            unsupported_modulators: Vec::new(),
        };
        let selection = IrSelection {
            kind: "melodic_program".into(),
            bank: 0,
            program: 0,
            name: "Synthetic One-shot".into(),
            preset_index: 0,
            zones: vec![zone],
        };
        let sample = IrSampleFile {
            sample_index: 0,
            file: "samples/sample-00000.wav".into(),
            sample_rate: 48_000,
            frames: pcm.len() as u32,
            pcm_bits: 16,
            sha256: sample_sha256,
            sample_type: "mono".into(),
            linked_sample_index: 0,
            source_range: [0, pcm.len() as u32],
            loop_range: [0, pcm.len() as u32],
            original_pitch: Some(69),
            pitch_correction: Some(0),
        };
        let manifest = IrManifest {
            ir_schema_version: 1,
            extraction_profile_version: 1,
            compiler_version: "0.1.0".into(),
            source_sf2_sha256: "11".repeat(32),
            source: IrSource {
                name: "Synthetic".into(),
                version_major: 2,
                version_minor: 4,
                sound_engine: "EMU8000".into(),
                copyright: None,
                software: None,
                has_sm24: false,
                preset_count: 1,
                instrument_count: 1,
                sample_count: 1,
            },
            program_bitmap,
            percussion_bitmap,
            settings: IrSettings {
                melodic_bank: 0,
                drum_bank: 128,
                drum_preset: 0,
                sample_encoding: "PCM16".into(),
                selected_programs: vec![0],
                selected_drums: Vec::new(),
            },
            selection_identity_sha256: identity.clone(),
            candidate_plugin_id: format!("org.functone.sf2.{}", &identity[..47]),
            selections: vec![selection.clone()],
            samples: vec![sample],
            unsupported_features: vec![
                "synthetic fixture uses the SF2 one-shot approximation".into()
            ],
            warnings: Vec::new(),
        };
        fs::write(
            root.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        fs::write(
            root.join("instruments.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "ir_schema_version": 1,
                "selections": [selection]
            }))
            .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    #[test]
    fn envelope_timecents_use_generator_specific_sf2_ranges_without_long_buffers() {
        for value in [5168, 5186, 5573, 5784, 5830, 6001, 6386, 6590, 6938, 7095] {
            assert!(timecents_seconds(34, value, true).is_ok(), "attack {value}");
            assert!(timecents_seconds(36, value, true).is_ok(), "decay {value}");
            assert!(
                timecents_seconds(38, value, true).is_ok(),
                "release {value}"
            );
        }
        assert!(timecents_seconds(33, 5000, true).is_ok());
        assert!(timecents_seconds(35, 5000, true).is_ok());
        assert!(timecents_seconds(33, 5001, true).is_err());
        assert!(timecents_seconds(35, 5001, true).is_err());
        let max_attack_seconds = timecents_seconds(34, 8000, true).unwrap();
        assert!(max_attack_seconds.is_finite() && max_attack_seconds > 100.0);
        assert!(timecents_seconds(34, 8001, true).is_err());
        for operator in [33, 34, 35] {
            assert_eq!(
                timecents_seconds(operator, i16::MIN as i32, true).unwrap(),
                0.0
            );
        }
        assert!(timecents_seconds(36, i16::MIN as i32, true).is_err());
        assert!(timecents_seconds(38, i16::MIN as i32, true).is_err());
        assert_eq!(timecents_seconds(34, -12_000, false).unwrap(), 0.0);
        assert_eq!(
            timecents_seconds(34, -12_000, true).unwrap(),
            2.0_f64.powf(-10.0)
        );
        assert!(timecents_seconds(39, 0, true).is_err());
    }

    #[test]
    fn specification_range_timecents_are_loaded_from_a_synthetic_ir_fixture() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[0, 100, -100]).unwrap();
        let values = [
            (34, 5168),
            (34, 5186),
            (36, 5573),
            (34, 5784),
            (36, 5830),
            (38, 6001),
            (34, 6386),
            (38, 6590),
            (36, 6938),
            (34, 7095),
        ];
        for name in ["manifest.json", "instruments.json"] {
            let path = source.path().join(name);
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let template = document["selections"][0]["zones"][0].clone();
            document["selections"][0]["zones"] = serde_json::json!(values
                .iter()
                .enumerate()
                .map(|(index, (operator, value))| {
                    let mut zone = template.clone();
                    zone["key_range"] = serde_json::json!([index, index]);
                    zone["instrument_local_generators"] = serde_json::json!([{
                        "operator": operator,
                        "amount": {"kind": "signed", "value": value}
                    }]);
                    zone
                })
                .collect::<Vec<_>>());
            fs::write(path, serde_json::to_vec(&document).unwrap()).unwrap();
        }
        let options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: true,
            approximate: true,
            ignore_loop: false,
            downmix_stereo: false,
        };
        let report = plan(source.path(), &options).unwrap();
        assert_eq!(report.zone_count, values.len());
        assert_eq!(report.max_simultaneous_layers, 1);
        assert!(report
            .zone_ranges
            .iter()
            .all(|zone| zone.envelope.iter().all(|stage| stage.is_finite())));
    }

    #[test]
    fn five_hundred_twelve_nonoverlapping_zones_plan_with_one_active_layer() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[0, 100, -100]).unwrap();
        for name in ["manifest.json", "instruments.json"] {
            let path = source.path().join(name);
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let template = document["selections"][0]["zones"][0].clone();
            let zones = (0..512_usize)
                .map(|index| {
                    let key = (index / 4) as u8;
                    let velocity_group = (index % 4) as u8;
                    let low = velocity_group * 32;
                    let high = if velocity_group == 3 { 127 } else { low + 31 };
                    let mut zone = template.clone();
                    zone["key_range"] = serde_json::json!([key, key]);
                    zone["velocity_range"] = serde_json::json!([low, high]);
                    zone
                })
                .collect::<Vec<_>>();
            document["selections"][0]["zones"] = serde_json::json!(zones);
            fs::write(path, serde_json::to_vec(&document).unwrap()).unwrap();
        }
        let options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: true,
            approximate: true,
            ignore_loop: false,
            downmix_stereo: false,
        };
        let plan_result = plan(source.path(), &options).unwrap();
        assert_eq!(plan_result.zone_count, 512);
        assert_eq!(plan_result.max_simultaneous_layers, 1);
        assert_eq!(plan_result.embedded_unique_samples, 1);
        assert_eq!(
            plan_result.estimated_descriptor_bytes,
            512 * ESTIMATED_ZONE_DESCRIPTOR_BYTES
        );
        assert!(plan_result.estimated_guest_memory_bytes < MAX_GUEST_MEMORY_BYTES);
        let compiled = compile(
            source.path(),
            &source.path().join("512-zone-plugin"),
            &options,
        )
        .unwrap();
        assert_eq!(compiled.plan.zone_count, 512);
        assert!(compiled.module_bytes < MAX_MODULE_BYTES);
        eprintln!(
            "SF6.1 resource measurement: zones={}, descriptor_bytes={}, estimated_guest_memory_bytes={}, module_bytes={}",
            compiled.plan.zone_count,
            compiled.plan.estimated_descriptor_bytes,
            compiled.plan.estimated_guest_memory_bytes,
            compiled.module_bytes
        );
        if let Ok(host) = std::env::var("SF2_FUNCTONE_BIN") {
            let wav = source.path().join("512-zone-plugin-test.wav");
            let render = Command::new(host)
                .args(["plugin", "test"])
                .arg(&compiled.output)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "64",
                    "--frequency",
                    "440",
                    "--velocity",
                    "0.5",
                    "--seed",
                    "42",
                    "-o",
                ])
                .arg(&wav)
                .output()
                .unwrap();
            assert!(
                render.status.success(),
                "{}",
                String::from_utf8_lossy(&render.stderr)
            );
            assert_eq!(fs::metadata(wav).unwrap().len(), 44 + 64 * 3);
        }

        let overlap = TempDir::new().unwrap();
        synthetic_ir(overlap.path(), &[0, 100, -100]).unwrap();
        for name in ["manifest.json", "instruments.json"] {
            let path = overlap.path().join(name);
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let template = document["selections"][0]["zones"][0].clone();
            document["selections"][0]["zones"] = serde_json::json!(vec![template; 9]);
            fs::write(path, serde_json::to_vec(&document).unwrap()).unwrap();
        }
        assert!(plan(overlap.path(), &options)
            .unwrap_err()
            .contains("9 simultaneous layers"));
    }

    fn synthetic_stereo_ir(root: &Path, left: &[i16], right: &[i16], both_zone_records: bool) {
        assert_eq!(left.len(), right.len());
        synthetic_ir(root, left).unwrap();
        let samples_dir = root.join("samples");
        let right_path = samples_dir.join("sample-00001.wav");
        let right_data = right
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();
        let mut right_wav = Vec::new();
        right_wav.extend_from_slice(b"RIFF");
        right_wav.extend_from_slice(&(36_u32 + right_data.len() as u32).to_le_bytes());
        right_wav.extend_from_slice(b"WAVEfmt ");
        right_wav.extend_from_slice(&16_u32.to_le_bytes());
        right_wav.extend_from_slice(&1_u16.to_le_bytes());
        right_wav.extend_from_slice(&1_u16.to_le_bytes());
        right_wav.extend_from_slice(&48_000_u32.to_le_bytes());
        right_wav.extend_from_slice(&96_000_u32.to_le_bytes());
        right_wav.extend_from_slice(&2_u16.to_le_bytes());
        right_wav.extend_from_slice(&16_u16.to_le_bytes());
        right_wav.extend_from_slice(b"data");
        right_wav.extend_from_slice(&(right_data.len() as u32).to_le_bytes());
        right_wav.extend_from_slice(&right_data);
        fs::write(&right_path, &right_wav).unwrap();

        for name in ["manifest.json", "instruments.json"] {
            let path = root.join(name);
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            if name == "manifest.json" {
                let mut left_file = document["samples"][0].clone();
                left_file["sample_type"] = serde_json::json!("left");
                left_file["linked_sample_index"] = serde_json::json!(1);
                let mut right_file = left_file.clone();
                right_file["sample_index"] = serde_json::json!(1);
                right_file["file"] = serde_json::json!("samples/sample-00001.wav");
                right_file["sha256"] = serde_json::json!(hash_bytes(&right_wav));
                right_file["sample_type"] = serde_json::json!("right");
                right_file["linked_sample_index"] = serde_json::json!(0);
                right_file["source_range"] = serde_json::json!([left.len(), left.len() * 2]);
                document["samples"] = serde_json::json!([left_file.clone(), right_file]);
                document["source"]["sample_count"] = serde_json::json!(2);
            }
            let zones = document["selections"][0]["zones"].as_array_mut().unwrap();
            zones[0]["sample_header"]["sample_type"] = serde_json::json!("left");
            zones[0]["sample_header"]["linked_sample_index"] = serde_json::json!(1);
            if both_zone_records {
                let mut right_zone = zones[0].clone();
                right_zone["sample_index"] = serde_json::json!(1);
                right_zone["sample_header"]["name"] = serde_json::json!("synthetic-right");
                right_zone["sample_header"]["sample_type"] = serde_json::json!("right");
                right_zone["sample_header"]["linked_sample_index"] = serde_json::json!(0);
                right_zone["sample_header"]["source_range"] =
                    serde_json::json!([left.len(), left.len() * 2]);
                right_zone["sample_header"]["loop_range"] = serde_json::json!([0, right.len()]);
                right_zone["effective_sample_range"] =
                    serde_json::json!([left.len(), left.len() * 2]);
                zones.push(right_zone);
            }
            fs::write(path, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
        }
    }

    #[test]
    fn stereo_downmix_is_one_q4_28_layer_and_validates_linked_pairs_in_host() {
        let host = std::env::var("SF2_FUNCTONE_BIN");
        let source = TempDir::new().unwrap();
        let left = [1000, -1000, 30_000, -30_000];
        synthetic_stereo_ir(source.path(), &left, &left, true);
        let options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: true,
            approximate: true,
            ignore_loop: false,
            downmix_stereo: true,
        };
        let report = plan(source.path(), &options).unwrap();
        assert_eq!(report.zone_count, 1);
        assert_eq!(report.logical_layer_count, 1);
        assert_eq!(report.stereo_pair_count, 1);
        assert_eq!(report.mono_sample_count, 0);
        assert_eq!(report.unique_pcm_sample_count, 2);
        assert_eq!(report.embedded_unique_samples, 1);
        assert_eq!(report.embedded_pcm_bytes, u64::from(left.len() as u32) * 4);
        assert_eq!(
            report.downmix_method,
            "q4_28_left_plus_right_divided_by_two_ties_even"
        );
        let no_downmix = CompileOptions {
            downmix_stereo: false,
            all_zones: false,
            zone_index: Some(0),
            ..options.clone()
        };
        let no_downmix_error = LoadedIr::load(source.path(), &no_downmix).err().unwrap();
        assert!(
            no_downmix_error.contains("pass --downmix-stereo"),
            "{no_downmix_error}"
        );

        let Ok(host) = host else {
            return;
        };
        let downmixed = compile(
            source.path(),
            &source.path().join("stereo-downmix"),
            &options,
        )
        .unwrap();
        assert_eq!(downmixed.plan.plugin_id, report.plugin_id);
        let render = |bundle: &Path, name: &str| {
            let output_path = source.path().join(name);
            let result = Command::new(&host)
                .args(["plugin", "test"])
                .arg(bundle)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "4",
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "19",
                    "-o",
                ])
                .arg(&output_path)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            fs::read(output_path).unwrap()
        };
        let same_wav = render(&downmixed.output, "pair-same.wav");
        let mono_source = TempDir::new().unwrap();
        synthetic_ir(mono_source.path(), &left).unwrap();
        let mono = compile(
            mono_source.path(),
            &mono_source.path().join("mono"),
            &CompileOptions {
                selection_index: None,
                zone_index: Some(0),
                all_zones: false,
                approximate: true,
                ignore_loop: false,
                downmix_stereo: false,
            },
        )
        .unwrap();
        assert_eq!(same_wav, render(&mono.output, "pair-same-reference.wav"));

        let inverse_source = TempDir::new().unwrap();
        let inverse = left.map(|value| -value);
        synthetic_stereo_ir(inverse_source.path(), &left, &inverse, false);
        let inverse_bundle = compile(
            inverse_source.path(),
            &inverse_source.path().join("inverse"),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                approximate: true,
                ignore_loop: false,
                downmix_stereo: true,
            },
        )
        .unwrap();
        let inverse_wav = render(&inverse_bundle.output, "pair-inverse.wav");
        assert!(inverse_wav[44..].iter().all(|byte| *byte == 0));

        let half_source = TempDir::new().unwrap();
        synthetic_stereo_ir(half_source.path(), &left, &[0; 4], false);
        let half = compile(
            half_source.path(),
            &half_source.path().join("half"),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                approximate: true,
                ignore_loop: false,
                downmix_stereo: true,
            },
        )
        .unwrap();
        let half_wav = render(&half.output, "pair-half.wav");
        let half_mono = TempDir::new().unwrap();
        synthetic_ir(half_mono.path(), &[500, -500, 15_000, -15_000]).unwrap();
        let half_reference = compile(
            half_mono.path(),
            &half_mono.path().join("mono-half"),
            &CompileOptions {
                selection_index: None,
                zone_index: Some(0),
                all_zones: false,
                approximate: true,
                ignore_loop: false,
                downmix_stereo: false,
            },
        )
        .unwrap();
        assert_eq!(
            half_wav,
            render(&half_reference.output, "pair-half-reference.wav")
        );

        let broken_source = TempDir::new().unwrap();
        synthetic_stereo_ir(broken_source.path(), &left, &left, false);
        let manifest_path = broken_source.path().join("manifest.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest["samples"][1]["linked_sample_index"] = serde_json::json!(1);
        fs::write(manifest_path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
        assert!(plan(broken_source.path(), &options)
            .unwrap_err()
            .contains("reciprocal Left/Right Pair"));

        let self_link_source = TempDir::new().unwrap();
        synthetic_stereo_ir(self_link_source.path(), &left, &left, false);
        for relative in ["manifest.json", "instruments.json"] {
            let path = self_link_source.path().join(relative);
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            if relative == "manifest.json" {
                document["samples"][0]["linked_sample_index"] = serde_json::json!(0);
            }
            document["selections"][0]["zones"][0]["sample_header"]["linked_sample_index"] =
                serde_json::json!(0);
            fs::write(path, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
        }
        let self_link_error = plan(self_link_source.path(), &options).unwrap_err();
        assert!(
            self_link_error.contains("links to itself"),
            "{self_link_error}"
        );

        let zone_mismatch_source = TempDir::new().unwrap();
        synthetic_stereo_ir(zone_mismatch_source.path(), &left, &left, true);
        for relative in ["manifest.json", "instruments.json"] {
            let path = zone_mismatch_source.path().join(relative);
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            document["selections"][0]["zones"][1]["key_range"] = serde_json::json!([50, 52]);
            fs::write(path, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
        }
        assert!(plan(zone_mismatch_source.path(), &options)
            .unwrap_err()
            .contains("none has matching Key/Velocity range"));

        for (label, field, value) in [
            ("rate", "sample_rate", serde_json::json!(44_100)),
            ("root", "original_pitch", serde_json::json!(50)),
            ("loop", "loop_range", serde_json::json!([0, 3])),
        ] {
            let invalid = TempDir::new().unwrap();
            synthetic_stereo_ir(invalid.path(), &left, &left, false);
            let manifest_path = invalid.path().join("manifest.json");
            let mut manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
            manifest["samples"][1][field] = value;
            fs::write(manifest_path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
            let error = plan(invalid.path(), &options).unwrap_err();
            assert!(!error.is_empty(), "{label} mismatch was silently accepted");
        }
    }

    #[test]
    fn host_renders_two_layers_with_independent_loop_and_envelope_settings() {
        let Ok(host) = std::env::var("SF2_FUNCTONE_BIN") else {
            return;
        };
        let host = Path::new(&host);
        let temporary = TempDir::new().unwrap();
        let store = temporary.path().join("store");
        fs::create_dir(&store).unwrap();
        let make_ir = |path: &Path, alter_second: bool| {
            fs::create_dir(path).unwrap();
            synthetic_ir(path, &[3000, -2200, 1400, -900, 500, -200, 100, -50]).unwrap();
            for relative in ["manifest.json", "instruments.json"] {
                let file = path.join(relative);
                let mut document: serde_json::Value =
                    serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
                let first = document["selections"][0]["zones"][0].clone();
                let mut continuous = first.clone();
                continuous["effective_loop_range"] = serde_json::json!([1, 6]);
                continuous["instrument_local_generators"] = serde_json::json!([
                    {"operator": 54, "amount": {"kind":"signed", "value":1}}
                ]);
                let mut until_release = first;
                until_release["effective_loop_range"] = serde_json::json!([2, 5]);
                let mut generators = vec![serde_json::json!({
                    "operator":54,"amount":{"kind":"signed","value":3}
                })];
                for (operator, value) in [
                    (33, -12_000),
                    (34, -6_000),
                    (35, -12_000),
                    (36, -12_000),
                    (37, 600),
                    (38, -6_000),
                    (52, 75),
                    (48, 120),
                ] {
                    generators.push(serde_json::json!({
                        "operator":operator,"amount":{"kind":"signed","value":value}
                    }));
                }
                if alter_second {
                    generators.retain(|generator| generator["operator"] != 34);
                    generators.push(serde_json::json!({
                        "operator":34,"amount":{"kind":"signed","value":-3_000}
                    }));
                    until_release["effective_loop_range"] = serde_json::json!([1, 4]);
                }
                until_release["instrument_local_generators"] = serde_json::json!(generators);
                document["selections"][0]["zones"] = serde_json::json!([continuous, until_release]);
                fs::write(file, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
            }
        };
        let options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: true,
            approximate: true,
            ignore_loop: false,
            downmix_stereo: false,
        };
        let render = |ir_path: &Path, name: &str| {
            let bundle = temporary.path().join(format!("bundle-{name}"));
            let compiled = compile(ir_path, &bundle, &options).unwrap();
            assert_eq!(compiled.plan.zone_count, 2);
            assert_eq!(compiled.plan.logical_layer_count, 2);
            assert_eq!(compiled.plan.embedded_unique_samples, 1);
            assert_eq!(compiled.plan.max_simultaneous_layers, 2);
            assert_eq!(
                compiled.plan.loop_modes,
                ["continuous_loop", "loop_until_release"]
            );
            assert!(compiled.plan.zone_ranges[1].envelope_enabled);
            let output = temporary.path().join(format!("{name}.wav"));
            let command = Command::new(host)
                .args(["plugin", "test"])
                .arg(&compiled.output)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "4096",
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "73",
                    "-o",
                ])
                .arg(&output)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                command.status.success(),
                "{}",
                String::from_utf8_lossy(&command.stderr)
            );
            let first_hash = hash_file(&output).unwrap();
            let repeat = temporary.path().join(format!("{name}-repeat.wav"));
            assert!(Command::new(host)
                .args(["plugin", "test"])
                .arg(&compiled.output)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "4096",
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "73",
                    "-o"
                ])
                .arg(&repeat)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .status()
                .unwrap()
                .success());
            assert_eq!(first_hash, hash_file(&repeat).unwrap());
            let plugin_manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(compiled.output.join("plugin.json")).unwrap())
                    .unwrap();
            let mut project: serde_json::Value =
                serde_json::from_str(include_str!("../examples/one-shot-project.template.json"))
                    .unwrap();
            let parameters = project["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]
                .as_object_mut()
                .unwrap();
            for (key, value) in [
                ("plugin_id", serde_json::json!(compiled.plan.plugin_id)),
                (
                    "plugin_version",
                    serde_json::json!(plugin_manifest["plugin_version"]),
                ),
                (
                    "module_sha256",
                    serde_json::json!(plugin_manifest["sha256"]),
                ),
            ] {
                parameters.insert(
                    key.into(),
                    serde_json::json!({"kind":"literal","value":value}),
                );
            }
            let voice = &mut project["graphs"]["plugin_voice"];
            let plugin_node = voice["nodes"]["plugin"].clone();
            voice["nodes"] = serde_json::json!({"plugin":plugin_node});
            voice["outputs"]["audio"]["source"]["node"] = serde_json::json!("plugin");
            project["sequences"]["plugin_notes"] = serde_json::json!({
                "length":"1/120",
                "notes":[{"id":"multi-zone-note","start":"0/1","duration":"1/120","gate":"1/240","pitch":{"kind":"degree","value":"69"},"amplitude":1.0}]
            });
            project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]
                ["envelope_attack_frames"] = serde_json::json!({"kind":"literal","value":"1"});
            project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]
                ["envelope_release_frames"] = serde_json::json!({"kind":"literal","value":"100"});
            let project_path = temporary.path().join(format!("{name}.json"));
            fs::write(&project_path, serde_json::to_vec_pretty(&project).unwrap()).unwrap();
            let explicit = format!("{}={}", compiled.plan.plugin_id, compiled.output.display());
            let project_output = temporary.path().join(format!("{name}-project.wav"));
            let render_project = |output_path: &Path| {
                let result = Command::new(host)
                    .args(["project", "render"])
                    .arg(&project_path)
                    .args(["--plugin-bundle", &explicit, "-o"])
                    .arg(output_path)
                    .env("FUNCTONE_PLUGIN_DIR", &store)
                    .output()
                    .unwrap();
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
            };
            let validate = Command::new(host)
                .args(["project", "validate"])
                .arg(&project_path)
                .args(["--plugin-bundle", &explicit])
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                validate.status.success(),
                "{}",
                String::from_utf8_lossy(&validate.stderr)
            );
            render_project(&project_output);
            let project_repeat = temporary.path().join(format!("{name}-project-repeat.wav"));
            render_project(&project_repeat);
            assert_eq!(
                hash_file(&project_output).unwrap(),
                hash_file(&project_repeat).unwrap()
            );
            let range = temporary.path().join(format!("{name}-project-range.wav"));
            let exact = Command::new(host)
                .args(["project", "render"])
                .arg(&project_path)
                .args(["--plugin-bundle", &explicit, "--range", "0f:16f", "-o"])
                .arg(&range)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                exact.status.success(),
                "{}",
                String::from_utf8_lossy(&exact.stderr)
            );
            let full = fs::read(&project_output).unwrap();
            let ranged = fs::read(&range).unwrap();
            assert_eq!(&full[44..44 + 16 * 3], &ranged[44..]);
            let node_path = temporary.path().join(format!("{name}-project-node.wav"));
            let node = Command::new(host)
                .args(["project", "render"])
                .arg(&project_path)
                .args([
                    "--plugin-bundle",
                    &explicit,
                    "--node",
                    "voice",
                    "--port",
                    "audio",
                    "-o",
                ])
                .arg(&node_path)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                node.status.success(),
                "{}",
                String::from_utf8_lossy(&node.stderr)
            );
            assert_eq!(
                hash_file(&project_output).unwrap(),
                hash_file(&node_path).unwrap()
            );
            let stem_request = temporary.path().join(format!("{name}-stems.json"));
            fs::write(&stem_request, r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#).unwrap();
            let stem_dir = temporary.path().join(format!("{name}-stems"));
            let stem = Command::new(host)
                .args(["stems", "render"])
                .arg(&project_path)
                .args(["--request"])
                .arg(&stem_request)
                .args(["--output-dir"])
                .arg(&stem_dir)
                .args(["--plugin-bundle", &explicit])
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                stem.status.success(),
                "{}",
                String::from_utf8_lossy(&stem.stderr)
            );
            assert_eq!(
                hash_file(&project_output).unwrap(),
                hash_file(&stem_dir.join("voice.wav")).unwrap()
            );
            fs::read(output).unwrap()
        };

        let first_ir = temporary.path().join("multi-ir-a");
        make_ir(&first_ir, false);
        let first = render(&first_ir, "different-loop-envelope-a");
        let second_ir = temporary.path().join("multi-ir-b");
        make_ir(&second_ir, true);
        let second = render(&second_ir, "different-loop-envelope-b");
        assert_ne!(hash_bytes(&first), hash_bytes(&second));
        assert!(first[44..].iter().any(|byte| *byte != 0));
    }

    #[test]
    fn pcm24_stereo_downmix_sign_extends_and_rounds_ties_to_even() {
        let pcm24 = |values: &[i32]| {
            values
                .iter()
                .flat_map(|value| {
                    let value = *value as u32;
                    [value as u8, (value >> 8) as u8, (value >> 16) as u8]
                })
                .collect::<Vec<_>>()
        };
        let values = decode_source_pcm_q28(&pcm24(&[-8_388_608, -1, 0, 1, 8_388_607]), 24).unwrap();
        assert_eq!(values, [-268_435_456, -32, 0, 32, 268_435_424]);

        // Half-way Q4.28 integer averages round to the nearest even integer,
        // symmetrically for negative samples.
        assert_eq!(divide_ties_even_i128(3, 2), 2);
        assert_eq!(divide_ties_even_i128(5, 2), 2);
        assert_eq!(divide_ties_even_i128(-3, 2), -2);
        assert_eq!(divide_ties_even_i128(-5, 2), -2);
    }

    #[test]
    fn builds_a_bounded_abi_v1_bundle_deterministically_from_pcm16() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[-32768, -1, 0, 1, 32767, 1000, -1000, 0]).unwrap();
        if let Some(output) = std::env::var_os("SF2_TEST_IR_DIR") {
            let output = PathBuf::from(output);
            fs::create_dir(&output).expect("SF2_TEST_IR_DIR must name a new directory");
            fs::create_dir(output.join("samples")).unwrap();
            for relative in [
                "manifest.json",
                "instruments.json",
                "samples/sample-00000.wav",
            ] {
                fs::copy(source.path().join(relative), output.join(relative)).unwrap();
            }
        }
        let options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: false,
            downmix_stereo: false,
            approximate: true,
            ignore_loop: false,
        };
        let first_parent = TempDir::new().unwrap();
        let second_parent = TempDir::new().unwrap();
        let first = compile(
            source.path(),
            &first_parent.path().join("one-shot"),
            &options,
        )
        .unwrap();
        let second = compile(
            source.path(),
            &second_parent.path().join("one-shot"),
            &options,
        )
        .unwrap();
        assert_eq!(first.plan.plugin_id, second.plan.plugin_id);
        assert_eq!(first.module_sha256, second.module_sha256);
        assert_eq!(first.manifest_sha256, second.manifest_sha256);
        assert_eq!(
            first.plan.plugin_build_identity_sha256,
            second.plan.plugin_build_identity_sha256
        );
        assert!(first.module_bytes < MAX_MODULE_BYTES);
        assert_eq!(first.guest_memory_limit_bytes, MAX_GUEST_MEMORY_BYTES);
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(first.output.join("plugin.json")).unwrap()).unwrap();
        assert_eq!(manifest["reproducibility"], "impure");
        assert_eq!(manifest["audio"]["outputs"][0]["channels"][0], 1);
        assert_eq!(
            hash_file(&first.output.join("module.wasm")).unwrap(),
            first.module_sha256
        );
        let provenance: serde_json::Value =
            serde_json::from_slice(&fs::read(first.output.join("provenance.json")).unwrap())
                .unwrap();
        assert_eq!(
            provenance["selection_identity_sha256"],
            first.plan.selection_identity_sha256
        );
        assert_eq!(provenance["module_sha256"], first.module_sha256);
        if let Ok(host) = std::env::var("SF2_FUNCTONE_BIN") {
            host_integration_smoke(Path::new(&host), &first.output, &first.plan.plugin_id).unwrap();
        }
    }

    #[test]
    fn rejects_changed_ir_sample_hash_before_guest_build() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[0, 1, -1]).unwrap();
        let path = source.path().join("samples/sample-00000.wav");
        let mut bytes = fs::read(&path).unwrap();
        bytes[44] ^= 1;
        fs::write(path, bytes).unwrap();
        let error = plan(
            source.path(),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                downmix_stereo: false,
                approximate: true,
                ignore_loop: false,
            },
        )
        .unwrap_err();
        assert!(error.contains("SHA-256 mismatch"));
    }

    #[test]
    fn accepts_the_sf1_v1_lowercase_selection_identity_encoding() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("ir");
        fs::create_dir(&source).unwrap();
        synthetic_ir(&source, &[0, 100, -100]).unwrap();
        let manifest_path = source.join("manifest.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        let input = SelectionIdentityInput {
            source_sf2_sha256: manifest["source_sf2_sha256"].as_str().unwrap(),
            program_bitmap: manifest["program_bitmap"].as_str().unwrap(),
            percussion_bitmap: manifest["percussion_bitmap"].as_str().unwrap(),
            melodic_bank: manifest["settings"]["melodic_bank"].as_u64().unwrap() as u16,
            percussion_bank: manifest["settings"]["drum_bank"].as_u64().unwrap() as u16,
            percussion_preset: manifest["settings"]["drum_preset"].as_u64().unwrap() as u16,
            extraction_profile_version: manifest["extraction_profile_version"].as_u64().unwrap()
                as u32,
            sample_encoding: "pcm16",
        };
        let identity = hash_bytes(&serde_json::to_vec(&input).unwrap());
        manifest["selection_identity_sha256"] = serde_json::json!(identity);
        manifest["candidate_plugin_id"] =
            serde_json::json!(format!("org.functone.sf2.{}", &identity[..47]));
        fs::write(
            &manifest_path,
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
        LoadedIr::load(
            &source,
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                downmix_stereo: false,
                approximate: true,
                ignore_loop: false,
            },
        )
        .unwrap();
    }

    #[test]
    fn planning_reports_supported_loop_and_explicit_ignore() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[0, 100, 0]).unwrap();
        let options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: false,
            downmix_stereo: false,
            approximate: false,
            ignore_loop: false,
        };
        assert!(
            plan(source.path(), &options)
                .unwrap()
                .approximation_required
        );
        assert!(
            compile(source.path(), &source.path().join("not-built"), &options)
                .unwrap_err()
                .contains("pass --approximate")
        );

        let manifest_path = source.path().join("manifest.json");
        let instruments_path = source.path().join("instruments.json");
        for path in [&manifest_path, &instruments_path] {
            let mut document: serde_json::Value =
                serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            document["selections"][0]["zones"][0]["effective_loop_range"] =
                serde_json::json!([0, 3]);
            document["selections"][0]["zones"][0]["instrument_local_generators"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"operator":54,"amount":{"kind":"signed","value":1}}));
            fs::write(path, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
        }
        assert_eq!(
            plan(source.path(), &options).unwrap().loop_modes,
            ["continuous_loop"]
        );
        let accepted = CompileOptions {
            approximate: true,
            ignore_loop: true,
            ..options
        };
        assert!(plan(source.path(), &accepted)
            .unwrap()
            .ignored_features
            .iter()
            .any(|feature| feature.contains("explicitly ignored")));
    }

    #[test]
    fn multizone_compiler_shares_sample_and_renders_overlapping_layers_in_host() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[0, 100, -100]).unwrap();
        for name in ["manifest.json", "instruments.json"] {
            let path = source.path().join(name);
            let mut doc: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let first = doc["selections"][0]["zones"][0].clone();
            doc["selections"][0]["zones"] = serde_json::json!([first.clone(), first]);
            fs::write(path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        }
        let all_zones = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: true,
            approximate: true,
            ignore_loop: false,
            downmix_stereo: false,
        };
        let report = plan(source.path(), &all_zones).unwrap();
        assert_eq!(report.zone_count, 2);
        assert_eq!(report.max_simultaneous_layers, 2);
        assert_eq!(report.embedded_unique_samples, 1);
        assert_eq!(report.embedded_pcm_bytes, 6);
        assert!(report.all_zones);
        let conflict = CompileOptions {
            zone_index: Some(0),
            ..all_zones.clone()
        };
        assert!(LoadedIr::load(source.path(), &conflict)
            .err()
            .unwrap()
            .contains("conflicts with --zone-index"));
        let downmix = CompileOptions {
            downmix_stereo: true,
            all_zones: false,
            ..all_zones.clone()
        };
        let mono_downmix_plan = plan(source.path(), &downmix).unwrap();
        assert_eq!(mono_downmix_plan.stereo_pair_count, 0);
        assert_eq!(mono_downmix_plan.logical_layer_count, 1);

        let Ok(host) = std::env::var("SF2_FUNCTONE_BIN") else {
            return;
        };
        let single_options = CompileOptions {
            all_zones: false,
            zone_index: Some(0),
            ..all_zones
        };
        let single = compile(
            source.path(),
            &source.path().join("single-plugin"),
            &single_options,
        )
        .unwrap();
        let layered = compile(
            source.path(),
            &source.path().join("layered-plugin"),
            &CompileOptions {
                approximate: true,
                all_zones: true,
                zone_index: None,
                ..single_options.clone()
            },
        )
        .unwrap();
        assert_eq!(layered.plan.zone_count, 2);
        assert_eq!(layered.plan.embedded_unique_samples, 1);
        assert_eq!(
            layered.plan.embedded_pcm_bytes,
            single.plan.embedded_pcm_bytes
        );
        let store = source.path().join("plugin-store");
        fs::create_dir(&store).unwrap();
        let render_test = |bundle: &Path, name: &str| {
            let wav = source.path().join(name);
            let output = Command::new(&host)
                .args(["plugin", "test"])
                .arg(bundle)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "3",
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "7",
                    "-o",
                ])
                .arg(&wav)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let bytes = fs::read(wav).unwrap();
            bytes[44..]
                .chunks_exact(3)
                .map(|sample| {
                    let sign = if sample[2] & 0x80 == 0 { 0 } else { 0xff };
                    i32::from_le_bytes([sample[0], sample[1], sample[2], sign])
                })
                .collect::<Vec<_>>()
        };
        let mono = render_test(&single.output, "single.wav");
        let layer = render_test(&layered.output, "layered.wav");
        assert_eq!(
            layer,
            mono.iter().map(|sample| sample * 2).collect::<Vec<_>>()
        );

        let stress_source = TempDir::new().unwrap();
        synthetic_ir(stress_source.path(), &[0, 100, -100]).unwrap();
        for name in ["manifest.json", "instruments.json"] {
            let path = stress_source.path().join(name);
            let mut doc: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let first = doc["selections"][0]["zones"][0].clone();
            doc["selections"][0]["zones"] = serde_json::json!(vec![first; 8]);
            fs::write(path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        }
        let stress_options = CompileOptions {
            selection_index: None,
            zone_index: None,
            all_zones: true,
            approximate: true,
            ignore_loop: false,
            downmix_stereo: false,
        };
        let stress_plan = plan(stress_source.path(), &stress_options).unwrap();
        assert_eq!(stress_plan.max_simultaneous_layers, MAX_SIMULTANEOUS_LAYERS);
        let stress_bundle = compile(
            stress_source.path(),
            &stress_source.path().join("eight-layers"),
            &stress_options,
        )
        .unwrap();
        let stress_wav = stress_source.path().join("eight-layers.wav");
        let stress_render = Command::new(&host)
            .args(["plugin", "test"])
            .arg(&stress_bundle.output)
            .args([
                "--sample-rate",
                "48000",
                "--frames",
                "4096",
                "--frequency",
                "440",
                "--velocity",
                "1",
                "--seed",
                "9",
                "-o",
            ])
            .arg(&stress_wav)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .unwrap();
        assert!(
            stress_render.status.success(),
            "{}",
            String::from_utf8_lossy(&stress_render.stderr)
        );
        assert_eq!(fs::metadata(stress_wav).unwrap().len(), 44 + 4096 * 3);

        let rejected_source = TempDir::new().unwrap();
        synthetic_ir(rejected_source.path(), &[0, 100, -100]).unwrap();
        for name in ["manifest.json", "instruments.json"] {
            let path = rejected_source.path().join(name);
            let mut doc: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let first = doc["selections"][0]["zones"][0].clone();
            doc["selections"][0]["zones"] = serde_json::json!(vec![first; 9]);
            fs::write(path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        }
        assert!(plan(rejected_source.path(), &stress_options)
            .unwrap_err()
            .contains("supported maximum is 8"));

        let mut project: serde_json::Value =
            serde_json::from_str(include_str!("../examples/one-shot-project.template.json"))
                .unwrap();
        let layered_manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(layered.output.join("plugin.json")).unwrap()).unwrap();
        let parameters = project["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]
            .as_object_mut()
            .unwrap();
        parameters.insert(
            "plugin_id".into(),
            serde_json::json!({"kind":"literal","value":layered.plan.plugin_id}),
        );
        parameters.insert(
            "plugin_version".into(),
            serde_json::json!({"kind":"literal","value":layered_manifest["plugin_version"]}),
        );
        parameters.insert(
            "module_sha256".into(),
            serde_json::json!({"kind":"literal","value":layered_manifest["sha256"]}),
        );
        let voice = &mut project["graphs"]["plugin_voice"];
        let plugin_node = voice["nodes"]["plugin"].clone();
        voice["nodes"] = serde_json::json!({"plugin":plugin_node});
        voice["outputs"]["audio"]["source"]["node"] = serde_json::json!("plugin");
        project["sequences"]["plugin_notes"]["length"] = serde_json::json!("1/1200");
        project["sequences"]["plugin_notes"]["notes"] = serde_json::json!([
            {"id":"layered-note","start":"0/1","duration":"1/1200","gate":"1/1200","pitch":{"kind":"degree","value":"69"},"amplitude":1.0}
        ]);
        project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]
            ["envelope_attack_frames"] = serde_json::json!({"kind":"literal","value":"1"});
        project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]
            ["envelope_release_frames"] = serde_json::json!({"kind":"literal","value":"10"});
        let project_path = source.path().join("layered-project.json");
        fs::write(&project_path, serde_json::to_vec_pretty(&project).unwrap()).unwrap();
        let explicit = format!("{}={}", layered.plan.plugin_id, layered.output.display());
        let validate = Command::new(&host)
            .args(["project", "validate"])
            .arg(&project_path)
            .args(["--plugin-bundle", &explicit])
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .unwrap();
        assert!(
            validate.status.success(),
            "{}",
            String::from_utf8_lossy(&validate.stderr)
        );
        let project_wav = source.path().join("layered-project.wav");
        let project_render = Command::new(&host)
            .args(["project", "render"])
            .arg(&project_path)
            .args(["--plugin-bundle", &explicit, "-o"])
            .arg(&project_wav)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .unwrap();
        assert!(
            project_render.status.success(),
            "{}",
            String::from_utf8_lossy(&project_render.stderr)
        );
        let project_hash = hash_file(&project_wav).unwrap();
        let project_repeat = source.path().join("layered-project-repeat.wav");
        assert!(Command::new(&host)
            .args(["project", "render"])
            .arg(&project_path)
            .args(["--plugin-bundle", &explicit, "-o"])
            .arg(&project_repeat)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .status()
            .unwrap()
            .success());
        assert_eq!(project_hash, hash_file(&project_repeat).unwrap());
        let project_range = source.path().join("layered-project-range.wav");
        let ranged = Command::new(&host)
            .args(["project", "render"])
            .arg(&project_path)
            .args(["--plugin-bundle", &explicit, "--range", "0f:3f", "-o"])
            .arg(&project_range)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .unwrap();
        assert!(ranged.status.success());
        let project_bytes = fs::read(&project_wav).unwrap();
        assert_eq!(
            &project_bytes[44..44 + 3 * 3],
            &fs::read(project_range).unwrap()[44..]
        );
        let node_wav = source.path().join("layered-node.wav");
        let node_render = Command::new(&host)
            .args(["project", "render"])
            .arg(&project_path)
            .args([
                "--plugin-bundle",
                &explicit,
                "--node",
                "voice",
                "--port",
                "audio",
                "-o",
            ])
            .arg(&node_wav)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .unwrap();
        assert!(node_render.status.success());
        assert_eq!(project_hash, hash_file(&node_wav).unwrap());
        let stem_request = source.path().join("layered-stems.json");
        fs::write(
            &stem_request,
            r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#,
        )
        .unwrap();
        let stem_dir = source.path().join("layered-stems");
        let stem_render = Command::new(&host)
            .args(["stems", "render"])
            .arg(&project_path)
            .args(["--request"])
            .arg(&stem_request)
            .args(["--output-dir"])
            .arg(&stem_dir)
            .args(["--plugin-bundle", &explicit])
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .unwrap();
        assert!(stem_render.status.success());
        assert_eq!(
            project_hash,
            hash_file(&stem_dir.join("voice.wav")).unwrap()
        );

        let range_source = TempDir::new().unwrap();
        synthetic_ir(range_source.path(), &[0, 100, -100]).unwrap();
        for name in ["manifest.json", "instruments.json"] {
            let path = range_source.path().join(name);
            let mut doc: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let first = doc["selections"][0]["zones"][0].clone();
            let mut first = first;
            first["key_range"] = serde_json::json!([0, 60]);
            first["velocity_range"] = serde_json::json!([1, 127]);
            let mut second = first.clone();
            second["key_range"] = serde_json::json!([61, 127]);
            second["velocity_range"] = serde_json::json!([1, 63]);
            second["effective_sample_range"] = serde_json::json!([1, 3]);
            let mut third = second.clone();
            third["velocity_range"] = serde_json::json!([64, 127]);
            third["effective_sample_range"] = serde_json::json!([0, 3]);
            doc["selections"][0]["zones"] = serde_json::json!([first, second, third]);
            fs::write(path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        }
        let range_bundle = compile(
            range_source.path(),
            &range_source.path().join("range-plugin"),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: true,
                approximate: true,
                ignore_loop: false,
                downmix_stereo: false,
            },
        )
        .unwrap();
        assert_eq!(range_bundle.plan.embedded_unique_samples, 1);
        assert_eq!(range_bundle.plan.embedded_pcm_bytes, 6);
        assert_eq!(range_bundle.plan.zone_ranges[0].effective_frames, 3);
        assert_eq!(range_bundle.plan.zone_ranges[1].effective_frames, 2);
        assert_eq!(range_bundle.plan.zone_count, 3);
        let render_range = |name: &str, frequency: f64, velocity: f64| {
            let wav = range_source.path().join(name);
            let render = Command::new(&host)
                .args(["plugin", "test"])
                .arg(&range_bundle.output)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "3",
                    "--seed",
                    "8",
                    "--frequency",
                ])
                .arg(frequency.to_string())
                .arg("--velocity")
                .arg(velocity.to_string())
                .arg("-o")
                .arg(&wav)
                .output()
                .unwrap();
            assert!(
                render.status.success(),
                "{}",
                String::from_utf8_lossy(&render.stderr)
            );
            fs::read(wav).unwrap()[44..]
                .chunks_exact(3)
                .map(|sample| {
                    let sign = if sample[2] & 0x80 == 0 { 0 } else { 0xff };
                    i32::from_le_bytes([sample[0], sample[1], sample[2], sign])
                })
                .collect::<Vec<_>>()
        };
        let low_velocity = render_range("range-low-velocity.wav", 440.0, 0.25);
        let high_velocity = render_range("range-high-velocity.wav", 440.0, 0.5);
        let low_key = render_range(
            "range-low-key.wav",
            440.0 * 2.0_f64.powf((60.0 - 69.0) / 12.0),
            1.0,
        );
        let no_match = render_range("range-no-match.wav", 440.0, 0.0);
        assert_eq!(low_velocity, [6_400, -6_400, 0]);
        assert_eq!(high_velocity, [0, 12_800, -12_800]);
        assert!(low_key.iter().any(|sample| *sample != 0));
        assert_eq!(no_match, [0, 0, 0]);
    }

    #[test]
    fn loop_release_is_exercised_through_the_functone_host_project_path() {
        let Ok(host) = std::env::var("SF2_FUNCTONE_BIN") else {
            return;
        };
        let host = Path::new(&host);
        let temporary = TempDir::new().unwrap();
        let store = temporary.path().join("store");
        fs::create_dir(&store).unwrap();
        let mut hashes = Vec::new();
        for mode in [1_i16, 3_i16] {
            let ir = temporary.path().join(format!("ir-{mode}"));
            fs::create_dir(&ir).unwrap();
            synthetic_ir(&ir, &[1000, 2000, 3000, 4000, 5000, 6000, 7000, 8000]).unwrap();
            for relative in ["manifest.json", "instruments.json"] {
                let path = ir.join(relative);
                let mut document: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                document["selections"][0]["zones"][0]["effective_loop_range"] =
                    serde_json::json!([2, 6]);
                document["selections"][0]["zones"][0]["instrument_local_generators"]
                    .as_array_mut()
                    .unwrap()
                    .push(
                        serde_json::json!({"operator":54,"amount":{"kind":"signed","value":mode}}),
                    );
                if mode == 3 {
                    let generators = document["selections"][0]["zones"][0]
                        ["instrument_local_generators"]
                        .as_array_mut()
                        .unwrap();
                    for (operator, value) in [
                        (33, -12000),
                        (34, -10000),
                        (35, -12000),
                        (36, -10000),
                        (37, 600),
                        (38, -10000),
                    ] {
                        generators.push(serde_json::json!({
                            "operator": operator,
                            "amount": {"kind":"signed", "value":value}
                        }));
                    }
                }
                fs::write(path, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
            }
            let bundle = temporary.path().join(format!("plugin-{mode}"));
            let built = compile(
                &ir,
                &bundle,
                &CompileOptions {
                    selection_index: None,
                    zone_index: None,
                    all_zones: false,
                    approximate: true,
                    ignore_loop: false,
                    downmix_stereo: false,
                },
            )
            .unwrap();
            let mut project: serde_json::Value =
                serde_json::from_str(include_str!("../examples/one-shot-project.template.json"))
                    .unwrap();
            let manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(bundle.join("plugin.json")).unwrap()).unwrap();
            let parameters = project["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]
                .as_object_mut()
                .unwrap();
            parameters.insert(
                "plugin_id".into(),
                serde_json::json!({"kind":"literal","value":built.plan.plugin_id}),
            );
            parameters.insert(
                "plugin_version".into(),
                serde_json::json!({"kind":"literal","value":manifest["plugin_version"]}),
            );
            parameters.insert(
                "module_sha256".into(),
                serde_json::json!({"kind":"literal","value":manifest["sha256"]}),
            );
            let voice = &mut project["graphs"]["plugin_voice"];
            let plugin = voice["nodes"]["plugin"].clone();
            voice["nodes"] = serde_json::json!({"plugin":plugin});
            voice["outputs"]["audio"]["source"]["node"] = serde_json::json!("plugin");
            project["sequences"]["plugin_notes"]["length"] = serde_json::json!("1/1200");
            project["sequences"]["plugin_notes"]["notes"] = serde_json::json!([
                {"id":"loop-note","start":"0/1","duration":"1/1200","gate":"1/1200","pitch":{"kind":"degree","value":"69"},"amplitude":1.0}
            ]);
            project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]
                ["envelope_attack_frames"] = serde_json::json!({"kind":"literal","value":"1"});
            project["graphs"]["main"]["nodes"]["voice"]["voice"]["arguments"]
                ["envelope_release_frames"] = serde_json::json!({"kind":"literal","value":"10"});
            let project_path = temporary.path().join(format!("project-{mode}.json"));
            fs::write(&project_path, serde_json::to_vec_pretty(&project).unwrap()).unwrap();
            let explicit = format!("{}={}", built.plan.plugin_id, bundle.display());
            let validate = Command::new(host)
                .args(["project", "validate"])
                .arg(&project_path)
                .args(["--plugin-bundle", &explicit])
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                validate.status.success(),
                "{}",
                String::from_utf8_lossy(&validate.stderr)
            );
            let output = temporary.path().join(format!("full-{mode}.wav"));
            let render = Command::new(host)
                .args(["project", "render"])
                .arg(&project_path)
                .args(["--plugin-bundle", &explicit, "-o"])
                .arg(&output)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                render.status.success(),
                "{}",
                String::from_utf8_lossy(&render.stderr)
            );
            let first_hash = hash_file(&output).unwrap();
            let second = temporary.path().join(format!("repeat-{mode}.wav"));
            assert!(Command::new(host)
                .args(["project", "render"])
                .arg(&project_path)
                .args(["--plugin-bundle", &explicit, "-o"])
                .arg(&second)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .status()
                .unwrap()
                .success());
            assert_eq!(first_hash, hash_file(&second).unwrap());
            let range = temporary.path().join(format!("range-{mode}.wav"));
            let range_render = Command::new(host)
                .args(["project", "render"])
                .arg(&project_path)
                .args(["--plugin-bundle", &explicit, "--range", "0f:30f", "-o"])
                .arg(&range)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                range_render.status.success(),
                "{}",
                String::from_utf8_lossy(&range_render.stderr)
            );
            let full_bytes = fs::read(&output).unwrap();
            let range_bytes = fs::read(&range).unwrap();
            assert_eq!(&full_bytes[44..44 + 30 * 3], &range_bytes[44..]);
            let node = temporary.path().join(format!("node-{mode}.wav"));
            let node_render = Command::new(host)
                .args(["project", "render"])
                .arg(&project_path)
                .args([
                    "--plugin-bundle",
                    &explicit,
                    "--node",
                    "voice",
                    "--port",
                    "audio",
                    "-o",
                ])
                .arg(&node)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                node_render.status.success(),
                "{}",
                String::from_utf8_lossy(&node_render.stderr)
            );
            assert_eq!(hash_file(&output).unwrap(), hash_file(&node).unwrap());
            let request = temporary.path().join(format!("stems-{mode}.json"));
            fs::write(
                &request,
                r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#,
            )
            .unwrap();
            let stem_dir = temporary.path().join(format!("stem-dir-{mode}"));
            let stem_render = Command::new(host)
                .args(["stems", "render"])
                .arg(&project_path)
                .args(["--request"])
                .arg(&request)
                .args(["--output-dir"])
                .arg(&stem_dir)
                .args(["--plugin-bundle", &explicit])
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .unwrap();
            assert!(
                stem_render.status.success(),
                "{}",
                String::from_utf8_lossy(&stem_render.stderr)
            );
            assert_eq!(
                hash_file(&output).unwrap(),
                hash_file(&stem_dir.join("voice.wav")).unwrap()
            );
            let bytes = full_bytes;
            let samples = bytes[44..]
                .chunks_exact(3)
                .map(|sample| {
                    let sign = if sample[2] & 0x80 != 0 { 0xff } else { 0 };
                    i32::from_le_bytes([sample[0], sample[1], sample[2], sign])
                })
                .collect::<Vec<_>>();
            assert!(samples.len() >= 31);
            hashes.push((mode, samples, first_hash));
        }
        assert_ne!(hashes[0].2, hashes[1].2);
        // Continuous mode is still looping at frame 24; Loop Until Release has
        // advanced beyond the Sample End by that same point.
        assert_ne!(hashes[0].1[24], 0);
        assert_eq!(hashes[1].1[24], 0);
        // The mode-3 fixture also has a short Guest Volume Envelope. Its
        // delayed attack is applied in addition to the Host's voice envelope.
        assert_eq!(hashes[1].1[0], 0);
        assert!(hashes[1].1[1..8].iter().any(|sample| *sample != 0));
    }

    #[test]
    fn rejects_ir_sample_path_traversal() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[0, 1, -1]).unwrap();
        let manifest_path = source.path().join("manifest.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest["samples"][0]["file"] = serde_json::json!("../outside.wav");
        fs::write(
            &manifest_path,
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
        let error = plan(
            source.path(),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                downmix_stereo: false,
                approximate: true,
                ignore_loop: false,
            },
        )
        .unwrap_err();
        assert!(error.contains("normalized relative path"));
    }

    #[test]
    fn percussion_note_identity_is_separate_from_sample_root_key() {
        let source = TempDir::new().unwrap();
        synthetic_ir(source.path(), &[0, 1, -1]).unwrap();
        let manifest_path = source.path().join("manifest.json");
        let instruments_path = source.path().join("instruments.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        let mut instruments: serde_json::Value =
            serde_json::from_slice(&fs::read(&instruments_path).unwrap()).unwrap();
        manifest["program_bitmap"] = serde_json::json!("0".repeat(32));
        let mut percussion = [0_u8; 16];
        percussion[51 / 8] |= 1 << (51 % 8);
        manifest["percussion_bitmap"] = serde_json::json!(hex(&percussion));
        manifest["settings"]["selected_programs"] = serde_json::json!([]);
        manifest["settings"]["selected_drums"] = serde_json::json!([51]);
        manifest["selections"][0]["kind"] = serde_json::json!("percussion_note");
        manifest["selections"][0]["bank"] = serde_json::json!(128);
        manifest["selections"][0]["zones"][0]["key_range"] = serde_json::json!([51, 51]);
        instruments["selections"] = manifest["selections"].clone();
        let identity_input = SelectionIdentityInput {
            source_sf2_sha256: manifest["source_sf2_sha256"].as_str().unwrap(),
            program_bitmap: manifest["program_bitmap"].as_str().unwrap(),
            percussion_bitmap: manifest["percussion_bitmap"].as_str().unwrap(),
            melodic_bank: 0,
            percussion_bank: 128,
            percussion_preset: 0,
            extraction_profile_version: 1,
            sample_encoding: "PCM16",
        };
        let identity = hash_bytes(&serde_json::to_vec(&identity_input).unwrap());
        manifest["selection_identity_sha256"] = serde_json::json!(identity);
        manifest["candidate_plugin_id"] =
            serde_json::json!(format!("org.functone.sf2.{}", &identity[..47]));
        fs::write(
            &manifest_path,
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
        fs::write(
            &instruments_path,
            serde_json::to_vec_pretty(&instruments).unwrap(),
        )
        .unwrap();
        let plan = plan(
            source.path(),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                downmix_stereo: false,
                approximate: true,
                ignore_loop: false,
            },
        )
        .unwrap();
        assert_eq!(plan.selected_percussion_note, Some(51));
        assert_eq!(plan.selected_key_range, [51, 51]);
    }

    fn synthetic_ir24(root: &Path, pcm: &[i32]) -> Result<(), String> {
        synthetic_ir(root, &vec![0_i16; pcm.len()])?;
        let data = pcm
            .iter()
            .flat_map(|value| value.to_le_bytes()[..3].to_vec())
            .collect::<Vec<_>>();
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36_u32 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&48_000_u32.to_le_bytes());
        wav.extend_from_slice(&144_000_u32.to_le_bytes());
        wav.extend_from_slice(&3_u16.to_le_bytes());
        wav.extend_from_slice(&24_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        fs::write(root.join("samples/sample-00000.wav"), &wav)
            .map_err(|error| error.to_string())?;
        let mut manifest: serde_json::Value = serde_json::from_slice(
            &fs::read(root.join("manifest.json")).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        manifest["source"]["has_sm24"] = serde_json::json!(true);
        manifest["settings"]["sample_encoding"] = serde_json::json!("PCM24");
        manifest["samples"][0]["pcm_bits"] = serde_json::json!(24);
        manifest["samples"][0]["sha256"] = serde_json::json!(hash_bytes(&wav));
        let identity_input = SelectionIdentityInput {
            source_sf2_sha256: manifest["source_sf2_sha256"]
                .as_str()
                .ok_or("source hash missing")?,
            program_bitmap: manifest["program_bitmap"]
                .as_str()
                .ok_or("program bitmap missing")?,
            percussion_bitmap: manifest["percussion_bitmap"]
                .as_str()
                .ok_or("percussion bitmap missing")?,
            melodic_bank: manifest["settings"]["melodic_bank"]
                .as_u64()
                .ok_or("melodic bank missing")? as u16,
            percussion_bank: manifest["settings"]["drum_bank"]
                .as_u64()
                .ok_or("drum bank missing")? as u16,
            percussion_preset: manifest["settings"]["drum_preset"]
                .as_u64()
                .ok_or("drum preset missing")? as u16,
            extraction_profile_version: 1,
            sample_encoding: "PCM24",
        };
        let identity =
            hash_bytes(&serde_json::to_vec(&identity_input).map_err(|error| error.to_string())?);
        manifest["selection_identity_sha256"] = serde_json::json!(identity);
        manifest["candidate_plugin_id"] =
            serde_json::json!(format!("org.functone.sf2.{}", &identity[..47]));
        fs::write(
            root.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())
    }

    #[test]
    fn builds_pcm24_sample_guest_and_preserves_conversion_when_host_is_available() {
        let source = TempDir::new().unwrap();
        let pcm = [-8_388_608_i32, -1, 0, 1, 8_388_607, 65_537, -65_537, 0];
        synthetic_ir24(source.path(), &pcm).unwrap();
        let parent = TempDir::new().unwrap();
        let result = compile(
            source.path(),
            &parent.path().join("pcm24-plugin"),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                downmix_stereo: false,
                approximate: true,
                ignore_loop: false,
            },
        )
        .unwrap();
        eprintln!(
            "SF2 synthetic Guest: module={} bytes, embedded_pcm={} bytes, guest_memory_limit={} bytes",
            result.module_bytes,
            result.plan.embedded_pcm_bytes,
            result.guest_memory_limit_bytes
        );
        let host = std::env::var("SF2_FUNCTONE_BIN");
        let Ok(host) = host else { return };
        let output = TempDir::new().unwrap();
        let wav = output.path().join("pcm24.wav");
        let run = std::process::Command::new(host)
            .args(["plugin", "test"])
            .arg(&result.output)
            .args([
                "--sample-rate",
                "48000",
                "--frames",
                "64",
                "--frequency",
                "440",
                "--velocity",
                "1",
                "--seed",
                "0",
                "-o",
            ])
            .arg(&wav)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let bytes = fs::read(wav).unwrap();
        let data = &bytes[44..];
        for (frame, value) in pcm.into_iter().enumerate() {
            assert_eq!(&data[frame * 3..frame * 3 + 3], &value.to_le_bytes()[..3]);
        }
        assert!(data[pcm.len() * 3..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn process_block_sizes_and_sample_end_are_consistent_in_the_host() {
        let host = match std::env::var("SF2_FUNCTONE_BIN") {
            Ok(path) => path,
            Err(_) => return,
        };
        let source = TempDir::new().unwrap();
        let pcm = (0..8193)
            .map(|index| ((index * 211) % 65_536) as u16 as i16)
            .collect::<Vec<_>>();
        synthetic_ir(source.path(), &pcm).unwrap();
        let parent = TempDir::new().unwrap();
        let result = compile(
            source.path(),
            &parent.path().join("block-test-plugin"),
            &CompileOptions {
                selection_index: None,
                zone_index: None,
                all_zones: false,
                downmix_stereo: false,
                approximate: true,
                ignore_loop: false,
            },
        )
        .unwrap();
        let temporary = TempDir::new().unwrap();
        for frames in [1_usize, 64, 512, 2048, 4096, pcm.len(), pcm.len() + 807] {
            let wav = temporary.path().join(format!("{frames}.wav"));
            let output = std::process::Command::new(&host)
                .args(["plugin", "test"])
                .arg(&result.output)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    &frames.to_string(),
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "0",
                    "-o",
                ])
                .arg(&wav)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let bytes = fs::read(wav).unwrap();
            let data = &bytes[44..];
            for frame in 0..frames {
                let expected = pcm
                    .get(frame)
                    .map_or(0_i32, |sample| i32::from(*sample) * 256)
                    .to_le_bytes();
                assert_eq!(&data[frame * 3..frame * 3 + 3], &expected[..3]);
            }
        }
        for sample_rate in [44_100_u32, 96_000] {
            let wav = temporary.path().join(format!("rate-{sample_rate}.wav"));
            let output = std::process::Command::new(&host)
                .args(["plugin", "test"])
                .arg(&result.output)
                .args([
                    "--sample-rate",
                    &sample_rate.to_string(),
                    "--frames",
                    "64",
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "0",
                    "-o",
                ])
                .arg(&wav)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let bytes = fs::read(wav).unwrap();
            assert_eq!(
                u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
                sample_rate
            );
            assert_eq!(
                u32::from_le_bytes(bytes[40..44].try_into().unwrap()),
                64 * 3
            );
        }
        let octave = temporary.path().join("octave.wav");
        let output = std::process::Command::new(&host)
            .args(["plugin", "test"])
            .arg(&result.output)
            .args([
                "--sample-rate",
                "48000",
                "--frames",
                "64",
                "--frequency",
                "880",
                "--velocity",
                "1",
                "--seed",
                "0",
                "-o",
            ])
            .arg(&octave)
            .output()
            .unwrap();
        assert!(output.status.success());
        let octave_bytes = fs::read(octave).unwrap();
        for frame in 0..64 {
            let expected = pcm
                .get(frame * 2)
                .map_or(0_i32, |sample| i32::from(*sample) * 256)
                .to_le_bytes();
            assert_eq!(
                &octave_bytes[44 + frame * 3..47 + frame * 3],
                &expected[..3]
            );
        }
        let half_velocity = temporary.path().join("half-velocity.wav");
        let output = std::process::Command::new(&host)
            .args(["plugin", "test"])
            .arg(&result.output)
            .args([
                "--sample-rate",
                "48000",
                "--frames",
                "64",
                "--frequency",
                "440",
                "--velocity",
                "0.5",
                "--seed",
                "0",
                "-o",
            ])
            .arg(&half_velocity)
            .output()
            .unwrap();
        assert!(output.status.success());
        let half_bytes = fs::read(half_velocity).unwrap();
        for frame in 0..64 {
            let expected = pcm
                .get(frame)
                .map_or(0_i32, |sample| i32::from(*sample) * 128)
                .to_le_bytes();
            assert_eq!(&half_bytes[44 + frame * 3..47 + frame * 3], &expected[..3]);
        }
    }

    fn host_integration_smoke(host: &Path, bundle: &Path, plugin_id: &str) -> Result<(), String> {
        let temporary = TempDir::new().map_err(|error| error.to_string())?;
        let store = temporary.path().join("plugin-store");
        fs::create_dir(&store).map_err(|error| error.to_string())?;
        let output = std::process::Command::new(host)
            .args(["plugin", "inspect"])
            .arg(bundle)
            .arg("--json")
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| format!("could not run Host inspect: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "Host plugin inspect failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let inspected: serde_json::Value = serde_json::from_slice(&output.stdout)
            .map_err(|error| format!("invalid Host inspect JSON: {error}"))?;
        if inspected["plugin_id"] != plugin_id {
            return Err("Host inspected an unexpected Plugin ID".into());
        }

        let wav_a = temporary.path().join("plugin-test-a.wav");
        let wav_b = temporary.path().join("plugin-test-b.wav");
        for path in [&wav_a, &wav_b] {
            let result = std::process::Command::new(host)
                .args(["plugin", "test"])
                .arg(bundle)
                .args([
                    "--sample-rate",
                    "48000",
                    "--frames",
                    "64",
                    "--frequency",
                    "440",
                    "--velocity",
                    "1",
                    "--seed",
                    "0",
                    "-o",
                ])
                .arg(path)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .map_err(|error| format!("could not run Host Plugin test: {error}"))?;
            if !result.status.success() {
                return Err(format!(
                    "Host plugin test failed: {}",
                    String::from_utf8_lossy(&result.stderr)
                ));
            }
        }
        if hash_file(&wav_a)? != hash_file(&wav_b)? {
            return Err("Host Plugin test is not deterministic".into());
        }
        let bytes = fs::read(&wav_a).map_err(|error| error.to_string())?;
        if bytes.get(0..4) != Some(b"RIFF") || bytes.get(34..36) != Some(&24_u16.to_le_bytes()) {
            return Err("Host Plugin test did not produce a PCM24 WAV".into());
        }
        let data = bytes.get(44..).ok_or("Host Plugin test WAV is truncated")?;
        let expected = [-32768_i16, -1, 0, 1, 32767, 1000, -1000, 0];
        for (frame, value) in expected.into_iter().enumerate() {
            let at = frame * 3;
            let actual = &data[at..at + 3];
            let expected_i24 = i32::from(value) * 256;
            let expected_bytes = expected_i24.to_le_bytes();
            if actual != &expected_bytes[..3] {
                return Err(format!(
                    "PCM16-to-Q4.28 Host sample mismatch at frame {frame}"
                ));
            }
        }
        if data[expected.len() * 3..].iter().any(|byte| *byte != 0) {
            return Err("Guest did not output silence after Sample End".into());
        }

        let install = std::process::Command::new(host)
            .args(["plugin", "install"])
            .arg(bundle)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| error.to_string())?;
        if !install.status.success() {
            return Err(format!(
                "Host Plugin install failed: {}",
                String::from_utf8_lossy(&install.stderr)
            ));
        }
        let verify_version = std::process::Command::new(host)
            .args([
                "plugin",
                "verify",
                plugin_id,
                "--version",
                PLUGIN_VERSION,
                "--json",
            ])
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| error.to_string())?;
        if !verify_version.status.success() {
            return Err(format!(
                "Host installed Plugin verify failed: {}",
                String::from_utf8_lossy(&verify_version.stderr)
            ));
        }

        let project_temp = TempDir::new().map_err(|error| error.to_string())?;
        let template = include_str!("../examples/one-shot-project.template.json");
        let mut project: serde_json::Value = serde_json::from_str(template)
            .map_err(|error| format!("invalid one-shot Project template: {error}"))?;
        let plugin_parameters = project["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]
            .as_object_mut()
            .ok_or("Project template lacks Plugin parameters")?;
        plugin_parameters.insert(
            "plugin_id".into(),
            serde_json::json!({"kind":"literal","value":plugin_id}),
        );
        let manifest: serde_json::Value = serde_json::from_slice(
            &fs::read(bundle.join("plugin.json")).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        plugin_parameters.insert(
            "plugin_version".into(),
            serde_json::json!({"kind":"literal","value":manifest["plugin_version"]}),
        );
        plugin_parameters.insert(
            "module_sha256".into(),
            serde_json::json!({"kind":"literal","value":manifest["sha256"]}),
        );
        let project_path = project_temp.path().join("one-shot.json");
        fs::write(
            &project_path,
            serde_json::to_vec_pretty(&project).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        let explicit = format!("{plugin_id}={}", bundle.display());
        let validate = std::process::Command::new(host)
            .args(["project", "validate"])
            .arg(&project_path)
            .arg("--plugin-bundle")
            .arg(&explicit)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| error.to_string())?;
        if !validate.status.success() {
            return Err(format!(
                "Host Project validation failed: {}",
                String::from_utf8_lossy(&validate.stderr)
            ));
        }
        let render_a = project_temp.path().join("render-a.wav");
        let render_b = project_temp.path().join("render-b.wav");
        for render_path in [&render_a, &render_b] {
            let rendered = std::process::Command::new(host)
                .args(["project", "render"])
                .arg(&project_path)
                .arg("--plugin-bundle")
                .arg(&explicit)
                .arg("-o")
                .arg(render_path)
                .env("FUNCTONE_PLUGIN_DIR", &store)
                .output()
                .map_err(|error| error.to_string())?;
            if !rendered.status.success() {
                return Err(format!(
                    "Host Project render failed: {}",
                    String::from_utf8_lossy(&rendered.stderr)
                ));
            }
        }
        if hash_file(&render_a)? != hash_file(&render_b)? {
            return Err("Host Project render is not deterministic".into());
        }
        let installed_validate = std::process::Command::new(host)
            .args(["project", "validate"])
            .arg(&project_path)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| error.to_string())?;
        if !installed_validate.status.success() {
            return Err(format!(
                "installed Plugin validation failed: {}",
                String::from_utf8_lossy(&installed_validate.stderr)
            ));
        }
        let range_path = project_temp.path().join("range.wav");
        let ranged = std::process::Command::new(host)
            .args(["project", "render"])
            .arg(&project_path)
            .arg("--plugin-bundle")
            .arg(&explicit)
            .args(["--range", "0s:0.5s", "-o"])
            .arg(&range_path)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| error.to_string())?;
        if !ranged.status.success() {
            return Err(format!(
                "Host Exact Range render failed: {}",
                String::from_utf8_lossy(&ranged.stderr)
            ));
        }
        let full_bytes = fs::read(&render_a).map_err(|error| error.to_string())?;
        let range_bytes = fs::read(&range_path).map_err(|error| error.to_string())?;
        if full_bytes.get(0..4) != Some(b"RIFF")
            || range_bytes.get(0..4) != Some(b"RIFF")
            || range_bytes.get(40..44) != Some(&(24_000_u32 * 3).to_le_bytes())
            || full_bytes.get(44..44 + 24_000 * 3) != range_bytes.get(44..)
        {
            return Err("Host Exact Range PCM does not match the full render prefix".into());
        }
        let stems_request = project_temp.path().join("stems.json");
        fs::write(
            &stems_request,
            r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#,
        )
        .map_err(|error| error.to_string())?;
        let stem_dir = project_temp.path().join("stems");
        let stems = std::process::Command::new(host)
            .args(["stems", "render"])
            .arg(&project_path)
            .arg("--request")
            .arg(&stems_request)
            .arg("--output-dir")
            .arg(&stem_dir)
            .arg("--plugin-bundle")
            .arg(&explicit)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| error.to_string())?;
        if !stems.status.success() {
            return Err(format!(
                "Host Stem render failed: {}",
                String::from_utf8_lossy(&stems.stderr)
            ));
        }
        let node_path = project_temp.path().join("node.wav");
        let node = std::process::Command::new(host)
            .args(["project", "render"])
            .arg(&project_path)
            .arg("--plugin-bundle")
            .arg(&explicit)
            .args(["--node", "voice", "--port", "audio", "-o"])
            .arg(&node_path)
            .env("FUNCTONE_PLUGIN_DIR", &store)
            .output()
            .map_err(|error| error.to_string())?;
        if !node.status.success() {
            return Err(format!(
                "Host Node Output failed: {}",
                String::from_utf8_lossy(&node.stderr)
            ));
        }
        if hash_file(&node_path)? != hash_file(&render_a)?
            || hash_file(&stem_dir.join("voice.wav"))? != hash_file(&render_a)?
        {
            return Err("Host Node/Stem output does not match the full render".into());
        }
        Ok(())
    }
}
