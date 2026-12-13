// kind = "pass"
// stdout = "2\n1\n0\n"
// exit = 0
//
// A parameter nested two containers deep, so the walk is proven recursive rather
// than one level of element substitution: `Rows<Vec<T>>`'s argument is a `Vec<T>`
// whose own element is the parameter, and `Option<Rows<Vec<T>>>` carries the same
// instantiation inside a payload. The element slot is rebuilt through
// `subst_element`, which substitutes by `subst_ty`, so the recursion reaches `T`
// inside the inner vector instead of stopping at the first instantiation it meets.
//
// `Vec<Vec<T>>` is not written here because this build has no spelling for it at
// all: `Vec`'s element is an `ElemTy`, and a `Vec` is not one, so `Vec<Vec<i64>>`
// is refused at `resolve` ("a vector of `Vec<i64>` (a vector element is a number,
// a bool, a struct or an enum) is not implemented in this build") before any
// substitution runs. `Rows<Vec<T>>` is the same depth in a shape the build names.
// ---
struct Rows<T> { v: T }

fn outer_len<T>(r: Rows<Vec<T>>) -> usize { r.v.len() }

fn maybe_len<T>(o: Option<Rows<Vec<T>>>) -> usize {
    match o {
        Some(r) => r.v.len(),
        None => 0,
    }
}

fn main() {
    let mut inner: Vec<i64> = Vec::new();
    inner.push(4i64);
    inner.push(5i64);
    println!("{}", outer_len(Rows { v: inner }));
    let mut b: Vec<i64> = Vec::new();
    b.push(9i64);
    println!("{}", maybe_len(Some(Rows { v: b })));
    let none: Option<Rows<Vec<i64>>> = None;
    println!("{}", maybe_len(none));
}
