// kind = "pass"
// stdout = "0 0\n"
// exit = 0
//
// A macro invocation in a turbofish type argument (`parse::<Ty![u8]>()`), which
// syn writes as `input.parse::<Token![=]>()`.
// ---
macro_rules! Ty {
    [u8] => { u8 };
    [u16] => { u16 };
}

fn parse<T: Default>() -> T {
    T::default()
}

fn main() {
    let x: u8 = parse::<Ty![u8]>();
    let y: u16 = parse::<Ty![u16]>();
    println!("{} {}", x, y);
}
