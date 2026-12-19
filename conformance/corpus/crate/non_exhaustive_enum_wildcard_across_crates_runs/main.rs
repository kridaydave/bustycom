// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// The mirror of the two `E0004` cases: a dependent that matches **every** variant the
// image carries *and* writes the wildcard compiles, and the wildcard is never reached
// by the value this program builds. Narrowing the exhaustiveness check must not turn
// this into a refusal — a `match` that already writes `_` is the shape rustc asks a
// dependent for.
// ---
fn main() {
    let s = helper::Shape::Circle;
    let n = match s {
        helper::Shape::Circle => 1,
        helper::Shape::Square => 2,
        _ => 0,
    };
    println!("{}", n);
}
