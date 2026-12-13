// kind = "pass"
// stdout = "3\n2\n"
// exit = 0
//
// An inner row's length read through the outer index, and nothing else. This file
// holds exactly one index operation — `rows[0].len()` — so it links only if
// `Rvalue::ElementLen` is in **both** panic-helper scans: with it in only one, the
// module needs `busty_panic_index` and the link fails with an undefined reference.
// `vec/vec_of_vec.rs` proves the same rows beside a `for` loop over the outer vector,
// which supplies the index panic on its own, so a row there cannot fail alone. The
// second row is the same read on a `Vec<Vec<String>>`, where the inner element owns a
// buffer of its own.
// ---
fn main() {
    let mut rows: Vec<Vec<i64>> = Vec::new();
    rows.push(vec![1, 2, 3]);
    println!("{}", rows[0].len());
    let mut text: Vec<Vec<String>> = Vec::new();
    text.push(vec!["a".to_string(), "bc".to_string()]);
    println!("{}", text[0].len());
}
