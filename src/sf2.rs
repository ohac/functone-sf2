use crate::ir::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use soundfont::raw::{
    Bag, Generator, GeneratorAmount as SfAmount, Modulator, RawSoundFontData, SampleHeader,
    SampleLink,
};
use soundfont::SfEnum;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 128 * 1024 * 1024;
const MAX_SAMPLES: usize = 65_535;
const MAX_PRESETS: usize = 65_535;
const MAX_INSTRUMENTS: usize = 65_535;
const MAX_OUTPUT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_SAMPLE_RATE: u32 = 384_000;
const MIN_SAMPLE_RATE: u32 = 400;
static STAGE_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Serialize)]
pub struct InspectReport {
    pub source_sha256: String,
    pub soundfont_name: String,
    pub version: (u16, u16),
    pub preset_count: usize,
    pub instrument_count: usize,
    pub sample_count: usize,
    pub pcm_bytes: u64,
    pub sample_rates: Vec<(u32, usize)>,
    pub banks: Vec<u16>,
    pub has_sm24: bool,
    pub generator_count: usize,
    pub modulator_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PresetListing {
    pub bank: u16,
    pub program: u16,
    pub name: String,
    pub key_range: String,
    pub velocity_range: String,
    pub percussion_notes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ExtractOptions {
    pub programs: Vec<u8>,
    pub drums: Vec<u8>,
    pub melodic_bank: u16,
    pub drum_bank: u16,
    pub drum_preset: u16,
}

#[derive(Debug)]
pub struct Loaded {
    path: PathBuf,
    pub source_sha256: String,
    pub preflight: Preflight,
    pub raw: RawSoundFontData,
}

#[derive(Debug, Clone)]
pub struct Preflight {
    pub smpl_offset: u64,
    pub smpl_len: u64,
    pub sm24: Option<(u64, u64)>,
}

#[derive(Debug, Clone)]
struct ZoneData {
    key: [u8; 2],
    velocity: [u8; 2],
    instrument_index: usize,
    sample_index: usize,
    preset_global: Vec<Generator>,
    preset_local: Vec<Generator>,
    instrument_global: Vec<Generator>,
    instrument_local: Vec<Generator>,
    effective_sample_range: [u32; 2],
    effective_loop_range: Option<[u32; 2]>,
    modulators: Vec<RawModulator>,
}

type ZoneParts = (Vec<Generator>, Vec<Modulator>);

#[derive(Debug, Clone, Copy)]
struct Chunk {
    id: [u8; 4],
    offset: u64,
    len: u32,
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
    sample_encoding: &'static str,
}

pub fn inspect(path: &Path) -> Result<InspectReport, String> {
    let loaded = load(path)?;
    let info = &loaded.raw.info;
    let mut rates = BTreeMap::<u32, usize>::new();
    let mut banks = BTreeSet::new();
    let mut warnings = Vec::new();
    for preset in &loaded.raw.hydra.preset_headers {
        if preset.name != "EOP" {
            banks.insert(preset.bank);
        }
    }
    for sample in loaded
        .raw
        .hydra
        .sample_headers
        .iter()
        .filter(|s| s.name != "EOS")
    {
        *rates.entry(sample.sample_rate).or_default() += 1;
        if sample.sample_type.is_vorbis() {
            warnings.push("Vorbis-compressed SF3 sample data is not supported".into());
        }
        if sample.sample_type.is_rom() {
            warnings.push("ROM sample references cannot be extracted from an SF2 file".into());
        }
    }
    warnings.sort();
    warnings.dedup();
    let sample_count = loaded.raw.hydra.sample_headers.len().saturating_sub(1);
    let generator_count =
        loaded.raw.hydra.preset_generators.len() + loaded.raw.hydra.instrument_generators.len();
    let modulator_count = loaded.raw.hydra.preset_modulators.len().saturating_sub(1)
        + loaded
            .raw
            .hydra
            .instrument_modulators
            .len()
            .saturating_sub(1);
    if modulator_count > 0 {
        warnings.push(format!(
            "{modulator_count} SF2 Modulator records are preserved but are not interpreted as synthesis behavior"
        ));
    }
    if loaded
        .raw
        .hydra
        .preset_generators
        .iter()
        .chain(&loaded.raw.hydra.instrument_generators)
        .any(|generator| matches!(generator.ty, SfEnum::Unknown(_)))
    {
        warnings.push("Unknown Generator operators are preserved as raw values".into());
    }
    warnings.sort();
    warnings.dedup();
    let report = InspectReport {
        source_sha256: loaded.source_sha256,
        soundfont_name: info.bank_name.clone(),
        version: (info.version.major, info.version.minor),
        preset_count: loaded.raw.hydra.preset_headers.len().saturating_sub(1),
        instrument_count: loaded.raw.hydra.instrument_headers.len().saturating_sub(1),
        sample_count,
        pcm_bytes: loaded.preflight.smpl_len
            + loaded.preflight.sm24.map(|(_, len)| len).unwrap_or(0),
        sample_rates: rates.into_iter().collect(),
        banks: banks.into_iter().collect(),
        has_sm24: loaded.preflight.sm24.is_some(),
        generator_count,
        modulator_count,
        warnings,
    };
    Ok(report)
}

pub fn load(path: &Path) -> Result<Loaded, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|e| format!("cannot inspect input {}: {e}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("input must be a regular file: {}", path.display()));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(format!(
            "SoundFont input exceeds the {} byte limit",
            MAX_FILE_BYTES
        ));
    }
    let preflight = preflight(path, metadata.len())?;
    let source_sha256 = hash_file(path)?;
    let mut file = File::open(path).map_err(|e| format!("cannot open SoundFont: {e}"))?;
    let raw = RawSoundFontData::load(&mut file)
        .map_err(|e| format!("SoundFont parser rejected input: {e}"))?;
    validate_raw(&raw, &preflight)?;
    if hash_file(path)? != source_sha256 {
        return Err("SoundFont changed while it was being inspected".into());
    }
    Ok(Loaded {
        path: path.to_path_buf(),
        source_sha256,
        preflight,
        raw,
    })
}

