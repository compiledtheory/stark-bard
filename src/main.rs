use std::io::{self, Write};

mod midi_parser;
mod note;
mod player;
mod track_meta;

fn prompt_track_index(track_count: usize) -> Result<usize, String> {
    if track_count == 0 {
        return Err("MIDI file contains no tracks".to_string());
    }

    print!("Select track index (0..{}): ", track_count - 1);
    io::stdout()
        .flush()
        .map_err(|e| format!("failed to flush stdout: {e}"))?;

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|e| format!("failed to read input: {e}"))?;

    let idx: usize = input
        .trim()
        .parse()
        .map_err(|_| format!("invalid track index '{}'", input.trim()))?;

    if idx >= track_count {
        return Err(format!(
            "track index {idx} out of range (0..{})",
            track_count - 1
        ));
    }

    Ok(idx)
}

fn main() -> Result<(), String> {
    eprintln!("1. loading midi...");
    let parser = midi_parser::MidiParser::from_file(
        "/home/kuba/Projects/stark-bard/We-Wish-You-A-Merry-Christmas-1.mid",
    )?;
    eprintln!("2. parsing tracks...");
    let mut tracks = parser.parse_tracks()?;
    eprintln!("3. parsed {} tracks", tracks.len());
    for (i, track) in tracks.iter().enumerate() {
        println!("[{i}] {track}");
    }

    let idx = prompt_track_index(tracks.len())?;
    let selected = tracks.swap_remove(idx);

    let player = player::Player::new(48_000);
    player.play(&selected.notes)?;

    Ok(())
}