// kind = "pass"
// stdout = "0\n2\n3\n5\n3\n1\n"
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
// literal and a built inner vector (2, then 4); `extend` from another outer
// vector (3); a walk by reference with each row's own length (1); an inner row's
// length read through the outer index (3); and a `Vec<Vec<String>>`, where the
// inner element owns a buffer of its own (1, its row's length).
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
    let mut grid: Vec<Vec<i64>> = Vec::new();
    grid.push(vec![10, 20, 30]);
    println!("{}", grid[0].len());
    let mut text: Vec<Vec<String>> = Vec::new();
    text.push(vec!["a".to_string()]);
    println!("{}", text[0].len());
}
