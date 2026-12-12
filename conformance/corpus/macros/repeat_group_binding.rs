// kind = "pass"
// stdout = "1 1\n"
// exit = 0
//
// a `let` inside a group in a repetition is each iteration's own binding, because
// every iteration writes its own copy of the group. Two iterations, so the
// collision this pins — one shared `x` across iterations — would actually bite;
// with one iteration the case could not test it. `serde`'s `array_impls!` binds
// `fail_idx` inside a nested impl this way.
// ---
macro_rules! implone { ($($n:ident)+) => { $( fn $n() -> i64 { let x = 1; x } )+ } }
implone!(ff gg);
fn main() { println!("{} {}", ff(), gg()); }
