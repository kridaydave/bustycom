// kind = "pass"
// stdout = "0\n2\n3\n5\n0\n"
// exit = 0
//
// A vector whose element is another vector. The element is three words — the
// inner vector's buffer, its live length and its capacity — held by its row in
// the store's pointee table, because an element is `Copy` and the type it carries
// is not: `ElemTy::Vec` is that row. The sequence that holds one releases the
// inner block where it gives the element up, which is what makes a list of lists a
// list of allocations rather than a list of leaked headers.
//
// What the program pins, line by line: an empty outer vector (0); pushing a
// literal and a built inner vector (2); `extend` from another outer vector (3); a
// walk by reference with each row's own length (5); and `clear`, which releases
// every inner block and leaves the outer vector empty (0).
//
// The inner row's length read through the outer index is **not** here: this file's
// `for` loop supplies the index panic on its own, so a `rows[0].len()` row beside it
// would pass whether or not `Rvalue::ElementLen` were in the panic-helper scans.
// `vec/vec_of_vec_len_only.rs` is that row with no other index operation in the file.
// ---
fn main() {
    let mut rows: Vec<Vec<i64>> = Vec::new();
    println!("{}", rows.len());
    rows.push(vec![1, 2, 3]);
    let mut inner: Vec<i64> = Vec::new();
    inner.push(4);
    rows.push(inner);
    println!("{}", rows.len());
    let mut more: Vec<Vec<i64>> = Vec::new();
    more.push(vec![9]);
    rows.extend(more);
    println!("{}", rows.len());
    let mut total = 0;
    for row in &rows {
        total = total + row.len() as i64;
    }
    println!("{}", total);
    rows.clear();
    println!("{}", rows.len());
}
