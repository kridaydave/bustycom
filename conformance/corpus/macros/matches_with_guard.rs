// kind = "pass"
// stdout = "true\nfalse\n"
// exit = 0
// ---
//
// `matches!(value, pattern if guard)`: clap_builder's parser uses a guard in a
// `matches!` over its parse state.
enum S {
    A(i32),
    B,
}

fn main() {
    let s = S::A(3);
    println!("{}", matches!(s, S::A(x) if x > 1));
    let s = S::A(0);
    println!("{}", matches!(s, S::A(x) if x > 1));
}
