use std::fmt;

pub struct Note {
    mask: u8,
    pub duration_ms: u32,
}

struct HoleMapping {
    midi: u8,
    mask: u8,
}

pub const AIR_BIT: u8 = 0b1000_0000;
pub const HOLE_MASK: u8 = 0b0011_1111;

const HOLE_MAPPINGS: [HoleMapping; 8] = [
    HoleMapping { midi: 74, mask: AIR_BIT | 0b0011_1111 }, // D5 
    HoleMapping { midi: 76, mask: AIR_BIT | 0b0001_1111 }, // E5  
    HoleMapping { midi: 78, mask: AIR_BIT | 0b0000_1111 }, // F#5 
    HoleMapping { midi: 79, mask: AIR_BIT | 0b0000_0111 }, // G5  
    HoleMapping { midi: 81, mask: AIR_BIT | 0b0000_0011 }, // A5 
    HoleMapping { midi: 83, mask: AIR_BIT | 0b0000_0001 }, // B5  
    HoleMapping { midi: 84, mask: AIR_BIT | 0b0000_0110 }, // C6 
    HoleMapping { midi: 85, mask: AIR_BIT | 0b0000_0000 }, // C#6
];

impl Note {
    pub fn empty(duration_ms: u32) -> Self {
        Self { mask: 0x00, duration_ms }
    }

    pub fn from_midi_note(midi_note: u8, duration_ms: u32) -> Self {
        Self {
            mask: Note::midi_to_mask(midi_note),
            duration_ms,
        }
    }

    pub fn mask(&self) -> u8 {
        self.mask
    }

    pub fn is_rest(&self) -> bool {
        (self.mask & AIR_BIT) == 0
    }

    pub fn holes(&self) -> u8 {
        self.mask & HOLE_MASK
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(5);
        buf.push(self.mask);
        buf.extend_from_slice(&self.duration_ms.to_le_bytes());
        buf
    }

    fn midi_to_mask(midi_note: u8) -> u8 {
        let mut note = midi_note;
        let low = HOLE_MAPPINGS[0].midi;

        while note < low {
            note += 12;
        }
        while note >= low + 12 {
            note -= 12;
        }

        let mut best = &HOLE_MAPPINGS[0];
        let mut best_dist = note.abs_diff(best.midi);

        for entry in &HOLE_MAPPINGS[1..] {
            let dist = note.abs_diff(entry.midi);
            if dist < best_dist {
                best = entry;
                best_dist = dist;
            }
        }

        best.mask
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "mask=0b{:08b} | duration={}ms", self.mask, self.duration_ms)
    }
}