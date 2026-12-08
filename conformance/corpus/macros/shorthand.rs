// kind = "pass"
// stdout = "5 100 6 4\n"
// exit = 0
//
// a struct-literal shorthand whose name the transcriber binds: the field is
// still `n`, and the value it fills is the transcriber's own binding. The same
// shorthand in a match arm's body and after a block statement must be read the
// same way, and a bare brace that is a block must not be read as a field list.
// ---
struct P { n: i64 }
macro_rules! short {
    () => {{ let n = 5; let p = P { n }; p.n }};
}
macro_rules! arm {
    ($v:expr) => {{ let n = 6; match $v { 1 => P { n }, _ => P { n: 0 } }.n }};
}
macro_rules! after_loop {
    () => {{ let n = 4; loop { break; } P { n }.n }};
}
fn main() {
    let n = 100;
    println!("{} {} {} {}", short!(), n, arm!(1), after_loop!());
}
