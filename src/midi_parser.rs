use crate::note::Note;
use crate::track_meta::TrackMeta;
use midly::{MetaMessage, Smf, Timing, TrackEventKind};

pub struct MidiParser {
    bytes: Vec<u8>,
}

impl MidiParser {
    pub fn from_file(path: &str) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("failed to read {path}: {e}"))?;

        Ok(Self { bytes })
    }

    pub fn parse_tracks(&self) -> Result<Vec<TrackMeta>, String> {
        let smf = Smf::parse(&self.bytes).map_err(|e| format!("failed to parse MIDI: {e:?}"))?;

        let ticks_per_beat = match smf.header.timing {
            Timing::Metrical(tpb) => tpb.as_int(),
            Timing::Timecode(_, _) => {
                return Err("SMPTE timecode timing is not supported".to_string());
            }
        };

        let mut tempo_map: Vec<(u64, f64)> = Vec::new();
        if let Some(first_track) = smf.tracks.first() {
            let mut abs_tick: u64 = 0;
            for ev in first_track {
                abs_tick += ev.delta.as_int() as u64;
                if let TrackEventKind::Meta(MetaMessage::Tempo(us)) = ev.kind {
                    tempo_map.push((abs_tick, us.as_int() as f64));
                }
            }
        }

        let mut tracks = Vec::with_capacity(smf.tracks.len());
        for track in &smf.tracks {
            let mut track_meta = TrackMeta::new();
            track_meta.add_meta(track, ticks_per_beat, &tempo_map);
            tracks.push(track_meta);
        }

        Ok(tracks)
    }

    pub fn extract_notes(&self, track_name: &str) -> Result<Vec<Note>, String> {
        let tracks = self.parse_tracks()?;
        for track in tracks {
            if track
                .name
                .to_lowercase()
                .contains(&track_name.to_lowercase())
            {
                return Ok(track.notes);
            }
        }

        Err(format!("no track matching '{track_name}' found"))
    }
}
