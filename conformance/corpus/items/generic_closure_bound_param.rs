// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// The shape a `Fn(..)` bound's parameter is checked through: the closure is the
// argument, its signature comes from the bound, and the return is settled by the
// instantiation. Pinned beside the four container shapes because it is the shape a
// future arm of the same walk must not disturb.
// ---
fn apply<F: Fn(i64) -> i64>(f: F, x: i64) -> i64 {
    f(x)
}

fn main() {
    println!("{}", apply(|x| x * 3, 2));
}
