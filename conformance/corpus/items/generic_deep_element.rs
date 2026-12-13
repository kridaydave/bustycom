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
// `Vec<Vec<T>>` is not written here because this build has no spelling for it at
// all: `Vec`'s element is an `ElemTy`, and a `Vec` is not one, so
// `Vec<Vec<i64>>` is refused at `resolve` ("a vector of `Vec<i64>` (a vector
// element is a number, a bool, a struct or an enum) is not implemented in this
// build") before any substitution runs. `Wrap<Vec<T>>` is the same depth in a shape
// the build can name.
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
