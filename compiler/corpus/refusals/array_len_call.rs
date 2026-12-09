// A length computed by a function is a value no constant can name: rustc refuses
// it with E0015 ("cannot call non-const function"), and this build refuses the
// shape by name rather than folding a call it cannot run.
fn count() -> usize {
    3
}

struct S {
    xs: [u8; count()],
}

fn main() {
    let s = S { xs: [0; count()] };
    println!("{}", s.xs.len());
}
