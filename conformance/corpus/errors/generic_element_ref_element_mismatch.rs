// kind = "error"
// code = "E0308"
// ---
//
// The guard on the rule above: unifying two references through their pointees settles
// an open argument, and it must not settle two elements the program wrote. `Vec<u8>`
// where the callee declared `&Vec<i32>` is still an error, and rustc's own code for it
// is what this build has to emit — a rule that unified anything would pass this program
// and print `2`.
fn take(v: &Vec<i32>) -> usize {
    v.len()
}

fn main() {
    let v = vec![1u8, 2u8];
    println!("{}", take(&v));
}
