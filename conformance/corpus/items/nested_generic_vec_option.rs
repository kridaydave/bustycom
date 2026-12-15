// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A container as a container's element: serde_json's `Vec<Option<Value>>` holes in
// an array, and toml's array-of-tables that may hold a `None`. rustc prints the
// length and so does this build — the row is promoted from `refuse`.
//
// It was refused because a vector's element was stored inline and an `Option` was
// not one of the shapes `ElemTy` could carry. An option's payload is held in the
// store's pointee row now, so the element is the option's own layout, tag beside
// payload, and the boundary this file used to draw is not a boundary any more:
// `Option<Vec<T>>` is a payload with an indirection, `Vec<Vec<T>>` is a vector
// element, and `Vec<Option<T>>` is this.
// ---
fn main() {
    let sparse: Vec<Option<i64>> = vec![Some(3), None, Some(7)];
    println!("{}", sparse.len());
}