fn preflight(path: &Path, file_len: u64) -> Result<Preflight, String> {
    let mut file = File::open(path)
        .map_err(|e| format!("cannot open input for structural validation: {e}"))?;
    if file_len < 12 {
        return Err("input is too short to contain RIFF/sfbk".into());
    }
    let riff = read_chunk(&mut file, 0)?;
    if &riff.id != b"RIFF" {
        return Err("input is not a RIFF file (SF3 and non-SF2 files are unsupported)".into());
    }
    if riff.len < 4 {
        return Err("RIFF size is smaller than its form type".into());
    }
    let root_end = 8u64
        .checked_add(riff.len as u64)
        .ok_or("RIFF size overflow")?;
    if root_end != file_len {
        return Err("RIFF size does not exactly match the input file length".into());
    }
    if read_fourcc(&mut file, 8)? != *b"sfbk" {
        return Err("RIFF form is not sfbk; SF3 is unsupported".into());
    }
    let mut pos = 12u64;
    let mut lists = BTreeMap::<[u8; 4], Chunk>::new();
    let mut list_order = Vec::new();
    while pos < root_end {
        let chunk = read_chunk(&mut file, pos)?;
        let end = chunk_end(chunk, root_end)?;
        if chunk.id != *b"LIST" {
            return Err(format!(
                "unexpected root RIFF chunk {:?}; expected LIST",
                String::from_utf8_lossy(&chunk.id)
            ));
        }
        if chunk.len < 4 {
            return Err("LIST chunk is missing its list type".into());
        }
        let list_type = read_fourcc(&mut file, chunk.offset)?;
        if !matches!(&list_type, b"INFO" | b"sdta" | b"pdta") {
            return Err(format!(
                "unsupported root list {:?}",
                String::from_utf8_lossy(&list_type)
            ));
        }
        if lists.insert(list_type, chunk).is_some() {
            return Err(format!(
                "duplicate root list {:?}",
                String::from_utf8_lossy(&list_type)
            ));
        }
        list_order.push(list_type);
        validate_list_chunks(&mut file, chunk, root_end, list_type)?;
        pos = end;
    }
    if list_order != vec![*b"INFO", *b"sdta", *b"pdta"] {
        return Err("RIFF lists must appear exactly once in INFO, sdta, pdta order".into());
    }
    for required in [*b"INFO", *b"sdta", *b"pdta"] {
        if !lists.contains_key(&required) {
            return Err(format!(
                "missing required {:?} list",
                String::from_utf8_lossy(&required)
            ));
        }
    }
    let sdta = lists[b"sdta"];
    let sdta_chunks = child_chunks(&mut file, sdta, root_end)?;
    if sdta_chunks.first().is_none_or(|chunk| chunk.id != *b"smpl")
        || sdta_chunks.len() > 2
        || (sdta_chunks.len() == 2 && sdta_chunks[1].id != *b"sm24")
    {
        return Err("sdta chunks must be smpl followed optionally by sm24".into());
    }
    let smpl = sdta_chunks
        .iter()
        .find(|c| c.id == *b"smpl")
        .ok_or("sdta list has no smpl chunk")?;
    let sm24 = sdta_chunks
        .iter()
        .find(|c| c.id == *b"sm24")
        .map(|c| (c.offset, c.len as u64));
    if smpl.len % 2 != 0 {
        return Err("smpl byte length must contain whole signed 16-bit samples".into());
    }
    if let Some((_, len)) = sm24 {
        if len != smpl.len as u64 / 2 {
            return Err(
                "sm24 length does not equal the number of smpl samples; refusing lossy extraction"
                    .into(),
            );
        }
    }
    let pdta = lists[b"pdta"];
    let pdta_chunks = child_chunks(&mut file, pdta, root_end)?;
    let record_sizes = [
        ("phdr", 38u32),
        ("pbag", 4),
        ("pmod", 10),
        ("pgen", 4),
        ("inst", 22),
        ("ibag", 4),
        ("imod", 10),
        ("igen", 4),
        ("shdr", 46),
    ];
    let mut pdta_records = BTreeMap::new();
    let mut metadata_bytes = 0u64;
    for (name, size) in record_sizes {
        let id = name.as_bytes();
        let id: [u8; 4] = id.try_into().map_err(|_| "internal chunk id")?;
        let chunk = pdta_chunks
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("pdta list missing {name}"))?;
        let record_len = chunk.len;
        if record_len == 0 || record_len % size != 0 {
            return Err(format!("{name} size is invalid for {size}-byte records"));
        }
        let count = record_len / size;
        let max = match name {
            "phdr" => MAX_PRESETS + 1,
            "inst" => MAX_INSTRUMENTS + 1,
            "shdr" => MAX_SAMPLES + 1,
            _ => 2_000_000,
        };
        if count as usize > max {
            return Err(format!("{name} record count exceeds {max}"));
        }
        metadata_bytes = metadata_bytes
            .checked_add(record_len as u64)
            .ok_or("pdta size overflow")?;
        pdta_records.insert(name.to_owned(), count);
    }
    let actual_pdta = pdta_chunks.iter().map(|chunk| chunk.id).collect::<Vec<_>>();
    let expected_pdta = [
        *b"phdr", *b"pbag", *b"pmod", *b"pgen", *b"inst", *b"ibag", *b"imod", *b"igen", *b"shdr",
    ];
    if actual_pdta != expected_pdta {
        return Err("pdta chunks must appear in the SF2 Hydra order".into());
    }
    if metadata_bytes > MAX_METADATA_BYTES {
        return Err(format!("pdta metadata exceeds {MAX_METADATA_BYTES} bytes"));
    }
    Ok(Preflight {
        smpl_offset: smpl.offset,
        smpl_len: smpl.len as u64,
        sm24,
    })
}

fn validate_list_chunks(
    file: &mut File,
    list: Chunk,
    root_end: u64,
    list_type: [u8; 4],
) -> Result<(), String> {
    let chunks = child_chunks(file, list, root_end)?;
    let mut seen = BTreeSet::new();
    for chunk in chunks {
        if !seen.insert(chunk.id) {
            return Err(format!(
                "duplicate {:?} chunk",
                String::from_utf8_lossy(&chunk.id)
            ));
        }
        let valid = match &list_type {
            b"INFO" => matches!(
                &chunk.id,
                b"ifil"
                    | b"isng"
                    | b"INAM"
                    | b"irom"
                    | b"iver"
                    | b"ICRD"
                    | b"IENG"
                    | b"IPRD"
                    | b"ICOP"
                    | b"ICMT"
                    | b"ISFT"
            ),
            b"sdta" => matches!(&chunk.id, b"smpl" | b"sm24"),
            b"pdta" => matches!(
                &chunk.id,
                b"phdr"
                    | b"pbag"
                    | b"pmod"
                    | b"pgen"
                    | b"inst"
                    | b"ibag"
                    | b"imod"
                    | b"igen"
                    | b"shdr"
            ),
            _ => false,
        };
        if !valid {
            return Err(format!(
                "unsupported {:?} chunk inside {:?}",
                String::from_utf8_lossy(&chunk.id),
                String::from_utf8_lossy(&list_type)
            ));
        }
        if list_type == *b"INFO"
            && ((chunk.id == *b"ifil" || chunk.id == *b"iver") && chunk.len != 4)
        {
            return Err(format!(
                "{} must contain one 4-byte version record",
                String::from_utf8_lossy(&chunk.id)
            ));
        }
    }
    Ok(())
}

fn child_chunks(file: &mut File, list: Chunk, root_end: u64) -> Result<Vec<Chunk>, String> {
    let end = chunk_end(list, root_end)?;
    let mut pos = list.offset.checked_add(4).ok_or("LIST offset overflow")?;
    let mut result = Vec::new();
    while pos < end {
        let chunk = read_chunk(file, pos)?;
        let next = chunk_end(chunk, end)?;
        result.push(chunk);
        pos = next;
    }
    if pos != end {
        return Err("chunk padding extends beyond containing LIST".into());
    }
    Ok(result)
}

fn read_chunk(file: &mut File, pos: u64) -> Result<Chunk, String> {
    file.seek(SeekFrom::Start(pos))
        .map_err(|e| format!("cannot seek to RIFF chunk: {e}"))?;
    let mut header = [0u8; 8];
    file.read_exact(&mut header)
        .map_err(|e| format!("truncated RIFF chunk header at byte {pos}: {e}"))?;
    Ok(Chunk {
        id: header[..4].try_into().map_err(|_| "invalid chunk id")?,
        offset: pos.checked_add(8).ok_or("chunk offset overflow")?,
        len: u32::from_le_bytes(
            header[4..8]
                .try_into()
                .map_err(|_| "invalid chunk length")?,
        ),
    })
}

