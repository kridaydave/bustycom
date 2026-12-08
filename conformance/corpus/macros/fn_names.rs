// kind = "pass"
// stdout = "42 1\n"
// exit = 0
//
// a `fn` a transcriber writes: its parameters are bindings that end with its body,
// so a second item in the same transcriber does not see them, and a name a
// metavariable supplies as the function's name is written as it came
// ---
macro_rules! accessor {
    ($n:ident) => { fn $n(v: i64) -> i64 { v } };
}
macro_rules! pair {
    () => {
        fn one(x: i64) -> i64 { x + 1 }
        fn two() -> i64 { one(40) }
    };
}
accessor!(get);
pair!();
fn main() {
    println!("{} {}", get(42), two() - 40);
}
