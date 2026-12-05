use synthetic_input::{Key, SyntheticInput};

#[test]
#[ignore = "needs KWin"]
fn a_chord_reaches_kwin() {
    let input = SyntheticInput::connect().expect("KWin offers fake input");
    input.chord(&[Key::LeftShift]).expect("a lone Shift is delivered");
}
