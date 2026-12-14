// kind = "pass"
// stdout = "2\n2\ndone\n"
// exit = 0
//
// TLDR: a vector payload of scalars is a buffer with no element glue, and it goes
// back to the allocator once.
//
// The `Vec<String>` row beside this one frees its element buffers and then the
// buffer; this one has nothing to run per element, so the release is the one
// `free` — and it was made twice, once by the arm's copy and once by the option.
// Two `match`es over the same borrow, exit 134 (`free(): double free detected`)
// before the fix and 0 after.
// ---
fn main() {
    let s: Option<Vec<i64>> = Some(vec![7i64, 8i64]);
    match &s {
        Some(v) => println!("{}", v.len()),
        None => println!("none"),
    }
    match &s {
        Some(v) => println!("{}", v.len()),
        None => println!("none"),
    }
    println!("done");
}
