// kind = "error"
// code = "E0277"
// rustc_codes = ["E0277"]
//
// The same body with nothing instantiating it. rustc checks every item's body
// whether or not a program calls it, so `dup` refuses here exactly as it does when
// `main` calls it — and this is the half a check at the instantiations can never
// reach: with no instantiation there is no argument to answer the bound from, and
// the question simply never came up.
//
// The neighbour of `generic_body_open_bound_refused`, which has the call.
// ---
fn dup<T>(o: Option<&T>) -> Option<T> {
    o.cloned()
}

fn main() {
    println!("nothing instantiates the generic");
}
