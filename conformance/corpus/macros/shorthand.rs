// kind = "pass"
// stdout = "5 100 6 4 9 1 2\n"
// exit = 0
//
// a struct-literal shorthand whose name the transcriber binds: the field is
// still `n`, and the value it fills is the transcriber's own binding. The same
// shorthand in a match arm's body, after a block statement and after a `return`
// must be read the same way, and a bare brace that is a block — even when the
// condition in front of it is a metavariable expression — must not be.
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
macro_rules! gave {
    () => {{ let n = 9; return P { n }.n; }};
}
macro_rules! compares {
    ($a:expr, $b:expr) => {{ let n = 1; if $a == $b { n } else { 0 } }};
}
macro_rules! disjoins {
    ($a:expr, $b:expr) => {{ let n = 2; if $a || $b { n } else { 0 } }};
}
fn took() -> i64 { gave!() }
fn main() {
    let n = 100;
    println!(
        "{} {} {} {} {} {} {}",
        short!(), n, arm!(1), after_loop!(), took(), compares!(1, 1), disjoins!(false, true)
    );
}
