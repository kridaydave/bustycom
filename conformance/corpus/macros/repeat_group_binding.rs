// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// a `let` inside a group in a repetition is each iteration's own binding, because
// every iteration writes its own copy of the group. `serde`'s `array_impls!` binds
// `fail_idx` inside a nested impl this way.
// ---
macro_rules! implone { ($($n:ident)+) => { $( fn $n() -> i64 { let x = 1; x } )+ } }
implone!(ff);
fn main() { println!("{}", ff()); }
