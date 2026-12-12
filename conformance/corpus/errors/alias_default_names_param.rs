// kind = "refuse"
// stdout = "1 2\n"
// exit = 0
// code = "BUSTY002"
// ---
//
// A default that names an earlier parameter of the same alias (`U = T`). rustc
// accepts it and substitutes the argument the use wrote for `T`; this build
// refuses it by name, because the default is substituted at a use site that has
// no parameter scope of its own, and filling it would need one substitution
// composed inside another.
type Pair<T, U = T> = (T, U);
fn main() {
    let p: Pair<i64> = (1, 2);
    println!("{} {}", p.0, p.1);
}
