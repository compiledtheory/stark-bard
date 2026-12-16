use stark_bard::midi_parser::MidiParser;
use stark_bard::note::Note;
use stark_bard::player::Player;
use stark_bard::transport::{DEFAULT_ESP_PORT, EspClient};
use std::env;
use std::io::{self, Write};

const DEFAULT_SAMPLE_RATE: u32 = 48_000;
const ESP_ADDR_ENV: &str = "STARK_BARD_ESP_ADDR";

enum OutputTarget {
    Local,
    Esp(String),
    Prompt,
}

struct CliArgs {
    midi_path: String,
    target: OutputTarget,
}

fn usage() -> String {
    format!(
        "Usage: stark_bard <midi_file> [--local | --esp <ip[:port]>]\n\
         \n\
         Options:\n\
         \x20 --local              Play selected track locally via aplay\n\
         \x20 --esp <ip[:port]>    Stream selected track to ESP32 (default port {DEFAULT_ESP_PORT})\n\
         \x20 (omit both to choose interactively; set {ESP_ADDR_ENV} for a default ESP32 IP)"
    )
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut midi_path: Option<String> = None;
    let mut target = OutputTarget::Prompt;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(usage()),
            "--local" => target = OutputTarget::Local,
            "--esp" => {
                let addr = args
                    .next()
                    .ok_or_else(|| format!("--esp requires an address\n\n{}", usage()))?;
                target = OutputTarget::Esp(addr);
            }
            value if value.starts_with('-') => {
                return Err(format!("unknown option '{value}'\n\n{}", usage()));
            }
            path => {
                if midi_path.is_some() {
                    return Err(format!("unexpected argument '{path}'\n\n{}", usage()));
                }
                midi_path = Some(path.to_string());
            }
        }
    }

    let midi_path = midi_path.ok_or_else(|| format!("missing MIDI file path\n\n{}", usage()))?;
    Ok(CliArgs { midi_path, target })
}

fn read_prompt(prompt: &str) -> Result<String, String> {
    print!("{prompt}");
    io::stdout()
        .flush()
        .map_err(|e| format!("failed to flush stdout: {e}"))?;

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|e| format!("failed to read input: {e}"))?;
    Ok(input.trim().to_string())
}

fn prompt_track_index(track_count: usize) -> Result<usize, String> {
    if track_count == 0 {
        return Err("MIDI file contains no tracks".to_string());
    }

    let input = read_prompt(&format!("Select track index (0..{}): ", track_count - 1))?;
    let idx: usize = input
        .parse()
        .map_err(|_| format!("invalid track index '{input}'"))?;

    if idx >= track_count {
        return Err(format!(
            "track index {idx} out of range (0..{})",
            track_count - 1
        ));
    }

    Ok(idx)
}

fn prompt_esp_addr() -> Result<String, String> {
    let default_addr = env::var(ESP_ADDR_ENV).ok();
    let prompt = match &default_addr {
        Some(addr) => format!("ESP32 address [default {addr}]: "),
        None => format!("ESP32 address (ip or ip:{DEFAULT_ESP_PORT}): "),
    };

    let input = read_prompt(&prompt)?;
    if input.is_empty() {
        default_addr.ok_or_else(|| "ESP32 address cannot be empty".to_string())
    } else {
        Ok(input)
    }
}

fn prompt_output_target() -> Result<OutputTarget, String> {
    println!("Select output:");
    println!("  [1] Local player (aplay)");
    println!("  [2] Send over Wi-Fi to ESP32");

    let choice = read_prompt("Choice (1/2): ")?;
    match choice.as_str() {
        "1" | "local" | "l" => Ok(OutputTarget::Local),
        "2" | "wifi" | "esp" | "w" => Ok(OutputTarget::Esp(prompt_esp_addr()?)),
        _ => Err(format!("invalid output choice '{choice}'")),
    }
}

fn dispatch_output(target: OutputTarget, notes: &[Note]) -> Result<(), String> {
    let resolved = match target {
        OutputTarget::Prompt => prompt_output_target()?,
        other => other,
    };

    match resolved {
        OutputTarget::Local => {
            let player = Player::new(DEFAULT_SAMPLE_RATE);
            player.play(notes)
        }
        OutputTarget::Esp(addr) => {
            let client = EspClient::from_addr_str(&addr).map_err(|e| e.to_string())?;
            eprintln!("Sending {} notes to {}...", notes.len(), client.addr());
            client.send_song(notes, 0).map_err(|e| e.to_string())?;
            println!("ESP32 acknowledged song (ACK).");
            Ok(())
        }
        OutputTarget::Prompt => unreachable!("prompt already resolved"),
    }
}

fn main() -> Result<(), String> {
    let cli = parse_args()?;
    let parser = MidiParser::from_file(&cli.midi_path)?;
    let mut tracks = parser.parse_tracks()?;

    for (i, track) in tracks.iter().enumerate() {
        println!("[{i}] {track}");
    }

    let idx = prompt_track_index(tracks.len())?;
    let selected = tracks.swap_remove(idx);

    dispatch_output(cli.target, &selected.notes)
}
