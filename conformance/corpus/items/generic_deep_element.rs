// kind = "pass"
// stdout = "1\n1\n0\n"
// exit = 0
//
// A parameter nested two containers deep, so the walk is proven recursive rather
// than one level of element substitution. `Vec<Wrap<Vec<T>>>`'s element is the
// instantiation `Wrap<Vec<T>>`, whose own argument is another `Vec`, and
// `Option<Wrap<Vec<T>>>`'s payload is the same instantiation: the element slot is
// rebuilt through `subst_element`, which substitutes by `subst_ty`, so the
// recursion reaches `T` inside the inner vector instead of stopping at the first
// instantiation it meets.
//
// A `Vec<Vec<i64>>` is carried as an element today — the declaration, `push`,
// `len`, `grid[0].len()` and `for row in &grid` all work — but its nested element
// is not read back through a reference: indexing a `&Vec` row (`row[0]`, where
// `row` borrows `grid[0]`) is refused ("indexing `&{vec}`: only an array, a slice
// and a vector have an index"), and `Vec<Option<T>>` is still refused at the
// declaration, which `nested_generic_vec_option.rs` pins. `Wrap<Vec<T>>` is the
// same depth in a shape this build names on both sides.
// ---
struct Wrap<T> { v: T }

fn outer_len<T>(rows: Vec<Wrap<Vec<T>>>) -> usize { rows.len() }

fn maybe_len<T>(o: Option<Wrap<Vec<T>>>) -> usize {
    match o {
        Some(w) => w.v.len(),
        None => 0,
    }
}

fn main() {
    let mut inner: Vec<i64> = Vec::new();
    inner.push(4i64);
    inner.push(5i64);
    let mut rows: Vec<Wrap<Vec<i64>>> = Vec::new();
    rows.push(Wrap { v: inner });
    println!("{}", outer_len(rows));
    let mut b: Vec<i64> = Vec::new();
    b.push(9i64);
    println!("{}", maybe_len(Some(Wrap { v: b })));
    let none: Option<Wrap<Vec<i64>>> = None;
    println!("{}", maybe_len(none));
}
