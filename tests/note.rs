use stark_bard::note::{AIR_BIT, Note, OCTAVE_BIT};

#[test]
fn rest_has_no_air_or_frequency() {
    let rest = Note::empty(250);
    assert!(rest.is_rest());
    assert!(!rest.is_high_octave());
    assert_eq!(rest.frequency_hz(), None);
}

#[test]
fn lower_octave_notes_clear_octave_bit() {
    let d5 = Note::from_midi_note(74, 400);
    assert!(!d5.is_rest());
    assert!(!d5.is_high_octave());
    assert_eq!(d5.holes(), 0b0011_1111);
    assert_eq!(d5.mask(), AIR_BIT | 0b0011_1111);
    assert_eq!(d5.frequency_hz(), Some(587.33));
}

#[test]
fn upper_octave_notes_set_octave_bit_and_double_frequency() {
    let d6 = Note::from_midi_note(86, 400);
    assert!(!d6.is_rest());
    assert!(d6.is_high_octave());
    assert_eq!(d6.holes(), 0b0011_1111);
    assert_eq!(d6.mask(), AIR_BIT | OCTAVE_BIT | 0b0011_1111);
    assert_eq!(d6.frequency_hz(), Some(587.33 * 2.0));

    let c_sharp_7 = Note::from_midi_note(97, 300);
    assert!(c_sharp_7.is_high_octave());
    assert_eq!(c_sharp_7.holes(), 0b0000_0000);
    assert_eq!(c_sharp_7.frequency_hz(), Some(1108.73 * 2.0));
}

#[test]
fn out_of_range_notes_fold_into_two_octave_window() {
    // D4 (62) folds up into D5 (74) -> lower octave
    let low = Note::from_midi_note(62, 100);
    assert!(!low.is_high_octave());
    assert_eq!(low.holes(), 0b0011_1111);

    // D7 (98) folds down into D6 (86) -> upper octave
    let high = Note::from_midi_note(98, 100);
    assert!(high.is_high_octave());
    assert_eq!(high.holes(), 0b0011_1111);
}

#[test]
fn bytes_roundtrip_little_endian() {
    let note = Note::from_midi_note(86, 0x0102_0304);
    let bytes = note.to_bytes();
    assert_eq!(
        bytes,
        [AIR_BIT | OCTAVE_BIT | 0b0011_1111, 0x04, 0x03, 0x02, 0x01]
    );
    assert_eq!(Note::from_bytes(bytes), note);
}
