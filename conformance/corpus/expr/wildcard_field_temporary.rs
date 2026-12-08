// kind = "pass"
// stdout = "made\ndone\n"
// exit = 0
//
// A wildcard over a field of a temporary is a value, not a place: the base has to
// be evaluated for its side effects and the temporary dropped. A wildcard that
// emitted nothing here would print `done` alone — a silent wrong program.
// ---
struct P {
    v: i64,
}

fn make() -> P {
    println!("made");
    P { v: 3 }
}

fn main() {
    let _ = make().v;
    println!("done");
}
