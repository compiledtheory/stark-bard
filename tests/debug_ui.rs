use stark_bard::debug_ui::{AirState, KeyboardMaskState, Octave};
use stark_bard::note::{AIR_BIT, OCTAVE_BIT};

#[test]
fn simultaneous_a_and_s_closes_both_holes() {
    let state = KeyboardMaskState {
        holes: [true, true, false, false, false, false],
        air: AirState::On,
        octave: Octave::Low,
    };
    assert_eq!(state.to_mask(), AIR_BIT | 0b0000_0011);
}

#[test]
fn all_six_holes_and_high_octave_sets_expected_bits() {
    let state = KeyboardMaskState {
        holes: [true; 6],
        air: AirState::On,
        octave: Octave::High,
    };
    assert_eq!(state.to_mask(), AIR_BIT | OCTAVE_BIT | 0b0011_1111);
}

#[test]
fn octave_bit_is_cleared_when_air_is_off() {
    let state = KeyboardMaskState {
        holes: [true, false, true, false, false, false],
        air: AirState::Off,
        octave: Octave::High,
    };
    assert_eq!(state.to_mask(), 0b0000_0101);
}
