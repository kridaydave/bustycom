// kind = "error"
// code = "E0277"
// rustc_codes = ["E0277"]
//
// A generic body that needs a bound its signature does not declare. `cloned` over
// an `Option<&T>` is rustc's `self.map(|x| x.clone())`, so its requirement is
// `T: Clone`; `dup` writes no such bound and rustc refuses the **declaration**
// with `E0277` — one error, at the call inside the body, whether or not anything
// instantiates `dup`.
//
// This is the program the build used to compile and run: the body was checked at
// its instantiations and never with its parameter open, and at `u64` every bound
// the body needed was answered by the argument, so the declaration's own promise
// was never asked. The check is the one that asks it.
// ---
fn dup<T>(o: Option<&T>) -> Option<T> {
    o.cloned()
}

fn main() {
    let v = 7u64;
    println!("{}", dup::<u64>(Some(&v)).is_some());
}
