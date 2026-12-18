// kind = "pass"
// stdout = "7 0\n1\n"
// exit = 0
//
// A destructor crosses as a `trait-impl` row for `core::ops::Drop` plus the
// `trait-method` row that names its symbol: there is no `needs_drop` bit and there
// is not going to be one, because the body lives in the dependency's object and
// the row is where its symbol is. This case is what says whether the row is
// enough — the first line reads the counter before the value's scope ends, the
// second after it, and `Gauge` owns nothing but a `u8`, so the dependency's `drop`
// is the only thing that can move the number.
// ---
fn main() {
    {
        let gauge = helper::Gauge(7);
        println!("{} {}", gauge.reading(), helper::released());
    }
    println!("{}", helper::released());
}
