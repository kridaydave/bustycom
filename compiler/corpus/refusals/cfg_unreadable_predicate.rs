// A `cfg!` predicate this build cannot read: refused rather than folded to `false`,
// because a wrong `false` compiles the other arm of the program.
fn main() {
    if cfg!(foo = 1) {
        println!("one");
    }
}
