// kind = "pass"
// stdout = "9 8\n"
// exit = 0
//
// The legal neighbour of `mutable_borrow_of_two_elements.rs`: two `&mut` of one
// array whose lifetimes do not meet. The first is taken inside a block of its own,
// so its borrow ends where the block does, and the second is taken afterwards —
// rustc accepts it and the writes land.
//
// Both halves are load-bearing here. The refusal must not widen to this order, and
// the borrow has to be the **element's address**: a `&mut arr[0]` lowered as a borrow
// of a copy of the element left `*a = 9` writing into the copy, and this program
// printed `1 8` while the shape compiled. The vector form is beside it
// (`mutable_borrow_of_a_vector_element.rs`), because its element path goes through
// the container's own word.
// ---
fn main() {
    let mut arr = [1u32, 2, 3];
    {
        let a = &mut arr[0];
        *a = 9;
    }
    let b = &mut arr[1];
    *b = 8;
    println!("{} {}", arr[0], arr[1]);
}
