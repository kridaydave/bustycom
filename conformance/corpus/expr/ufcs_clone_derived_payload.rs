// kind = "pass"
// stdout = "x x\n"
// exit = 0
//
// `Clone::clone(&inner)` on a derived `Clone` whose field owns a buffer. The
// receiver is checked once, exactly as written, and the call clones through the
// derived impl — a build that checked the receiver twice reported
// `E0505: cannot move out of `inner.name` because it is borrowed` on a program
// rustc runs. The second name printed is the proof the original was not moved.
// ---
#[derive(Clone)]
struct Inner {
    name: String,
}

fn main() {
    let inner = Inner { name: String::from("x") };
    let copy = Clone::clone(&inner);
    println!("{} {}", copy.name, inner.name);
}
