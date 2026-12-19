// kind = "pass"
// stdout = "9 8\n9 8\n"
// exit = 0
//
// The two orders of two `&mut` borrows of one array that rustc accepts, beside the
// order it refuses (`mutable_borrow_of_two_elements.rs`).
//
// * `split`: the first borrow is taken inside a block of its own, so its lifetime
//   ends where the block does.
// * `reused`: both borrows are taken in one block, and the first is **last read**
//   before the second is written. rustc's borrow checker ends that lifetime at its
//   last use, so this is legal and the refusal must not reach it — an answer that
//   counts the block instead of the last read takes this function with it.
//
// The writes are the other half of the pin. The borrow has to be the **element's
// address**: a `&mut arr[0]` that lowered as a borrow of a copy of the element left
// the write landing in the copy, and this program printed `1 8` while the shape
// compiled — #1495 closed that by taking the element's own address. That answer is
// pinned here because the refusal this change adds must not take it back. The vector
// form is beside it (`mutable_borrow_of_a_vector_element.rs`), because its element
// path goes through the container's own word.
// ---
fn split() {
    let mut arr = [1u32, 2, 3];
    {
        let a = &mut arr[0];
        *a = 9;
    }
    let b = &mut arr[1];
    *b = 8;
    println!("{} {}", arr[0], arr[1]);
}

fn reused() {
    let mut arr = [1u32, 2, 3];
    let a = &mut arr[0];
    *a = 9;
    let b = &mut arr[1];
    *b = 8;
    println!("{} {}", arr[0], arr[1]);
}

fn main() {
    split();
    reused();
}
