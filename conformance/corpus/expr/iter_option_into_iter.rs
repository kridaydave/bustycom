// kind = "pass"
// stdout = "3 0\n"
// exit = 0
//
// `Option::into_iter()`: the payload as a one-item vector, and nothing for a `None`.
// The vector's element is the payload's own type, so an open literal has to settle at
// the vector: `Some(3).into_iter()` used to reach codegen as `Vec<{integer}>` and be
// answered with `BUSTY001` — the code that means the compiler broke — on a program
// rustc runs.
// ---
fn main() {
    let mut hit = 0;
    for x in Some(3).into_iter() {
        hit += x;
    }
    let none: Option<i32> = None;
    let mut miss = 0;
    for x in none.into_iter() {
        miss += x;
    }
    println!("{} {}", hit, miss);
}
