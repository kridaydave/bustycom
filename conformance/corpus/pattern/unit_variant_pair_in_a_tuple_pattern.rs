// kind = "pass"
// stdout = "both\nneither\nsecond only\n"
// exit = 0
//
// A bare `None` in a tuple element is the variant, not a fresh binding. Read as
// a binding it was one name bound twice — `E0416`, a refusal of a program rustc
// builds — and read as a single binding it matched every value, so the first
// line below would have printed `some` for any pair. The mixed pair prints the
// arm it takes, which is what a binding would swallow.
// ---
fn main() {
    let (a, b): (Option<u8>, Option<u8>) = (None, None);
    match (a, b) {
        (None, None) => println!("both"),
        (None, _) => println!("first only"),
        (_, None) => println!("second only"),
        _ => println!("neither"),
    }
    let (c, d): (Option<u8>, Option<u8>) = (Some(1), Some(2));
    match (c, d) {
        (None, _) => println!("some"),
        (_, None) => println!("some"),
        _ => println!("neither"),
    }
    let (e, f): (Option<u8>, Option<u8>) = (Some(1), None);
    match (e, f) {
        (None, _) => println!("first only"),
        (_, None) => println!("second only"),
        _ => println!("neither"),
    }
}
