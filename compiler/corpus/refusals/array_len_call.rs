// A length computed by a `const fn`: rustc evaluates the call in the constant
// position and builds the program, and this build refuses the shape by name
// rather than folding a call it cannot run. Written with `const` because the
// fixture is only a claim about this compiler's gap if rustc accepts it: a
// non-const call here is rustc's own E0015, which is the program's error and not
// a surface this build owes.
const fn count() -> usize {
    3
}

struct S {
    xs: [u8; count()],
}

fn main() {
    let s = S { xs: [0; count()] };
    println!("{}", s.xs.len());
}
