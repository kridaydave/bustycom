// kind = "pass"
// stdout = "primary\nprimary\nother\nother\n"
// exit = 0
//
// A nested or-pattern: `Some(Color::Red | Color::Green)` is the tuple variant
// `Some` whose payload is itself an or-pattern. The payload is read out of the
// option once and the alternatives test that one value, so the option keeps its
// single owner.
// ---
enum Color {
    Red,
    Green,
    Blue,
}

fn describe(c: Option<Color>) -> &'static str {
    match c {
        Some(Color::Red | Color::Green) => "primary",
        _ => "other",
    }
}

fn main() {
    println!("{}", describe(Some(Color::Red)));
    println!("{}", describe(Some(Color::Green)));
    println!("{}", describe(Some(Color::Blue)));
    println!("{}", describe(None));
}