fn chunk_end(chunk: Chunk, parent_end: u64) -> Result<u64, String> {
    let content_end = chunk
        .offset
        .checked_add(chunk.len as u64)
        .ok_or("chunk size overflow")?;
    let next = content_end
        .checked_add(chunk.len as u64 % 2)
        .ok_or("chunk padding overflow")?;
    if next > parent_end {
        return Err(format!(
            "chunk {:?} extends beyond its parent",
            String::from_utf8_lossy(&chunk.id)
        ));
    }
    Ok(next)
}

fn read_fourcc(file: &mut File, pos: u64) -> Result<[u8; 4], String> {
    file.seek(SeekFrom::Start(pos))
        .map_err(|e| format!("cannot seek to list type: {e}"))?;
    let mut bytes = [0u8; 4];
    file.read_exact(&mut bytes)
        .map_err(|e| format!("truncated LIST type: {e}"))?;
    Ok(bytes)
}

fn validate_raw(raw: &RawSoundFontData, preflight: &Preflight) -> Result<(), String> {
    let h = &raw.hydra;
    if h.preset_headers.is_empty() || h.instrument_headers.is_empty() || h.sample_headers.is_empty()
    {
        return Err("missing required terminal Hydra record".into());
    }
    if h.preset_headers.last().is_none_or(|x| x.name != "EOP")
        || h.instrument_headers.last().is_none_or(|x| x.name != "EOI")
        || h.sample_headers.last().is_none_or(|x| x.name != "EOS")
    {
        return Err("invalid or missing Hydra terminal record".into());
    }
    if !valid_modulator_terminal(h.preset_modulators.last())
        || !valid_modulator_terminal(h.instrument_modulators.last())
    {
        return Err("pmod/imod terminal Modulator records must be zero-valued".into());
    }
    if h.preset_headers
        .iter()
        .filter(|preset| preset.name != "EOP")
        .any(|preset| preset.preset > 127 || preset.bank > 16_383)
    {
        return Err("Preset Program/Bank is outside MIDI 0..=127 / 0..=16383 limits".into());
    }
    if h.preset_headers.len() > MAX_PRESETS + 1
        || h.instrument_headers.len() > MAX_INSTRUMENTS + 1
        || h.sample_headers.len() > MAX_SAMPLES + 1
    {
        return Err("Hydra table exceeds configured record limit".into());
    }
    validate_bags(
        &h.preset_headers
            .iter()
            .map(|x| x.bag_id)
            .collect::<Vec<_>>(),
        &h.preset_bags,
        h.preset_generators.len(),
        h.preset_modulators.len(),
        "preset",
    )?;
    validate_bags(
        &h.instrument_headers
            .iter()
            .map(|x| x.bag_id)
            .collect::<Vec<_>>(),
        &h.instrument_bags,
        h.instrument_generators.len(),
        h.instrument_modulators.len(),
        "instrument",
    )?;
    let sample_points = preflight.smpl_len / 2;
    for (index, sample) in h.sample_headers.iter().enumerate() {
        if sample.name == "EOS" {
            continue;
        }
        if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&sample.sample_rate) {
            return Err(format!(
                "sample {index} has unsupported sample rate {}",
                sample.sample_rate
            ));
        }
        if sample.start >= sample.end || sample.end as u64 > sample_points {
            return Err(format!(
                "sample {index} has invalid or out-of-pool start/end range"
            ));
        }
        if sample.loop_start < sample.start
            || sample.loop_end > sample.end
            || sample.loop_start > sample.loop_end
        {
            return Err(format!("sample {index} has invalid loop range"));
        }
        if sample.sample_type.is_vorbis() {
            return Err(format!(
                "sample {index} is Vorbis-compressed SF3 data; only PCM SF2 is supported"
            ));
        }
        if sample.sample_type.is_rom() {
            return Err(format!(
                "sample {index} references ROM data which is not embedded"
            ));
        }
        if sample.sample_type.is_right()
            || sample.sample_type.is_left()
            || sample.sample_type.is_linked()
        {
            let linked = sample.sample_link as usize;
            if linked >= h.sample_headers.len().saturating_sub(1) || linked == index {
                return Err(format!(
                    "sample {index} has invalid linked sample index {linked}"
                ));
            }
        }
    }
    let smpl_samples = preflight.smpl_len / 2;
    if smpl_samples > MAX_OUTPUT_BYTES / 2 {
        return Err("source smpl PCM exceeds configured extraction capacity".into());
    }
    Ok(())
}

fn validate_bags(
    header_bags: &[u16],
    bags: &[Bag],
    generator_count: usize,
    modulator_count: usize,
    label: &str,
) -> Result<(), String> {
    if bags.is_empty()
        || header_bags
            .last()
            .copied()
            .is_none_or(|last| last as usize != bags.len() - 1)
    {
        return Err(format!(
            "{label} terminal header must reference the final bag"
        ));
    }
    if header_bags.windows(2).any(|w| w[0] > w[1]) {
        return Err(format!("{label} bag indices are not monotonic"));
    }
    if bags
        .windows(2)
        .any(|w| w[0].generator_id > w[1].generator_id || w[0].modulator_id > w[1].modulator_id)
    {
        return Err(format!(
            "{label} bag generator/modulator indices are not monotonic"
        ));
    }
    let final_bag = bags
        .last()
        .ok_or_else(|| format!("{label} bag table is empty"))?;
    // SF2 tables include a terminal generator record, so conforming files
    // point the terminal bag at its index (count - 1). Older generated files
    // in the wild, including our original fixtures, instead point one past the
    // table. Both are safe slice ends; all earlier indices are still bounded
    // below. Accept both forms to retain compatibility while validating the
    // terminal bag against the actual table boundary.
    let terminal_generator_index = final_bag.generator_id as usize;
    if (terminal_generator_index != generator_count
        && terminal_generator_index.checked_add(1) != Some(generator_count))
        || final_bag.modulator_id as usize >= modulator_count
    {
        return Err(format!(
            "{label} terminal bag does not point to the generator-table end or terminal record"
        ));
    }
    for bag in bags {
        if bag.generator_id as usize > generator_count
            || bag.modulator_id as usize > modulator_count
        {
            return Err(format!(
                "{label} bag index exceeds generator/modulator table"
            ));
        }
    }
    Ok(())
}

fn valid_modulator_terminal(modulator: Option<&Modulator>) -> bool {
    modulator.is_some_and(|value| {
        let raw = raw_modulator(value);
        raw.source == 0
            && raw.destination == 0
            && raw.amount == 0
            && raw.amount_source == 0
            && raw.transform == 0
    })
}

fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("cannot open input for SHA-256: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|e| format!("cannot hash input: {e}"))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

impl Loaded {
    pub fn list_presets(&self, bank_filter: Option<u16>) -> Result<Vec<PresetListing>, String> {
        let mut result = Vec::new();
        for preset in self
            .raw
            .hydra
            .preset_headers
            .iter()
            .filter(|p| p.name != "EOP" && bank_filter.is_none_or(|bank| p.bank == bank))
        {
            let zones = self.resolve_preset_zones(preset)?;
            let key_ranges = zones
                .iter()
                .map(|z| format!("{}-{}", z.key[0], z.key[1]))
                .collect::<BTreeSet<_>>();
            let velocity_ranges = zones
                .iter()
                .map(|z| format!("{}-{}", z.velocity[0], z.velocity[1]))
                .collect::<BTreeSet<_>>();
            result.push(PresetListing {
                bank: preset.bank,
                program: preset.preset,
                name: preset.name.clone(),
                key_range: range_summary(&key_ranges),
                velocity_range: range_summary(&velocity_ranges),
                percussion_notes: Vec::new(),
            });
        }
        Ok(result)
    }

    pub fn list_drums(&self, bank: u16, preset: u16) -> Result<Vec<PresetListing>, String> {
        let selected = self
            .find_preset(bank, preset)
            .ok_or_else(|| format!("drum preset bank {bank} program {preset} does not exist"))?;
        let notes = self
            .resolve_preset_zones(selected)?
            .iter()
            .flat_map(|zone| zone.key[0]..=zone.key[1])
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        Ok(vec![PresetListing {
            bank,
            program: preset,
            name: selected.name.clone(),
            key_range: "resolved zone union".into(),
            velocity_range: "resolved zone ranges".into(),
            percussion_notes: notes,
        }])
    }

    fn find_preset(&self, bank: u16, program: u16) -> Option<&soundfont::raw::PresetHeader> {
        self.raw
            .hydra
            .preset_headers
            .iter()
            .find(|preset| preset.name != "EOP" && preset.bank == bank && preset.preset == program)
    }

    fn resolve_preset_zones(
        &self,
        preset: &soundfont::raw::PresetHeader,
    ) -> Result<Vec<ZoneData>, String> {
        let h = &self.raw.hydra;
        let preset_index = h
            .preset_headers
            .iter()
            .position(|p| std::ptr::eq(p, preset))
            .ok_or("preset not in table")?;
        let pstart = preset.bag_id as usize;
        let pend = h
            .preset_headers
            .get(preset_index + 1)
            .map(|p| p.bag_id as usize)
            .ok_or("preset terminal record missing")?;
        let pz = zones(
            pstart,
            pend,
            &h.preset_bags,
            &h.preset_generators,
            &h.preset_modulators,
        )?;
        let mut pglobal: Option<Vec<Generator>> = None;
        let mut pmods_global = Vec::new();
        let mut local_presets = Vec::new();
        let mut preset_local_seen = false;
        for (gens, mods) in pz {
            validate_zone_reference(&gens, 41, "preset instrument")?;
            validate_generator_scope(&gens, true)?;
            if !gens
                .iter()
                .any(|generator| generator_operator(generator) == 41)
            {
                if preset_local_seen || pglobal.is_some() {
                    return Err(
                        "Preset global zone must appear at most once and before local zones".into(),
                    );
                }
                pglobal = Some(gens);
                pmods_global = mods;
            } else {
                preset_local_seen = true;
                local_presets.push((gens, mods));
            }
        }
        let mut resolved = Vec::new();
        for (pgens, pmods) in local_presets {
            let Some(instrument_index) = generator_u16(&pgens, 41).map(usize::from) else {
                continue;
            };
            let instrument = h
                .instrument_headers
                .get(instrument_index)
                .filter(|i| i.name != "EOI")
                .ok_or_else(|| {
                    format!("preset references invalid instrument {instrument_index}")
                })?;
            let index = h
                .instrument_headers
                .iter()
                .position(|i| std::ptr::eq(i, instrument))
                .ok_or("instrument not in table")?;
            let start = instrument.bag_id as usize;
            let end = h
                .instrument_headers
                .get(index + 1)
                .map(|i| i.bag_id as usize)
                .ok_or("instrument terminal record missing")?;
            let iz = zones(
                start,
                end,
                &h.instrument_bags,
                &h.instrument_generators,
                &h.instrument_modulators,
            )?;
            let mut iglobal: Option<Vec<Generator>> = None;
            let mut imods_global = Vec::new();
            let mut local_instruments = Vec::new();
            let mut instrument_local_seen = false;
            for (gens, mods) in iz {
                validate_zone_reference(&gens, 53, "instrument sample")?;
                validate_generator_scope(&gens, false)?;
                if !gens
                    .iter()
                    .any(|generator| generator_operator(generator) == 53)
                {
                    if instrument_local_seen || iglobal.is_some() {
                        return Err("Instrument global zone must appear at most once and before local zones".into());
                    }
                    iglobal = Some(gens);
                    imods_global = mods;
                } else {
                    instrument_local_seen = true;
                    local_instruments.push((gens, mods));
                }
            }
            for (igens, imods) in local_instruments {
                let sample_index = generator_u16(&igens, 53)
                    .map(usize::from)
                    .ok_or("instrument local zone missing sampleID")?;
                if sample_index >= h.sample_headers.len().saturating_sub(1) {
                    return Err(format!(
                        "instrument references invalid sample {sample_index}"
                    ));
                }
                let p_global = pglobal.as_deref().unwrap_or(&[]);
                let i_global = iglobal.as_deref().unwrap_or(&[]);
                let mut key = [0, 127];
                let mut vel = [0, 127];
                for list in [p_global, pgens.as_slice(), i_global, igens.as_slice()] {
                    if let Some(range) = generator_range_for_zone(list, 43) {
                        key[0] = key[0].max(range[0]);
                        key[1] = key[1].min(range[1]);
                    }
                    if let Some(range) = generator_range_for_zone(list, 44) {
                        vel[0] = vel[0].max(range[0]);
                        vel[1] = vel[1].min(range[1]);
                    }
                }
                if key[0] > key[1] || vel[0] > vel[1] {
                    continue;
                }
                let sample = &h.sample_headers[sample_index];
                let (effective_sample_range, effective_loop_range) =
                    effective_ranges(sample, i_global, &igens)?;
                let mut unsupported_modulators = Vec::new();
                for m in pmods_global
                    .iter()
                    .chain(pmods.iter())
                    .chain(imods_global.iter())
                    .chain(imods.iter())
                {
                    unsupported_modulators.push(raw_modulator(m));
                }
                resolved.push(ZoneData {
                    key,
                    velocity: vel,
                    instrument_index,
                    sample_index,
                    preset_global: p_global.to_vec(),
                    preset_local: pgens.clone(),
                    instrument_global: i_global.to_vec(),
                    instrument_local: igens.clone(),
                    effective_sample_range,
                    effective_loop_range,
                    modulators: unsupported_modulators,
                });
            }
        }
        Ok(resolved)
    }
}

fn validate_zone_reference(gens: &[Generator], operator: u16, label: &str) -> Result<(), String> {
    let matching = gens
        .iter()
        .filter(|generator| generator_operator(generator) == operator)
        .collect::<Vec<_>>();
    if matching.len() > 1 {
        return Err(format!("zone has duplicate {label} reference generators"));
    }
    if matching
        .first()
        .is_some_and(|generator| !matches!(generator.amount, SfAmount::U16(_)))
    {
        return Err(format!("zone has invalid {label} reference type"));
    }
    if !matching.is_empty()
        && gens
            .last()
            .is_none_or(|generator| generator_operator(generator) != operator)
    {
        return Err(format!(
            "zone {label} reference must be its final Generator"
        ));
    }
    Ok(())
}

fn validate_generator_scope(gens: &[Generator], preset_level: bool) -> Result<(), String> {
    for generator in gens {
        let operator = generator_operator(generator);
        let sample_or_substitution =
            matches!(operator, 0..=4 | 12 | 45 | 46 | 47 | 50 | 53 | 54 | 57 | 58);
        if preset_level && sample_or_substitution {
            return Err(format!(
                "Generator operator {operator} is not legal in a Preset zone"
            ));
        }
        if !preset_level && operator == 41 {
            return Err("instrumentID is not legal in an Instrument zone".into());
        }
    }
    Ok(())
}

fn range_summary(values: &BTreeSet<String>) -> String {
    if values.is_empty() {
        "none".into()
    } else {
        values.iter().cloned().collect::<Vec<_>>().join(",")
    }
}

fn zones(
    start: usize,
    end: usize,
    bags: &[Bag],
    generators: &[Generator],
    modulators: &[Modulator],
) -> Result<Vec<ZoneParts>, String> {
    if start > end || end >= bags.len() {
        return Err("zone bag indices are out of range".into());
    }
    let mut result = Vec::new();
    for index in start..end {
        let current = bags.get(index).ok_or("zone bag missing")?;
        let next = bags.get(index + 1).ok_or("zone terminal bag missing")?;
        let gs = current.generator_id as usize;
        let ge = next.generator_id as usize;
        let ms = current.modulator_id as usize;
        let me = next.modulator_id as usize;
        if gs > ge || ge > generators.len() || ms > me || me > modulators.len() {
            return Err("zone generator/modulator indices are invalid".into());
        }
        result.push((generators[gs..ge].to_vec(), modulators[ms..me].to_vec()));
    }
    Ok(result)
}

fn generator_operator(generator: &Generator) -> u16 {
    match generator.ty {
        SfEnum::Value(ty) => ty as u16,
        SfEnum::Unknown(value) => value,
    }
}
fn generator_u16(gens: &[Generator], operator: u16) -> Option<u16> {
    gens.iter()
        .find(|g| generator_operator(g) == operator)
        .and_then(|g| match g.amount {
            SfAmount::U16(x) => Some(x),
            _ => None,
        })
}
fn generator_i16(gens: &[Generator], operator: u16) -> Option<i16> {
    gens.iter()
        .find(|generator| generator_operator(generator) == operator)
        .and_then(|generator| match generator.amount {
            SfAmount::I16(amount) => Some(amount),
            _ => None,
        })
}
fn generator_range_for_zone(gens: &[Generator], operator: u16) -> Option<[u8; 2]> {
    let position = gens
        .iter()
        .position(|g| generator_operator(g) == operator)?;
    let valid_position = match operator {
        43 => position == 0,
        44 => position == 0 || (position == 1 && generator_operator(gens.first()?) == 43),
        _ => false,
    };
    if !valid_position {
        return None;
    }
    gens.get(position).and_then(|g| match g.amount {
        SfAmount::Range(x) => Some([x.low, x.high]),
        _ => None,
    })
}
fn generator_values(gens: &[Generator]) -> Vec<GeneratorValue> {
    gens.iter()
        .map(|g| GeneratorValue {
            operator: generator_operator(g),
            amount: match g.amount {
                SfAmount::I16(x) => GeneratorAmount::Signed(x),
                SfAmount::U16(x) => GeneratorAmount::Unsigned(x),
                SfAmount::Range(x) => GeneratorAmount::Range([x.low, x.high]),
            },
        })
        .collect()
}
fn mod_source_raw(source: &soundfont::raw::ModulatorSource) -> u16 {
    use soundfont::raw::{
        ControllerPalette, GeneralPalette, SourceDirection, SourcePolarity, SourceType,
    };
    let palette = match source.controller_palette {
        ControllerPalette::Midi(_) => 0x80,
        ControllerPalette::General(g) => match g {
            GeneralPalette::NoController => 0,
            GeneralPalette::NoteOnVelocity => 2,
            GeneralPalette::NoteOnKeyNumber => 3,
            GeneralPalette::PolyPressure => 10,
            GeneralPalette::ChannelPressure => 13,
            GeneralPalette::PitchWheel => 14,
            GeneralPalette::PitchWheelSensitivity => 16,
            GeneralPalette::Link => 127,
            GeneralPalette::Unknown(v) => v,
        },
    };
    let direction = if source.direction == SourceDirection::Negative {
        1 << 8
    } else {
        0
    };
    let polarity = if source.polarity == SourcePolarity::Bipolar {
        1 << 9
    } else {
        0
    };
    let curve = match source.ty {
        SourceType::Linear => 0,
        SourceType::Concave => 1,
        SourceType::Convex => 2,
        SourceType::Switch => 3,
        SourceType::Unknown(v) => v,
    };
    let index = source.index;
    index as u16 | palette as u16 | direction | polarity | ((curve as u16) << 10)
}
fn raw_modulator(m: &Modulator) -> RawModulator {
    RawModulator {
        source: mod_source_raw(&m.src),
        destination: m.dest as u16,
        amount: m.amount,
        amount_source: mod_source_raw(&m.amt_src),
        transform: m.transform as u16,
    }
}

fn effective_ranges(
    sample: &SampleHeader,
    instrument_global: &[Generator],
    instrument_local: &[Generator],
) -> Result<([u32; 2], Option<[u32; 2]>), String> {
    let mut offsets = [0i64; 4];
    for (operator, slot) in [
        (0, 0),
        (1, 1),
        (2, 2),
        (3, 3),
        (4, 0),
        (12, 1),
        (45, 2),
        (50, 3),
    ] {
        let Some(amount) = generator_i16(instrument_local, operator)
            .or_else(|| generator_i16(instrument_global, operator))
        else {
            continue;
        };
        let scaled = if matches!(operator, 4 | 12 | 45 | 50) {
            (amount as i64)
                .checked_mul(32768)
                .ok_or("coarse sample offset overflow")?
        } else {
            amount as i64
        };
        offsets[slot] = offsets[slot]
            .checked_add(scaled)
            .ok_or("sample offset overflow")?;
    }
    let start = (sample.start as i64)
        .checked_add(offsets[0])
        .ok_or("sample start overflow")?;
    let end = (sample.end as i64)
        .checked_add(offsets[1])
        .ok_or("sample end overflow")?;
    if start < sample.start as i64 || end > sample.end as i64 || start >= end {
        return Err(format!("effective sample range {start}..{end} exceeds Sample Header range {}..{}; refusing truncation", sample.start, sample.end));
    }
    let loop_start = (sample.loop_start as i64)
        .checked_add(offsets[2])
        .ok_or("loop start overflow")?;
    let loop_end = (sample.loop_end as i64)
        .checked_add(offsets[3])
        .ok_or("loop end overflow")?;
    let loop_range = if loop_start < loop_end {
        if loop_start < start || loop_end > end {
            return Err("effective loop range exceeds effective Sample range".into());
        }
        Some([(loop_start - start) as u32, (loop_end - start) as u32])
    } else {
        None
    };
    Ok(([start as u32, end as u32], loop_range))
}

fn combined_generators(zone: &ZoneData) -> Vec<GeneratorResolution> {
    let mut by_operator = BTreeMap::<u16, Vec<GeneratorContribution>>::new();
    let layers = [
        ("preset_global", zone.preset_global.as_slice()),
        ("preset_local", zone.preset_local.as_slice()),
        ("instrument_global", zone.instrument_global.as_slice()),
        ("instrument_local", zone.instrument_local.as_slice()),
    ];
    for (layer, generators) in layers {
        for gen in generators {
            let amount = match gen.amount {
                SfAmount::I16(v) => GeneratorAmount::Signed(v),
                SfAmount::U16(v) => GeneratorAmount::Unsigned(v),
                SfAmount::Range(r) => GeneratorAmount::Range([r.low, r.high]),
            };
            by_operator
                .entry(generator_operator(gen))
                .or_default()
                .push(GeneratorContribution {
                    layer: layer.into(),
                    amount,
                });
        }
    }
    by_operator
        .into_iter()
        .map(|(operator, contributions)| {
            let resolution_rule = match operator {
                41 => "index_generator; preset-local reference selects Instrument".into(),
                53 => "index_generator; instrument-local reference selects Sample".into(),
                43 | 44 => "key_or_velocity_range_intersection_across_layers".into(),
                0..=4 | 12 | 45 | 50 | 54 | 57 | 58 => {
                    "sample_generator; preset_illegal; instrument_local_replaces_global".into()
                }
                46 | 47 => {
                    "substitution_generator; preset_illegal; instrument_local_replaces_global".into()
                }
                14 | 18..=20 | 42 | 49 | 55 | 59 | 60 => {
                    "reserved_or_unused_operator; retained_raw; specification_says_ignore".into()
                }
                5..=13 | 15..=17 | 21..=41 | 48 | 51 | 52 | 56 => {
                    "value_generator; instrument_local_over_global; preset_local_overrides_global_then_adds".into()
                }
                _ => "unknown_operator; retained_raw_without_interpretation".into(),
            };
            GeneratorResolution {
                operator,
                contributions,
                resolution_rule,
            }
        })
        .collect()
}

impl Loaded {
    fn build_selection(
        &self,
        bank: u16,
        program: u16,
        kind: &str,
        selected_note: Option<u8>,
    ) -> Result<Selection, String> {
        let preset = self
            .find_preset(bank, program)
            .ok_or_else(|| format!("no preset at bank {bank}, program {program}"))?;
        let preset_index = self
            .raw
            .hydra
            .preset_headers
            .iter()
            .position(|p| std::ptr::eq(p, preset))
            .ok_or("preset index missing")?;
        let zones = self.resolve_preset_zones(preset)?;
        let mut out = Vec::new();
        for zone in zones {
            if selected_note.is_some_and(|note| note < zone.key[0] || note > zone.key[1]) {
                continue;
            }
            let instrument = self
                .raw
                .hydra
                .instrument_headers
                .get(zone.instrument_index)
                .ok_or("instrument index out of bounds after validation")?;
            let sample = self
                .raw
                .hydra
                .sample_headers
                .get(zone.sample_index)
                .ok_or("sample index out of bounds after validation")?;
            let header_info = sample_header_info(sample);
            out.push(ResolvedZone {
                instrument_index: zone.instrument_index,
                instrument_name: instrument.name.clone(),
                sample_index: zone.sample_index,
                key_range: zone.key,
                velocity_range: zone.velocity,
                preset_global_generators: generator_values(&zone.preset_global),
                preset_local_generators: generator_values(&zone.preset_local),
                instrument_global_generators: generator_values(&zone.instrument_global),
                instrument_local_generators: generator_values(&zone.instrument_local),
                generator_resolution_inputs: combined_generators(&zone),
                sample_header: header_info,
                effective_sample_range: zone.effective_sample_range,
                effective_loop_range: zone.effective_loop_range,
                unsupported_modulators: zone.modulators,
            });
        }
        if out.is_empty() {
            return Err(if selected_note.is_some() {
                format!("preset bank {bank} program {program} has no resolved zone for percussion note {}", selected_note.unwrap_or_default())
            } else {
                format!(
                    "preset bank {bank} program {program} has no playable instrument/sample zones"
                )
            });
        }
        let program = u8::try_from(program)
            .map_err(|_| format!("program {program} is outside MIDI range 0..=127"))?;
        if program > 127 {
            return Err(format!("program {program} is outside MIDI range 0..=127"));
        }
        Ok(Selection {
            kind: kind.into(),
            bank,
            program,
            name: preset.name.clone(),
            preset_index,
            zones: out,
        })
    }
}

fn sample_link_name(link: SampleLink) -> &'static str {
    match link {
        SampleLink::None => "none",
        SampleLink::MonoSample => "mono",
        SampleLink::RightSample => "right",
        SampleLink::LeftSample => "left",
        SampleLink::LinkedSample => "linked",
        SampleLink::RomMonoSample => "rom_mono",
        SampleLink::RomRightSample => "rom_right",
        SampleLink::RomLeftSample => "rom_left",
        SampleLink::RomLinkedSample => "rom_linked",
        SampleLink::VorbisMonoSample => "vorbis_mono",
        SampleLink::VorbisRightSample => "vorbis_right",
        SampleLink::VorbisLeftSample => "vorbis_left",
        SampleLink::VorbisLinkedSample => "vorbis_linked",
    }
}

