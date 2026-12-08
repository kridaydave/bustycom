// kind = "refuse"
// code = "BUSTY002"
// stdout = "out 5\n"
// exit = 0
//
// Moving a boxed field out of a struct is a partial move in rustc: the parent's
// glue must not release that field afterwards. This build copies a field out of a
// place and has no per-field move state, so the read is refused by name instead of
// freed twice.
// ---
struct Holder {
    b: Box<i64>,
}

fn main() {
    let h = Holder { b: Box::new(5) };
    let out = h.b;
    println!("out {}", *out);
}
