// kind = "pass"
// stdout = "irrefutable\n"
// exit = 0
//
// An or-pattern in a `let`, where rustc requires the parentheses and an
// irrefutable pattern: `Flip::On | Flip::Off` is every value of a two-variant
// enum, and `Some(_) | None` is every value of an `Option`. Neither may bind a
// name, because `None` has none to bind.
// ---
enum Flip {
    On,
    Off,
}

fn main() {
    let f = Flip::On;
    let (Flip::On | Flip::Off) = f;
    let g = Flip::Off;
    let (Flip::Off | Flip::On) = g;
    let o: Option<i32> = None;
    let (Some(_) | None) = o;
    println!("irrefutable");
}