fn sample_header_info(sample: &SampleHeader) -> SampleHeaderInfo {
    SampleHeaderInfo {
        name: sample.name.clone(),
        sample_rate: sample.sample_rate,
        original_pitch: sample.origpitch,
        pitch_correction: sample.pitchadj,
        linked_sample_index: sample.sample_link,
        sample_type: sample_link_name(sample.sample_type).into(),
        source_range: [sample.start, sample.end],
        loop_range: [
            sample.loop_start.saturating_sub(sample.start),
            sample.loop_end.saturating_sub(sample.start),
        ],
    }
}

pub fn extract(path: &Path, output: &Path, options: &ExtractOptions) -> Result<Manifest, String> {
    if options.programs.is_empty() && options.drums.is_empty() {
        return Err("selection must not be empty".into());
    }
    let loaded = load(path)?;
    let mut selections = Vec::new();
    for program in &options.programs {
        selections.push(loaded.build_selection(
            options.melodic_bank,
            *program as u16,
            "melodic_program",
            None,
        )?);
    }
    for drum in &options.drums {
        selections.push(loaded.build_selection(
            options.drum_bank,
            options.drum_preset,
            "percussion_note",
            Some(*drum),
        )?);
    }
    let mut sample_ids = selections
        .iter()
        .flat_map(|s| s.zones.iter().map(|z| z.sample_index))
        .collect::<BTreeSet<_>>();
    let initial = sample_ids.iter().copied().collect::<Vec<_>>();
    for index in initial {
        let sample = loaded
            .raw
            .hydra
            .sample_headers
            .get(index)
            .ok_or("sample index out of range")?;
        if matches!(
            sample.sample_type,
            SampleLink::LeftSample | SampleLink::RightSample | SampleLink::LinkedSample
        ) {
            sample_ids.insert(sample.sample_link as usize);
        }
    }
    let mut program_bitmap = [0u8; 16];
    for program in &options.programs {
        program_bitmap[*program as usize / 8] |= 1 << (*program as usize % 8);
    }
    let mut percussion_bitmap = [0u8; 16];
    for note in &options.drums {
        percussion_bitmap[*note as usize / 8] |= 1 << (*note as usize % 8);
    }
    let program_hex = bitmap_hex(&program_bitmap);
    let percussion_hex = bitmap_hex(&percussion_bitmap);
    let identity_input = SelectionIdentityInput {
        source_sf2_sha256: &loaded.source_sha256,
        program_bitmap: &program_hex,
        percussion_bitmap: &percussion_hex,
        melodic_bank: options.melodic_bank,
        percussion_bank: options.drum_bank,
        percussion_preset: options.drum_preset,
        extraction_profile_version: EXTRACTION_PROFILE_VERSION,
        sample_encoding: if loaded.preflight.sm24.is_some() {
            "pcm24"
        } else {
            "pcm16"
        },
    };
    let identity_bytes = serde_json::to_vec(&identity_input).map_err(|e| e.to_string())?;
    let identity = format!("{:x}", Sha256::digest(identity_bytes));
    let candidate_plugin_id = format!("org.functone.sf2.{}", &identity[..47]);
    if candidate_plugin_id.len() > 64 {
        return Err("candidate Plugin ID exceeds Functone's 64-byte limit".into());
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let parent =
        fs::canonicalize(parent).map_err(|e| format!("cannot resolve output parent: {e}"))?;
    if !parent.is_dir() {
        return Err("output parent is not a directory".into());
    }
    let leaf = output
        .file_name()
        .ok_or("output path must name a new directory")?;
    let final_path = parent.join(leaf);
    match fs::symlink_metadata(&final_path) {
        Ok(_) => {
            return Err(format!(
                "output already exists; refusing overwrite: {}",
                final_path.display()
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot inspect output path: {e}")),
    }
    let stage = make_stage(&parent, leaf)?;
    let result = write_extraction(
        &loaded,
        &stage,
        &options.programs,
        &options.drums,
        options,
        selections,
        sample_ids,
        program_hex,
        percussion_hex,
        identity,
        candidate_plugin_id,
    );
    match result {
        Ok(manifest) => {
            match hash_file(path) {
                Ok(hash) if hash == loaded.source_sha256 => {}
                Ok(_) => {
                    let _ = fs::remove_dir_all(&stage);
                    return Err(
                        "SoundFont changed during extraction; staged output was discarded".into(),
                    );
                }
                Err(error) => {
                    let _ = fs::remove_dir_all(&stage);
                    return Err(format!(
                        "cannot reverify SoundFont after extraction; staged output was discarded: {error}"
                    ));
                }
            }
            if fs::symlink_metadata(&final_path).is_ok() {
                let _ = fs::remove_dir_all(&stage);
                return Err("output appeared concurrently; refusing overwrite".into());
            }
            fs::rename(&stage, &final_path).map_err(|e| {
                let _ = fs::remove_dir_all(&stage);
                format!("cannot publish extraction directory: {e}")
            })?;
            Ok(manifest)
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&stage);
            Err(error)
        }
    }
}

fn make_stage(parent: &Path, leaf: &std::ffi::OsStr) -> Result<PathBuf, String> {
    let label = leaf.to_string_lossy();
    for _ in 0..32 {
        let id = STAGE_ID.fetch_add(1, Ordering::Relaxed);
        let stage = parent.join(format!(".{label}.sf2-stage-{}-{id}", std::process::id()));
        match fs::create_dir(&stage) {
            Ok(()) => return Ok(stage),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot create staging directory: {e}")),
        }
    }
    Err("cannot allocate a unique staging directory".into())
}

#[allow(clippy::too_many_arguments)]
fn write_extraction(
    loaded: &Loaded,
    stage: &Path,
    programs: &[u8],
    drums: &[u8],
    options: &ExtractOptions,
    selections: Vec<Selection>,
    sample_ids: BTreeSet<usize>,
    program_hex: String,
    percussion_hex: String,
    identity: String,
    candidate_plugin_id: String,
) -> Result<Manifest, String> {
    fs::create_dir(stage.join("samples"))
        .map_err(|e| format!("cannot create samples directory: {e}"))?;
    let bits = if loaded.preflight.sm24.is_some() {
        24
    } else {
        16
    };
    let mut sample_files = Vec::new();
    let mut total_bytes = 0u64;
    for index in sample_ids {
        let sample = loaded
            .raw
            .hydra
            .sample_headers
            .get(index)
            .ok_or("sample index invalid")?;
        let frames = sample
            .end
            .checked_sub(sample.start)
            .ok_or("sample range underflow")?;
        let data_bytes = (frames as u64)
            .checked_mul((bits / 8) as u64)
            .ok_or("sample output size overflow")?;
        total_bytes = total_bytes
            .checked_add(data_bytes)
            .ok_or("extracted PCM size overflow")?;
        if total_bytes > MAX_OUTPUT_BYTES {
            return Err(format!(
                "selected Sample payload exceeds the {MAX_OUTPUT_BYTES}-byte extraction limit"
            ));
        }
        let file_name = format!("sample-{index:05}.wav");
        let sample_path = stage.join("samples").join(&file_name);
        write_sample_wav(&loaded.path, &loaded.preflight, sample, &sample_path, bits)?;
        let sha256 = hash_file(&sample_path)?;
        sample_files.push(SampleFile {
            sample_index: index,
            file: format!("samples/{file_name}"),
            sample_rate: sample.sample_rate,
            frames,
            pcm_bits: bits as u8,
            sha256,
            sample_type: sample_link_name(sample.sample_type).into(),
            linked_sample_index: sample.sample_link,
            source_range: [sample.start, sample.end],
            loop_range: [
                sample.loop_start - sample.start,
                sample.loop_end - sample.start,
            ],
            original_pitch: Some(sample.origpitch),
            pitch_correction: Some(sample.pitchadj),
        });
    }
    sample_files.sort_by_key(|s| s.sample_index);
    let source = SourceMetadata {
        name: loaded.raw.info.bank_name.clone(),
        version_major: loaded.raw.info.version.major,
        version_minor: loaded.raw.info.version.minor,
        sound_engine: loaded.raw.info.sound_engine.clone(),
        copyright: loaded.raw.info.copyright.clone(),
        software: loaded.raw.info.software.clone(),
        has_sm24: loaded.preflight.sm24.is_some(),
        preset_count: loaded.raw.hydra.preset_headers.len().saturating_sub(1),
        instrument_count: loaded.raw.hydra.instrument_headers.len().saturating_sub(1),
        sample_count: loaded.raw.hydra.sample_headers.len().saturating_sub(1),
    };
    let unsupported_features = vec!["SF2 Modulator execution is not implemented; all raw modulator records are preserved per resolved Zone".into(), "SF2 synthesis and complete playback compatibility are outside IR v1".into(), "SF3 Vorbis-compressed sample data is rejected".into()];
    let warnings = vec!["Generator amounts are retained as layered raw values; only effective key/velocity intersections and sample/loop offsets are resolved for validation".into()];
    let manifest = Manifest {
        ir_schema_version: IR_SCHEMA_VERSION,
        extraction_profile_version: EXTRACTION_PROFILE_VERSION,
        compiler_version: COMPILER_VERSION.into(),
        source_sf2_sha256: loaded.source_sha256.clone(),
        source,
        program_bitmap: program_hex,
        percussion_bitmap: percussion_hex,
        settings: ExtractionSettings {
            melodic_bank: options.melodic_bank,
            drum_bank: options.drum_bank,
            drum_preset: options.drum_preset,
            sample_encoding: format!("PCM{bits}"),
            selected_programs: programs.to_vec(),
            selected_drums: drums.to_vec(),
        },
        selection_identity_sha256: identity,
        candidate_plugin_id,
        selections,
        samples: sample_files,
        unsupported_features,
        warnings,
    };
    let document = serde_json::json!({ "ir_schema_version": IR_SCHEMA_VERSION, "selections": manifest.selections });
    write_new(
        stage.join("manifest.json"),
        &serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )?;
    write_new(
        stage.join("instruments.json"),
        &serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?,
    )?;
    Ok(manifest)
}

fn write_new(path: PathBuf, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    file.write_all(bytes)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    file.sync_all()
        .map_err(|e| format!("cannot sync {}: {e}", path.display()))?;
    Ok(())
}

fn write_sample_wav(
    source: &Path,
    preflight: &Preflight,
    sample: &SampleHeader,
    output: &Path,
    bits: u16,
) -> Result<(), String> {
    let frames = sample
        .end
        .checked_sub(sample.start)
        .ok_or("sample range underflow")? as u64;
    let data_len = frames
        .checked_mul((bits / 8) as u64)
        .ok_or("WAV payload size overflow")?;
    let padded_data = data_len
        .checked_add(data_len % 2)
        .ok_or("WAV padding overflow")?;
    let riff_size = 36u64
        .checked_add(padded_data)
        .ok_or("WAV RIFF size overflow")?;
    if riff_size > u32::MAX as u64 {
        return Err("sample WAV exceeds RIFF/WAVE 32-bit size limit".into());
    }
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| format!("cannot create sample WAV: {e}"))?;
    out.write_all(b"RIFF")
        .and_then(|_| out.write_all(&(riff_size as u32).to_le_bytes()))
        .and_then(|_| out.write_all(b"WAVEfmt "))
        .and_then(|_| out.write_all(&16u32.to_le_bytes()))
        .and_then(|_| out.write_all(&1u16.to_le_bytes()))
        .and_then(|_| out.write_all(&1u16.to_le_bytes()))
        .and_then(|_| out.write_all(&sample.sample_rate.to_le_bytes()))
        .and_then(|_| out.write_all(&(sample.sample_rate * (bits as u32 / 8)).to_le_bytes()))
        .and_then(|_| out.write_all(&(bits / 8).to_le_bytes()))
        .and_then(|_| out.write_all(&bits.to_le_bytes()))
        .and_then(|_| out.write_all(b"data"))
        .and_then(|_| out.write_all(&(data_len as u32).to_le_bytes()))
        .map_err(|e| format!("cannot write WAV header: {e}"))?;
    let mut input =
        File::open(source).map_err(|e| format!("cannot reopen SoundFont sample data: {e}"))?;
    let mut low_file = if bits == 24 {
        Some(File::open(source).map_err(|e| format!("cannot reopen sm24 data: {e}"))?)
    } else {
        None
    };
    if let (Some((low_offset, _)), Some(low_file)) = (preflight.sm24, low_file.as_mut()) {
        low_file
            .seek(SeekFrom::Start(
                low_offset
                    .checked_add(sample.start as u64)
                    .ok_or("sm24 offset overflow")?,
            ))
            .map_err(|e| format!("cannot seek to sm24 data: {e}"))?;
    }
    let start_byte = (sample.start as u64)
        .checked_mul(2)
        .ok_or("sample byte offset overflow")?;
    input
        .seek(SeekFrom::Start(
            preflight
                .smpl_offset
                .checked_add(start_byte)
                .ok_or("sample file offset overflow")?,
        ))
        .map_err(|e| format!("cannot seek to sample PCM: {e}"))?;
    let mut remaining = frames;
    let mut hi_buffer = [0u8; 64 * 1024];
    let mut low_buffer = [0u8; 32 * 1024];
    let mut output_buffer = Vec::with_capacity(96 * 1024);
    while remaining > 0 {
        let count = remaining.min((hi_buffer.len() / 2) as u64) as usize;
        input
            .read_exact(&mut hi_buffer[..count * 2])
            .map_err(|e| format!("truncated smpl sample data: {e}"))?;
        if bits == 16 {
            out.write_all(&hi_buffer[..count * 2])
                .map_err(|e| format!("cannot write PCM16: {e}"))?;
        } else {
            let low_file = low_file.as_mut().ok_or("internal PCM24 without sm24")?;
            low_file
                .read_exact(&mut low_buffer[..count])
                .map_err(|e| format!("truncated sm24 sample data: {e}"))?;
            output_buffer.clear();
            for frame in 0..count {
                let hi =
                    i16::from_le_bytes([hi_buffer[frame * 2], hi_buffer[frame * 2 + 1]]) as i32;
                let full = ((hi << 8) | low_buffer[frame] as i32) as u32;
                let b = full.to_le_bytes();
                output_buffer.extend_from_slice(&b[..3]);
            }
            out.write_all(&output_buffer)
                .map_err(|e| format!("cannot write PCM24: {e}"))?;
        }
        remaining -= count as u64;
    }
    if data_len % 2 != 0 {
        out.write_all(&[0])
            .map_err(|e| format!("cannot write WAV pad byte: {e}"))?;
    }
    out.sync_all()
        .map_err(|e| format!("cannot sync sample WAV: {e}"))?;
    Ok(())
}

pub fn bitmap_hex(bitmap: &[u8; 16]) -> String {
    let mut output = String::with_capacity(32);
    for byte in bitmap {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{bitmap_hex, validate_bags};
    use soundfont::raw::Bag;

    #[test]
    fn bitmap_uses_little_bit_numbering_and_stable_hex() {
        let mut bitmap = [0u8; 16];
        for number in [127usize, 64, 63, 8, 7, 0] {
            bitmap[number / 8] |= 1 << (number % 8);
        }
        assert_eq!(bitmap_hex(&bitmap), "81010000000000800100000000000080");
        let mut reordered = [0u8; 16];
        for number in [0usize, 7, 8, 63, 64, 127, 7, 8] {
            reordered[number / 8] |= 1 << (number % 8);
        }
        assert_eq!(bitmap_hex(&bitmap), bitmap_hex(&reordered));
    }

    #[test]
    fn accepts_spec_terminal_generator_index_and_legacy_one_past_index() {
        for terminal in [2, 3] {
            let bags = [
                Bag {
                    generator_id: 0,
                    modulator_id: 0,
                },
                Bag {
                    generator_id: terminal,
                    modulator_id: 0,
                },
            ];
            assert!(validate_bags(&[0, 1], &bags, 3, 1, "preset").is_ok());
        }
        let bad = [
            Bag {
                generator_id: 0,
                modulator_id: 0,
            },
            Bag {
                generator_id: 4,
                modulator_id: 0,
            },
        ];
        assert!(validate_bags(&[0, 1], &bad, 3, 1, "preset").is_err());
    }
}
