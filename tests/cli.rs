use std::{fs, path::Path, process::Command};

use tempfile::tempdir;

fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(id);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 != 0 {
        out.push(0);
    }
    out
}

fn list(kind: &[u8; 4], chunks: Vec<Vec<u8>>) -> Vec<u8> {
    let mut body = kind.to_vec();
    for value in chunks {
        body.extend(value);
    }
    chunk(b"LIST", &body)
}

fn fixed_name(name: &str, bytes: usize) -> Vec<u8> {
    let mut result = vec![0; bytes];
    let input = name.as_bytes();
    let count = input.len().min(bytes);
    result[..count].copy_from_slice(&input[..count]);
    result
}

fn generator(op: u16, amount: u16) -> Vec<u8> {
    [op.to_le_bytes(), amount.to_le_bytes()].concat()
}

fn range_generator(op: u16, low: u8, high: u8) -> Vec<u8> {
    [op.to_le_bytes(), [low, high]].concat()
}

fn preset_header(name: &str, program: u16, bank: u16, bag: u16) -> Vec<u8> {
    [
        fixed_name(name, 20),
        program.to_le_bytes().to_vec(),
        bank.to_le_bytes().to_vec(),
        bag.to_le_bytes().to_vec(),
        0u32.to_le_bytes().to_vec(),
        0u32.to_le_bytes().to_vec(),
        0u32.to_le_bytes().to_vec(),
    ]
    .concat()
}

fn bag(generator: u16, modulator: u16) -> Vec<u8> {
    [generator.to_le_bytes(), modulator.to_le_bytes()].concat()
}

fn sample_header(
    name: &str,
    start: u32,
    end: u32,
    loop_start: u32,
    loop_end: u32,
    link: u16,
    kind: u16,
) -> Vec<u8> {
    [
        fixed_name(name, 20),
        start.to_le_bytes().to_vec(),
        end.to_le_bytes().to_vec(),
        loop_start.to_le_bytes().to_vec(),
        loop_end.to_le_bytes().to_vec(),
        48_000u32.to_le_bytes().to_vec(),
        vec![60, 0],
        link.to_le_bytes().to_vec(),
        kind.to_le_bytes().to_vec(),
    ]
    .concat()
}

fn synthetic_sf2_with_sm24(include_sm24: bool) -> Vec<u8> {
    let info = list(
        b"INFO",
        vec![
            chunk(b"ifil", &[2, 0, 1, 0]),
            chunk(b"isng", b"EMU8000\0"),
            chunk(b"INAM", b"Synthetic Fixture\0"),
            chunk(b"ISFT", b"functone-sf2-test\0"),
        ],
    );
    let mut pcm = Vec::new();
    for sample in [
        0i16, 1000, 2000, 3000, 4000, 3000, 2000, 1000, -1000, -2000, -3000, -4000, -3000, -2000,
        -1000, 0, 500, 1500, 2500, 3500, 4500, 3500, 2500, 1500, -500, -1500, -2500, -3500, -4500,
        -3500, -2500, -1500,
    ] {
        pcm.extend(sample.to_le_bytes());
    }
    let mut sdta_chunks = vec![chunk(b"smpl", &pcm)];
    if include_sm24 {
        sdta_chunks.push(chunk(b"sm24", &(0u8..32).collect::<Vec<_>>()));
    }
    let sdta = list(b"sdta", sdta_chunks);

    let mut phdr = preset_header("Melodic", 0, 0, 0);
    phdr.extend(preset_header("Drums", 0, 128, 1));
    phdr.extend(preset_header("EOP", 0, 0, 3));
    let pbag = [bag(0, 0), bag(2, 0), bag(4, 0), bag(6, 0)].concat();
    let pgen = [
        range_generator(43, 0, 127),
        generator(41, 0),
        range_generator(43, 51, 51),
        generator(41, 0),
        range_generator(43, 53, 53),
        generator(41, 0),
    ]
    .concat();
    let pmod = vec![0; 10];
    let mut inst = fixed_name("Shared Instrument", 20);
    inst.extend(0u16.to_le_bytes());
    inst.extend(fixed_name("EOI", 20));
    inst.extend(2u16.to_le_bytes());
    let ibag = [bag(0, 0), bag(3, 0), bag(6, 0)].concat();
    let igen = [
        range_generator(43, 40, 90),
        generator(51, 1),
        generator(0, 2),
        range_generator(44, 10, 120),
        generator(0, 1),
        generator(53, 0),
    ]
    .concat();
    let imod = vec![0; 10];
    let mut shdr = sample_header("Synthetic Sample", 0, 16, 2, 14, 1, 2);
    shdr.extend(sample_header("Synthetic Partner", 16, 32, 18, 30, 0, 4));
    shdr.extend(sample_header("EOS", 32, 32, 32, 32, 0, 1));
    let pdta = list(
        b"pdta",
        vec![
            chunk(b"phdr", &phdr),
            chunk(b"pbag", &pbag),
            chunk(b"pmod", &pmod),
            chunk(b"pgen", &pgen),
            chunk(b"inst", &inst),
            chunk(b"ibag", &ibag),
            chunk(b"imod", &imod),
            chunk(b"igen", &igen),
            chunk(b"shdr", &shdr),
        ],
    );
    let mut body = b"sfbk".to_vec();
    body.extend(info);
    body.extend(sdta);
    body.extend(pdta);
    [
        b"RIFF".to_vec(),
        (body.len() as u32).to_le_bytes().to_vec(),
        body,
    ]
    .concat()
}

