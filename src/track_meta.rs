use crate::note::{Note, PLAYABLE_PITCH_CLASSES};
use midly::{MetaMessage, MidiMessage, Track, TrackEventKind};
use std::fmt;

const RETRIGGER_GAP_MS: u32 = 20;
const SHIFTS: [i8; 12] = [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, -6];

pub struct TrackMeta {
    pub name: String,
    tempos: Vec<String>,
    note_ons: u32,
    min_note: u8,
    max_note: u8,
    pub transpose: i8,
    pub notes: Vec<Note>,
}

impl TrackMeta {
    pub fn new() -> Self {
        Self {
            name: String::from("<unnamed>"),
            tempos: Vec::new(),
            note_ons: 0,
            min_note: u8::MAX,
            max_note: u8::MIN,
            transpose: 0,
            notes: Vec::new(),
        }
    }

    pub fn add_meta<'a>(
        &mut self,
        track: &Track<'a>,
        ticks_per_beat: u16,
        tempo_map: &[(u64, f64)],
    ) {
        let mut us_per_beat: f64 = 500_000.0;
        let mut abs_tick: u64 = 0;
        let mut elapsed_ms: f64 = 0.0;
        let mut last_end_ms: f64 = 0.0;
        let mut active: Option<(u8, f64)> = None;
        let mut raw_notes: Vec<(Option<u8>, u32)> = Vec::new();
        let mut tempo_idx = 0usize;

        for ev in track {
            let delta = ev.delta.as_int() as u64;
            abs_tick += delta;

            while tempo_idx < tempo_map.len() && tempo_map[tempo_idx].0 <= abs_tick {
                us_per_beat = tempo_map[tempo_idx].1;
                tempo_idx += 1;
            }

            let ms_per_tick = us_per_beat / (1000.0 * ticks_per_beat as f64);
            elapsed_ms += (delta as f64) * ms_per_tick;

            self.match_meta(
                &ev.kind,
                &mut us_per_beat,
                elapsed_ms,
                &mut last_end_ms,
                &mut active,
                &mut raw_notes,
            );
        }

        Self::close_active(&mut active, elapsed_ms, &mut last_end_ms, &mut raw_notes);

        if self.note_ons == 0 {
            self.min_note = 0;
            self.max_note = 0;
            return;
        }

        self.transpose = Self::find_best_transpose(&raw_notes);
        for (maybe_midi, duration_ms) in raw_notes {
            match maybe_midi {
                Some(midi_note) => {
                    let shifted = (midi_note as i16 + self.transpose as i16).clamp(0, 127) as u8;
                    self.push_note(Note::from_midi_note(shifted, duration_ms));
                }
                None => self.push_note(Note::empty(duration_ms)),
            }
        }
    }

    fn match_meta<'a>(
        &mut self,
        ev_kind: &TrackEventKind<'a>,
        us_per_beat: &mut f64,
        elapsed_ms: f64,
        last_end_ms: &mut f64,
        active: &mut Option<(u8, f64)>,
        raw_notes: &mut Vec<(Option<u8>, u32)>,
    ) {
        match ev_kind {
            TrackEventKind::Meta(MetaMessage::TrackName(raw)) => {
                self.name = String::from_utf8_lossy(raw).trim().to_string();
            }
            TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                *us_per_beat = us.as_int() as f64;
                let bpm = 60_000_000.0 / *us_per_beat;
                self.tempos
                    .push(format!("{bpm:.1} BPM ({} us)", us.as_int()));
            }
            TrackEventKind::Midi {
                message: MidiMessage::NoteOn { key, vel },
                ..
            } if vel.as_int() > 0 => {
                let n = key.as_int();
                self.note_ons += 1;
                self.min_note = self.min_note.min(n);
                self.max_note = self.max_note.max(n);

                Self::close_active(active, elapsed_ms, last_end_ms, raw_notes);

                if !raw_notes.is_empty() {
                    let gap_ms = (elapsed_ms - *last_end_ms).max(0.0).round() as u32;
                    if gap_ms > 0 {
                        raw_notes.push((None, gap_ms));
                    }
                }

                *active = Some((n, elapsed_ms));
            }
            TrackEventKind::Midi {
                message: MidiMessage::NoteOff { .. },
                ..
            }
            | TrackEventKind::Midi {
                message: MidiMessage::NoteOn { .. },
                ..
            } => {
                Self::close_active(active, elapsed_ms, last_end_ms, raw_notes);
            }
            _ => {}
        }
    }

    fn close_active(
        active: &mut Option<(u8, f64)>,
        now_ms: f64,
        last_end_ms: &mut f64,
        raw_notes: &mut Vec<(Option<u8>, u32)>,
    ) {
        if let Some((midi_note, start_ms)) = active.take() {
            let duration_ms = (now_ms - start_ms).max(0.0).round() as u32;
            if duration_ms > 0 {
                raw_notes.push((Some(midi_note), duration_ms));
            }
            *last_end_ms = now_ms;
        }
    }

    fn pitch_class_error(pc: u8) -> u64 {
        PLAYABLE_PITCH_CLASSES
            .iter()
            .map(|&p| {
                let diff = pc.abs_diff(p);
                diff.min(12 - diff) as u64
            })
            .min()
            .unwrap_or(0)
    }

    fn find_best_transpose(raw_notes: &[(Option<u8>, u32)]) -> i8 {
        let mut best_shift = 0i8;
        let mut best_score = u64::MAX;

        for shift in SHIFTS {
            let score: u64 = raw_notes
                .iter()
                .filter_map(|&(maybe_midi, dur_ms)| maybe_midi.map(|m| (m, dur_ms)))
                .map(|(midi, dur_ms)| {
                    let shifted_pc = (midi as i16 + shift as i16).rem_euclid(12) as u8;
                    Self::pitch_class_error(shifted_pc) * dur_ms as u64
                })
                .sum();

            if score < best_score {
                best_score = score;
                best_shift = shift;
            }
        }

        best_shift
    }

    fn push_note(&mut self, note: Note) {
        if note.is_rest() {
            self.notes.push(note);
            return;
        }

        let Some(prev) = self.notes.last_mut() else {
            self.notes.push(note);
            return;
        };

        if prev.mask() == note.mask() && prev.duration_ms > RETRIGGER_GAP_MS {
            prev.duration_ms -= RETRIGGER_GAP_MS;
            self.notes.push(Note::empty(RETRIGGER_GAP_MS));
        }

        self.notes.push(note);
    }

    pub fn as_string(&self) -> String {
        let tempos = if self.tempos.is_empty() {
            "none".to_string()
        } else {
            self.tempos.join(", ")
        };

        format!(
            "name=\"{}\" | notes={} | range={}..={} | transpose={:+} | tempos=[{}]",
            self.name, self.note_ons, self.min_note, self.max_note, self.transpose, tempos
        )
    }
}

impl Default for TrackMeta {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for TrackMeta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_string())
    }
}
