// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// The over-acceptance control for E0071: a struct literal written through an
// alias of that struct is the struct's literal, not an error. rustc expands the
// alias and builds `S`; a build that refuses the path because it could not read
// a variant off the alias' own def has classified a program that resolves as if
// it did not, which is worse than answering the wrong code.
// ---
struct S {
    x: i32,
}

type P = S;

fn main() {
    let v = P { x: 41 };
    println!("{}", v.x + 1);
}