fn write_fixture(path: &Path) {
    fs::write(path, synthetic_sf2_with_sm24(false)).expect("write generated SF2 fixture");
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_functone-sf2"))
}

#[test]
fn inspect_list_extract_and_canonical_repeat_are_deterministic() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("synthetic.sf2");
    write_fixture(&input);

    let inspect = cli()
        .args(["inspect", input.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(report["soundfont_name"], "Synthetic Fixture");
    assert_eq!(report["preset_count"], 2);
    assert_eq!(report["sample_count"], 2);

    let drums = cli()
        .args(["list", input.to_str().unwrap(), "--drums", "--json"])
        .output()
        .unwrap();
    assert!(
        drums.status.success(),
        "{}",
        String::from_utf8_lossy(&drums.stderr)
    );
    let rows: serde_json::Value = serde_json::from_slice(&drums.stdout).unwrap();
    assert_eq!(rows[0]["percussion_notes"], serde_json::json!([51, 53]));

    let first = temp.path().join("first");
    let second = temp.path().join("second");
    for output in [&first, &second] {
        let result = cli()
            .args([
                "extract",
                input.to_str().unwrap(),
                "--programs",
                "0,0",
                "--drums",
                "53,51,53",
                "--output",
                output.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert_eq!(
        fs::read(first.join("manifest.json")).unwrap(),
        fs::read(second.join("manifest.json")).unwrap()
    );
    assert_eq!(
        fs::read(first.join("instruments.json")).unwrap(),
        fs::read(second.join("instruments.json")).unwrap()
    );
    assert_eq!(
        fs::read(first.join("samples/sample-00000.wav")).unwrap(),
        fs::read(second.join("samples/sample-00000.wav")).unwrap()
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(first.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["program_bitmap"],
        "01000000000000000000000000000000"
    );
    assert_eq!(
        manifest["percussion_bitmap"],
        "00000000000028000000000000000000"
    );
    assert_eq!(manifest["samples"].as_array().unwrap().len(), 2);
    assert_eq!(manifest["samples"][0]["linked_sample_index"], 1);
    assert_eq!(manifest["samples"][1]["sample_type"], "left");
    assert_eq!(
        manifest["selections"][0]["zones"][0]["effective_sample_range"],
        serde_json::json!([1, 16])
    );
    assert_eq!(
        manifest["selections"][0]["zones"][0]["effective_loop_range"],
        serde_json::json!([1, 13])
    );
    assert_eq!(
        manifest["selections"][0]["zones"][0]["key_range"],
        serde_json::json!([40, 90])
    );
    assert_eq!(
        manifest["selections"][1]["zones"][0]["key_range"],
        serde_json::json!([51, 51])
    );
    assert_eq!(
        manifest["selections"][1]["zones"][0]["velocity_range"],
        serde_json::json!([10, 120])
    );
    assert!(
        manifest["selections"][0]["zones"][0]["generator_resolution_inputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["operator"] == 51)
    );
    let offset_contributions = manifest["selections"][0]["zones"][0]["generator_resolution_inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["operator"] == 0)
        .unwrap();
    assert_eq!(
        offset_contributions["resolution_rule"],
        "sample_generator; preset_illegal; instrument_local_replaces_global"
    );
    assert_eq!(
        offset_contributions["contributions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["layer"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["instrument_global", "instrument_local"]
    );
    let wav = fs::read(first.join("samples/sample-00000.wav")).unwrap();
    let expected_pcm = [
        0i16, 1000, 2000, 3000, 4000, 3000, 2000, 1000, -1000, -2000, -3000, -4000, -3000, -2000,
        -1000, 0,
    ]
    .into_iter()
    .flat_map(i16::to_le_bytes)
    .collect::<Vec<_>>();
    assert_eq!(&wav[44..], expected_pcm.as_slice());

    let overwrite = cli()
        .args([
            "extract",
            input.to_str().unwrap(),
            "--programs",
            "0",
            "--output",
            first.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!overwrite.status.success());
    assert!(String::from_utf8_lossy(&overwrite.stderr).contains("refusing overwrite"));

    let program_only = temp.path().join("program-only");
    let changed = cli()
        .args([
            "extract",
            input.to_str().unwrap(),
            "--programs",
            "0",
            "--output",
            program_only.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(changed.status.success());
    let only_manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(program_only.join("manifest.json")).unwrap()).unwrap();
    assert_ne!(
        manifest["selection_identity_sha256"],
        only_manifest["selection_identity_sha256"]
    );
}

#[test]
fn malformed_input_and_invalid_selection_are_rejected() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("bad.sf2");
    let mut bytes = synthetic_sf2_with_sm24(false);
    bytes[4] = 0;
    fs::write(&input, bytes).unwrap();
    let result = cli()
        .args(["inspect", input.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("RIFF size"));

    write_fixture(&input);
    let result = cli()
        .args([
            "extract",
            input.to_str().unwrap(),
            "--drums",
            "128",
            "--output",
            temp.path().join("out").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("0..=127"));

    let mut invalid_reference = synthetic_sf2_with_sm24(false);
    let pgen = invalid_reference
        .windows(4)
        .position(|window| window == b"pgen")
        .unwrap();
    let instrument_amount = pgen + 8 + 4 + 2;
    invalid_reference[instrument_amount..instrument_amount + 2]
        .copy_from_slice(&99u16.to_le_bytes());
    fs::write(&input, invalid_reference).unwrap();
    let result = cli()
        .args(["list", input.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("invalid instrument"));
}

#[test]
fn sm24_is_preserved_as_interleaved_pcm24() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("sm24.sf2");
    fs::write(&input, synthetic_sf2_with_sm24(true)).unwrap();
    let output = temp.path().join("out");
    let result = cli()
        .args([
            "extract",
            input.to_str().unwrap(),
            "--programs",
            "0",
            "--output",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let wav = fs::read(output.join("samples/sample-00000.wav")).unwrap();
    assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 24);
    assert_eq!(wav.len(), 44 + 16 * 3);
    let samples = [
        0i16, 1000, 2000, 3000, 4000, 3000, 2000, 1000, -1000, -2000, -3000, -4000, -3000, -2000,
        -1000, 0,
    ];
    for frame in 0..16usize {
        assert_eq!(wav[44 + frame * 3], frame as u8);
        assert_eq!(wav[44 + frame * 3 + 1], samples[frame].to_le_bytes()[0]);
        assert_eq!(wav[44 + frame * 3 + 2], samples[frame].to_le_bytes()[1]);
    }
}

#[test]
fn extraction_preserves_signed_sample_pitch_correction_from_synthetic_sf2() {
    let temp = tempdir().unwrap();
    for correction in [0_i8, 49, -47] {
        let input = temp.path().join(format!("pitch-{correction}.sf2"));
        let mut bytes = synthetic_sf2_with_sm24(false);
        let shdr = bytes
            .windows(4)
            .position(|window| window == b"shdr")
            .unwrap();
        // First Sample Header: chunk header + fixed name + five u32 fields
        // + Original Pitch byte, followed by signed chPitchCorrection.
        bytes[shdr + 8 + 41] = correction as u8;
        fs::write(&input, bytes).unwrap();
        let output_dir = temp.path().join(format!("ir-{correction}"));
        let output = cli()
            .args([
                "extract",
                input.to_str().unwrap(),
                "--programs",
                "0",
                "--output",
                output_dir.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(output_dir.join("manifest.json")).unwrap()).unwrap();
        let zone = &manifest["selections"][0]["zones"][0];
        assert_eq!(zone["sample_header"]["pitch_correction"], correction);
        assert_eq!(manifest["samples"][0]["pitch_correction"], correction);
    }
}

#[test]
fn invalid_sample_bounds_and_concurrent_output_are_handled_safely() {
    let temp = tempdir().unwrap();
    let malformed = temp.path().join("invalid-sample.sf2");
    let mut bytes = synthetic_sf2_with_sm24(false);
    let shdr = bytes
        .windows(4)
        .position(|window| window == b"shdr")
        .unwrap();
    let sample_end = shdr + 8 + 20 + 4;
    bytes[sample_end..sample_end + 4].copy_from_slice(&9999u32.to_le_bytes());
    fs::write(&malformed, bytes).unwrap();
    let result = cli()
        .args(["inspect", malformed.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("out-of-pool"));

    let input = temp.path().join("valid.sf2");
    write_fixture(&input);
    let output = temp.path().join("raced-output");
    let mut first = cli()
        .args([
            "extract",
            input.to_str().unwrap(),
            "--programs",
            "0",
            "--output",
            output.to_str().unwrap(),
        ])
        .spawn()
        .unwrap();
    let second = cli()
        .args([
            "extract",
            input.to_str().unwrap(),
            "--programs",
            "0",
            "--output",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let first_status = first.wait().unwrap();
    assert_ne!(first_status.success(), second.status.success());
    assert!(output.join("manifest.json").is_file());
    assert_eq!(
        fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains("sf2-stage"))
            .count(),
        0
    );
}

#[cfg(unix)]
#[test]
fn input_symlink_is_rejected() {
    use std::os::unix::fs::symlink;
    let temp = tempdir().unwrap();
    let target = temp.path().join("target.sf2");
    let link = temp.path().join("link.sf2");
    write_fixture(&target);
    symlink(&target, &link).unwrap();
    let result = cli()
        .args(["inspect", link.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("regular file"));

    let link_out = temp.path().join("out-link");
    let real_out = temp.path().join("existing");
    fs::create_dir(&real_out).unwrap();
    symlink(&real_out, &link_out).unwrap();
    let result = cli()
        .args([
            "extract",
            target.to_str().unwrap(),
            "--programs",
            "0",
            "--output",
            link_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(real_out.read_dir().unwrap().next().is_none());
}
