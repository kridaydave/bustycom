// Reading a map out of an array copies the block and would free it twice, so a
// move out of an index is refused: the `owns_a_droppable` guard is what knows a
// `HashMap` owns something, because its only field is a pointer and a layout walk
// calls that inert.
//
// rustc refuses the same program with `E0508` ("cannot move out of index of
// `[HashMap<i64, i64>; 2]`"): the two compilers agree on the verdict and not on the
// token, which is why this row carries `BUSTY002` and is not one of the rows
// re-checked against rustc.
use std::collections::HashMap;

fn main() {
    let a: [HashMap<i64, i64>; 2] = [HashMap::new(), HashMap::new()];
    let m = a[0];
    println!("{}", m.len());
}
