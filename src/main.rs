mod ir;
mod sf2;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "functone-sf2",
    version,
    about = "Analyze and extract SoundFont 2 instruments"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Inspect {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    List {
        input: PathBuf,
        #[arg(long, conflicts_with = "drums")]
        programs: bool,
        #[arg(long)]
        drums: bool,
        #[arg(long)]
        json: bool,
        #[arg(long, default_value_t = 0)]
        melodic_bank: u16,
        #[arg(long, default_value_t = 128)]
        drum_bank: u16,
        #[arg(long, default_value_t = 0)]
        drum_preset: u16,
    },
    Extract {
        input: PathBuf,
        #[arg(long)]
        programs: Option<String>,
        #[arg(long)]
        drums: Option<String>,
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
        #[arg(long, default_value_t = 0)]
        melodic_bank: u16,
        #[arg(long, default_value_t = 128)]
        drum_bank: u16,
        #[arg(long, default_value_t = 0)]
        drum_preset: u16,
    },
}

fn parse_numbers(text: &str) -> Result<Vec<u8>, String> {
    if text.is_empty() {
        return Err("selection must not be empty".into());
    }
    text.split(',')
        .map(|item| {
            item.parse::<u8>()
                .map_err(|_| format!("`{item}` is not an integer in the range 0..=255"))
        })
        .collect()
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Command::Inspect { input, json } => {
            let report = sf2::inspect(&input)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                println!("SoundFont: {}", report.soundfont_name);
                println!("Version: {}.{}", report.version.0, report.version.1);
                println!("SHA-256: {}", report.source_sha256);
                println!(
                    "Presets: {}  Instruments: {}  Samples: {}",
                    report.preset_count, report.instrument_count, report.sample_count
                );
                println!("PCM bytes: {}  sm24: {}", report.pcm_bytes, report.has_sm24);
                println!(
                    "Banks: {}",
                    report
                        .banks
                        .iter()
                        .map(u16::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                println!(
                    "Sample rates: {}",
                    report
                        .sample_rates
                        .iter()
                        .map(|(rate, count)| format!("{rate} Hz ({count})"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                for warning in report.warnings {
                    println!("Warning: {warning}");
                }
            }
        }
        Command::List {
            input,
            programs,
            drums,
            json,
            melodic_bank,
            drum_bank,
            drum_preset,
        } => {
            let bank = sf2::load(&input)?;
            let entries = if drums {
                bank.list_drums(drum_bank, drum_preset)?
            } else {
                bank.list_presets(if programs { Some(melodic_bank) } else { None })?
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?
                );
            } else {
                for entry in entries {
                    println!(
                        "bank={} program={} name={:?} keys={} velocities={}",
                        entry.bank,
                        entry.program,
                        entry.name,
                        entry.key_range,
                        entry.velocity_range
                    );
                }
            }
        }
        Command::Extract {
            input,
            programs,
            drums,
            output,
            melodic_bank,
            drum_bank,
            drum_preset,
        } => {
            if programs.is_none() && drums.is_none() {
                return Err("extract requires --programs and/or --drums".into());
            }
            let mut selected_programs = programs
                .as_deref()
                .map(parse_numbers)
                .transpose()?
                .unwrap_or_default();
            let mut selected_drums = drums
                .as_deref()
                .map(parse_numbers)
                .transpose()?
                .unwrap_or_default();
            selected_programs.sort_unstable();
            selected_programs.dedup();
            selected_drums.sort_unstable();
            selected_drums.dedup();
            if selected_programs.is_empty() && selected_drums.is_empty() {
                return Err("selection must not be empty".into());
            }
            if selected_programs.iter().any(|number| *number > 127) {
                return Err("MIDI Program numbers must be in 0..=127".into());
            }
            if selected_drums.iter().any(|number| *number > 127) {
                return Err("percussion Note numbers must be in 0..=127".into());
            }
            let options = sf2::ExtractOptions {
                programs: selected_programs,
                drums: selected_drums,
                melodic_bank,
                drum_bank,
                drum_preset,
            };
            let manifest = sf2::extract(&input, &output, &options)?;
            println!(
                "Extracted {} selected presets and {} unique samples to {}",
                manifest.selections.len(),
                manifest.samples.len(),
                output.display()
            );
            println!("Selection identity: {}", manifest.selection_identity_sha256);
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("functone-sf2: {error}");
        std::process::exit(2);
    }
}
