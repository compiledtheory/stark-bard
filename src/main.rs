use stark_bard::debug_ui;
use stark_bard::midi_parser::MidiParser;
use stark_bard::note::Note;
use stark_bard::player::Player;
use stark_bard::transport::{DEFAULT_ESP_PORT, EspClient};
use std::env;
use std::io::{self, Write};

const DEFAULT_SAMPLE_RATE: u32 = 48_000;
const DEFAULT_ESP_ADDR: &str = "192.168.0.50:7878";
const ESP_ADDR_ENV: &str = "STARK_BARD_ESP_ADDR";

enum OutputMode {
    Local,
    Esp(Option<String>),
    Debug(Option<String>),
}

struct CliArgs {
    midi_path: Option<String>,
    mode: Option<OutputMode>,
}

fn usage() -> String {
    format!(
        "Usage:\n\
         \x20 stark_bard [midi_file] [--local | --esp <ip[:port]> | --debug [ip[:port]]]\n\
         \n\
         Options:\n\
         \x20 --local                Play selected track locally via aplay\n\
         \x20 --esp <ip[:port]>      Stream selected track to ESP32 (default port {DEFAULT_ESP_PORT})\n\
         \x20 --debug [ip[:port]]    Open live keyboard debug window (hold A S D J K L)\n\
         \x20 (run with no args for interactive menu; defaults to {DEFAULT_ESP_ADDR} or {ESP_ADDR_ENV})"
    )
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1).peekable();
    let mut midi_path: Option<String> = None;
    let mut mode: Option<OutputMode> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(usage()),
            "--local" => mode = Some(OutputMode::Local),
            "--esp" => {
                let addr = args
                    .next()
                    .ok_or_else(|| format!("--esp requires an address\n\n{}", usage()))?;
                mode = Some(OutputMode::Esp(Some(addr)));
            }
            "--debug" => {
                let addr = args.next_if(|next| !next.starts_with('-'));
                mode = Some(OutputMode::Debug(addr));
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

    Ok(CliArgs { midi_path, mode })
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

fn prompt_midi_path() -> Result<String, String> {
    let path = read_prompt("MIDI file path: ")?;
    if path.is_empty() {
        Err("MIDI file path cannot be empty".to_string())
    } else {
        Ok(path)
    }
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

fn default_esp_addr() -> String {
    if let Ok(addr) = env::var(ESP_ADDR_ENV) {
        let trimmed = addr.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    read_dotenv_var(".env", ESP_ADDR_ENV).unwrap_or_else(|| DEFAULT_ESP_ADDR.to_string())
}

fn read_dotenv_var(path: &str, key: &str) -> Option<String> {
    let contents = std::fs::read_to_string(path).ok()?;
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            let value = v.trim().trim_matches('"').trim_matches('\'');
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn prompt_esp_addr() -> Result<String, String> {
    let default_addr = default_esp_addr();
    let input = read_prompt(&format!("ESP32 address [default {default_addr}]: "))?;
    if input.is_empty() {
        Ok(default_addr)
    } else {
        Ok(input)
    }
}

fn prompt_mode() -> Result<OutputMode, String> {
    println!("Select mode:");
    println!("  [1] Local player (aplay)");
    println!("  [2] Send song over Wi-Fi to ESP32");
    println!("  [3] Live debug mode (keyboard -> ESP32)");

    let choice = read_prompt("Choice (1/2/3): ")?;
    match choice.as_str() {
        "1" | "local" | "l" => Ok(OutputMode::Local),
        "2" | "wifi" | "esp" | "w" => Ok(OutputMode::Esp(Some(prompt_esp_addr()?))),
        "3" | "debug" | "d" => Ok(OutputMode::Debug(Some(prompt_esp_addr()?))),
        _ => Err(format!("invalid mode choice '{choice}'")),
    }
}

fn load_selected_track(midi_path: Option<String>) -> Result<Vec<Note>, String> {
    let path = match midi_path {
        Some(path) => path,
        None => prompt_midi_path()?,
    };
    let parser = MidiParser::from_file(&path)?;
    let mut tracks = parser.parse_tracks()?;

    for (i, track) in tracks.iter().enumerate() {
        println!("[{i}] {track}");
    }

    let idx = prompt_track_index(tracks.len())?;
    Ok(tracks.swap_remove(idx).notes)
}

fn send_to_esp(addr: &str, notes: &[Note]) -> Result<(), String> {
    let client = EspClient::from_addr_str(addr).map_err(|e| e.to_string())?;
    eprintln!("Sending {} notes to {}...", notes.len(), client.addr());
    client.send_song(notes, 0).map_err(|e| e.to_string())?;
    println!("ESP32 acknowledged song (ACK).");
    Ok(())
}

fn main() -> Result<(), String> {
    let cli = parse_args()?;
    let mode = match cli.mode {
        Some(mode) => mode,
        None => prompt_mode()?,
    };

    match mode {
        OutputMode::Debug(addr) => {
            let resolved = addr.unwrap_or_else(default_esp_addr);
            debug_ui::run_live_debug(&resolved)
        }
        OutputMode::Local => {
            let notes = load_selected_track(cli.midi_path)?;
            Player::new(DEFAULT_SAMPLE_RATE).play(&notes)
        }
        OutputMode::Esp(addr) => {
            let resolved = match addr {
                Some(addr) => addr,
                None => prompt_esp_addr()?,
            };
            let notes = load_selected_track(cli.midi_path)?;
            send_to_esp(&resolved, &notes)
        }
    }
}
