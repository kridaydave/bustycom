// Reading a map out of an array copies the block and would free it twice, so a
// move out of an index is refused: the `owns_a_droppable` guard is what knows a
// `HashMap` owns something, because its only field is a pointer and a layout walk
// calls that inert.
use std::collections::HashMap;

fn main() {
    let a: [HashMap<i64, i64>; 2] = [HashMap::new(), HashMap::new()];
    let m = a[0];
    println!("{}", m.len());
}
