// kind = "error"
// code = "E0284"
//
// `str::parse` answers whichever integer the place it goes to needs, and here no
// place names one. rustc refuses this as E0284 because `FromStr`'s parameter has
// no fallback; a compiler that fell back to `i32` would build a program rustc
// rejects, which is the one failure this corpus treats as a correctness bug.
// ---
fn main() {
    let n = "12".parse().unwrap();
    println!("{}", n);
}
