use serde::{Deserialize, Serialize};

pub const IR_SCHEMA_VERSION: u32 = 1;
pub const EXTRACTION_PROFILE_VERSION: u32 = 1;
pub const COMPILER_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub ir_schema_version: u32,
    pub extraction_profile_version: u32,
    pub compiler_version: String,
    pub source_sf2_sha256: String,
    pub source: SourceMetadata,
    pub program_bitmap: String,
    pub percussion_bitmap: String,
    pub settings: ExtractionSettings,
    pub selection_identity_sha256: String,
    pub candidate_plugin_id: String,
    pub selections: Vec<Selection>,
    pub samples: Vec<SampleFile>,
    pub unsupported_features: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceMetadata {
    pub name: String,
    pub version_major: u16,
    pub version_minor: u16,
    pub sound_engine: String,
    pub copyright: Option<String>,
    pub software: Option<String>,
    pub has_sm24: bool,
    pub preset_count: usize,
    pub instrument_count: usize,
    pub sample_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractionSettings {
    pub melodic_bank: u16,
    pub drum_bank: u16,
    pub drum_preset: u16,
    pub sample_encoding: String,
    pub selected_programs: Vec<u8>,
    pub selected_drums: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Selection {
    pub kind: String,
    pub bank: u16,
    pub program: u8,
    pub name: String,
    pub preset_index: usize,
    pub zones: Vec<ResolvedZone>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedZone {
    pub instrument_index: usize,
    pub instrument_name: String,
    pub sample_index: usize,
    pub key_range: [u8; 2],
    pub velocity_range: [u8; 2],
    pub preset_global_generators: Vec<GeneratorValue>,
    pub preset_local_generators: Vec<GeneratorValue>,
    pub instrument_global_generators: Vec<GeneratorValue>,
    pub instrument_local_generators: Vec<GeneratorValue>,
    pub generator_resolution_inputs: Vec<GeneratorResolution>,
    pub sample_header: SampleHeaderInfo,
    pub effective_sample_range: [u32; 2],
    pub effective_loop_range: Option<[u32; 2]>,
    pub unsupported_modulators: Vec<RawModulator>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratorValue {
    pub operator: u16,
    pub amount: GeneratorAmount,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum GeneratorAmount {
    Signed(i16),
    Unsigned(u16),
    Range([u8; 2]),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratorResolution {
    pub operator: u16,
    pub contributions: Vec<GeneratorContribution>,
    pub resolution_rule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratorContribution {
    pub layer: String,
    pub amount: GeneratorAmount,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawModulator {
    pub source: u16,
    pub destination: u16,
    pub amount: i16,
    pub amount_source: u16,
    pub transform: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleHeaderInfo {
    pub name: String,
    pub sample_rate: u32,
    pub original_pitch: u8,
    pub pitch_correction: i8,
    pub linked_sample_index: u16,
    pub sample_type: String,
    pub source_range: [u32; 2],
    pub loop_range: [u32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleFile {
    pub sample_index: usize,
    pub file: String,
    pub sample_rate: u32,
    pub frames: u32,
    pub pcm_bits: u8,
    pub sha256: String,
    pub sample_type: String,
    pub linked_sample_index: u16,
    pub source_range: [u32; 2],
    pub loop_range: [u32; 2],
    /// Optional Sample Header pitch metadata added without changing IR v1's
    /// required fields. Older IR bundles omit these values and cannot be
    /// used for strict linked-stereo downmix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_pitch: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_correction: Option<i8>,
}
