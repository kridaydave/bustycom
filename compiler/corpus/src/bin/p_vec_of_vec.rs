// A vector whose element is another vector: the inner vector is three words, held
// by its row in the store's pointee table because an element is `Copy` and the type
// it carries is not. The sequence that holds one releases the inner block where it
// gives the element up. This used to refuse (BUSTY002, "a vector of `Vec<i32>`"),
// when `Ty` carried a vector's element without indirection and the build had no
// layout for one; it is supported now, so the case is a program whose output the
// differential test pins against rustc.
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
    rows.clear();
    println!("{}", rows.len());
    let mut i = 0;
    while i < 20000 {
        let mut outer: Vec<Vec<i64>> = Vec::new();
        let mut row: Vec<i64> = Vec::new();
        row.push(i);
        outer.push(row);
        i += 1;
    }
    println!("{}", i);
}
