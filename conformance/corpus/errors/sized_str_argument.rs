// kind = "error"
// code = "E0277"
// ---
// The other half of `T = str`: a parameter that did not write `?Sized` promises a
// size, and `str` has none. rustc refuses the call with E0277 ("the size for
// values of type `str` cannot be known at compilation time") and so does this
// build. Until `str` was a type of its own the call compiled and printed `7`,
// which is a program rustc rejects.
fn need<T>(x: &T) -> usize {
    let _ = x;
    7
}

fn main() {
    println!("{}", need("lit"));
}
