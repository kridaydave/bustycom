// kind = "refuse"
// stdout = "3\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a vector of `Option<i64>`"
// ---
// A container as a container's element: serde_json's `Vec<Option<Value>>` holes in
// an array, and toml's array-of-tables that may hold a `None`. rustc prints the
// length; this build stops at the declaration, because a vector's element is stored
// inline and an `Option` is not one of the shapes `ElemTy` can carry.
//
// The boundary is the direction, not the depth: `Option<Vec<T>>` is a payload with
// an indirection and passes (`nested_generic_option.rs`), and `Vec<Vec<T>>`, whose
// element is a vector, is carried as its own shape.
fn main() {
    let sparse: Vec<Option<i64>> = vec![Some(3), None, Some(7)];
    println!("{}", sparse.len());
}
