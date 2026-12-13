// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
//
// A reference to a vector whose element is the callee's parameter: `fn take<T>(v:
// &Vec<T>)` called as `take(&v)` with a `Vec<u8>`. rustc settles `T = u8` from the
// vector's own element; this build compared the argument against an expectation still
// holding the open parameter, found `&Vec<u8>` against `&Vec<{generic}>`, and reported
// a type the program never wrote.
//
// Two references now unify through their pointees, so the element position is where the
// open argument meets the one the program wrote. The reference keeps its own type, so
// `len()` reads the vector's length word rather than a view built for a slice.
fn take<T>(v: &Vec<T>) -> usize {
    v.len()
}

fn main() {
    let v = vec![1u8, 2u8];
    println!("{}", take(&v));
}
