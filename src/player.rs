use crate::note::Note;
use std::f32::consts::PI;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

pub struct Player {
    sample_rate: u32,
}

impl Player {
    pub fn new(sample_rate: u32) -> Self {
        Self { sample_rate }
    }

    pub fn play(&self, notes: &[Note]) -> Result<(), String> {
        let mut samples = Vec::new();
        let mut phase = 0.0_f32;

        for note in notes {
            let duration = Duration::from_millis(u64::from(note.duration_ms));
            let freq = Self::note_freq(note);
            self.append_tone(&mut samples, &mut phase, freq, duration);
        }

        let pcm = Self::samples_to_le_bytes(&samples);
        self.write_to_aplay(&pcm)
    }

    fn note_freq(note: &Note) -> f32 {
        if note.is_rest() {
            return 0.0;
        }
        Self::mask_to_freq(note.holes())
    }

    fn append_tone(
        &self,
        out: &mut Vec<f32>,
        phase: &mut f32,
        freq_hz: f32,
        duration: Duration,
    ) {
        let total = (duration.as_secs_f32() * self.sample_rate as f32).round() as usize;
        let step = 2.0 * PI * freq_hz / self.sample_rate as f32;

        for _ in 0..total {
            if freq_hz <= 0.0 {
                out.push(0.0);
            } else {
                out.push(phase.sin() * 0.2);
                *phase = (*phase + step) % (2.0 * PI);
            }
        }
    }

    fn samples_to_le_bytes(samples: &[f32]) -> Vec<u8> {
        let mut buf = Vec::with_capacity(samples.len() * 4);
        for &s in samples {
            buf.extend_from_slice(&s.to_le_bytes());
        }
        buf
    }

    fn write_to_aplay(&self, pcm: &[u8]) -> Result<(), String> {
        let mut child = Command::new("aplay")
            .args([
                "-q",
                "-f",
                "FLOAT_LE",
                "-r",
                &self.sample_rate.to_string(),
                "-c",
                "1",
            ])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed to spawn aplay: {e}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(pcm)
                .map_err(|e| format!("failed to write PCM to aplay: {e}"))?;
        }

        let status = child
            .wait()
            .map_err(|e| format!("aplay failed while waiting: {e}"))?;

        if !status.success() {
            return Err(format!("aplay exited with status {status}"));
        }

        Ok(())
    }

    fn mask_to_freq(holes: u8) -> f32 {
        match holes & 0b0011_1111 {
            0b0011_1111 => 587.33,  // D5  (MIDI 74)
            0b0001_1111 => 659.25,  // E5  (MIDI 76)
            0b0000_1111 => 739.99,  // F#5 (MIDI 78)
            0b0000_0111 => 783.99,  // G5  (MIDI 79)
            0b0000_0011 => 880.00,  // A5  (MIDI 81)
            0b0000_0001 => 987.77,  // B5  (MIDI 83)
            0b0000_0110 => 1046.50, // C6  (MIDI 84)
            0b0000_0000 => 1108.73, // C#6 (MIDI 85)
            _ => 0.0,
        }
    }
}