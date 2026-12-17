// kind = "pass"
// stdout = "3\n10\n16\ntrue\n"
// exit = 0
// ---
// `line!()` is the line its invocation sits on, as a `u32`.
fn at_start() -> u32 {
    line!()
}

fn later() -> u32 {
    let pad = 1;

    line!() + pad
}

fn main() {
    println!("{}", at_start());
    println!("{}", later());

    println!("{}", line!());
    let kind = line!() > 0;
    println!("{}", kind);
}
