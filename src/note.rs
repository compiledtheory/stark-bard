use std::fmt;

pub const AIR_BIT: u8 = 0b1000_0000;
pub const OCTAVE_BIT: u8 = 0b0100_0000;
pub const HOLE_MASK: u8 = 0b0011_1111;
pub const NOTE_BYTE_LEN: usize = 5;

pub const PLAYABLE_PITCH_CLASSES: [u8; 8] = [0, 1, 2, 4, 6, 7, 9, 11];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    mask: u8,
    pub duration_ms: u32,
}

struct HoleMapping {
    midi: u8,
    holes: u8,
    freq_hz: f32,
}

const HOLE_MAPPINGS: [HoleMapping; 8] = [
    HoleMapping {
        midi: 74,
        holes: 0b0011_1111,
        freq_hz: 587.33,
    }, // D5
    HoleMapping {
        midi: 76,
        holes: 0b0001_1111,
        freq_hz: 659.25,
    }, // E5
    HoleMapping {
        midi: 78,
        holes: 0b0000_1111,
        freq_hz: 739.99,
    }, // F#5
    HoleMapping {
        midi: 79,
        holes: 0b0000_0111,
        freq_hz: 783.99,
    }, // G5
    HoleMapping {
        midi: 81,
        holes: 0b0000_0011,
        freq_hz: 880.00,
    }, // A5
    HoleMapping {
        midi: 83,
        holes: 0b0000_0001,
        freq_hz: 987.77,
    }, // B5
    HoleMapping {
        midi: 84,
        holes: 0b0000_0110,
        freq_hz: 1046.50,
    }, // C6
    HoleMapping {
        midi: 85,
        holes: 0b0000_0000,
        freq_hz: 1108.73,
    }, // C#6
];

impl Note {
    pub fn empty(duration_ms: u32) -> Self {
        Self {
            mask: 0x00,
            duration_ms,
        }
    }

    pub fn from_raw(mask: u8, duration_ms: u32) -> Self {
        Self { mask, duration_ms }
    }

    pub fn from_midi_note(midi_note: u8, duration_ms: u32) -> Self {
        Self {
            mask: Self::midi_to_mask(midi_note),
            duration_ms,
        }
    }

    pub fn mask(&self) -> u8 {
        self.mask
    }

    pub fn is_rest(&self) -> bool {
        (self.mask & AIR_BIT) == 0
    }

    pub fn is_high_octave(&self) -> bool {
        !self.is_rest() && (self.mask & OCTAVE_BIT) != 0
    }

    pub fn holes(&self) -> u8 {
        self.mask & HOLE_MASK
    }

    pub fn frequency_hz(&self) -> Option<f32> {
        if self.is_rest() {
            return None;
        }

        let holes = self.holes();
        let base_freq = HOLE_MAPPINGS
            .iter()
            .find(|entry| entry.holes == holes)
            .map(|entry| entry.freq_hz)?;

        if self.is_high_octave() {
            Some(base_freq * 2.0)
        } else {
            Some(base_freq)
        }
    }

    pub fn to_bytes(self) -> [u8; NOTE_BYTE_LEN] {
        let dur = self.duration_ms.to_le_bytes();
        [self.mask, dur[0], dur[1], dur[2], dur[3]]
    }

    pub fn from_bytes(bytes: [u8; NOTE_BYTE_LEN]) -> Self {
        let mask = bytes[0];
        let duration_ms = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
        Self { mask, duration_ms }
    }

    fn midi_to_mask(midi_note: u8) -> u8 {
        let low = HOLE_MAPPINGS[0].midi;
        let mut note = midi_note;

        while note < low {
            note += 12;
        }
        while note >= low + 24 {
            note -= 12;
        }

        let (base_note, octave_bit) = if note >= low + 12 {
            (note - 12, OCTAVE_BIT)
        } else {
            (note, 0)
        };

        let best = HOLE_MAPPINGS
            .iter()
            .min_by_key(|entry| base_note.abs_diff(entry.midi))
            .unwrap_or(&HOLE_MAPPINGS[0]);

        AIR_BIT | octave_bit | best.holes
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "mask=0b{:08b} | duration={}ms",
            self.mask, self.duration_ms
        )
    }
}
