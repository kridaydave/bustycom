// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The same arm with a trailing `_` beside it: the wildcard is permitted on a
// `#[non_exhaustive]` scrutinee and is simply unreachable here, because the `..`
// pattern before it already covers every value. rustc builds it (with a dead-arm
// warning, which decides nothing), so a narrowing that refuses either spelling of this
// program is a false refusal.
// ---
fn main() {
    let c = helper::Config::new();
    let n = match c {
        helper::Config { width, .. } => width,
        _ => 0,
    };
    println!("{}", n);
}
