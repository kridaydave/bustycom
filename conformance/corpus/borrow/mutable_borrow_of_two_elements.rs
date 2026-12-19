// kind = "error"
// code = "E0499"
//
// Two `&mut` of one array, both live. rustc's borrow checker does not prove two
// indices disjoint — `[i]` is a value, and the checker reasons about places, not
// about what an index expression happens to hold — so `&mut arr[0]` and `&mut arr[1]`
// are two mutable borrows of one place and the second is `E0499`.
//
// This build accepted it and printed `9 8`: the first borrow's binding was still read
// after the second was taken, which is the moment rustc names. The sibling label on
// this row is the order that *is* legal: two mutable borrows whose lifetimes do not
// meet (`mutable_borrow_of_sequential_elements.rs`), and the disjoint-field case
// (`disjoint_fields_one_expression.rs`), which must stay a program.
// ---
fn main() {
    let mut arr = [1u32, 2, 3];
    let a = &mut arr[0];
    let b = &mut arr[1];
    *a = 9;
    *b = 8;
    println!("{} {}", arr[0], arr[1]);
}
