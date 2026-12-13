// Reading a map out of an array copies the block and would free it twice, so a
// move out of an index is refused. `HashMap` is the shape that made the question
// worth asking carefully: its only field is a pointer, so a layout walk calls it
// inert while the glue over it still releases the table.
//
// rustc refuses the same program with `E0508` ("cannot move out of type
// `[HashMap<i64, i64>; 2]`, a non-copy array") and this compiler answers with the
// same code and the same sentence up to the type's generic arguments, which no
// diagnostic in this build prints yet: the element-type predicate that decides the
// refusal is the one recursive `owns_a_read_value`, so a `HashMap` — an aggregate
// whose fields own nothing the layout can see — is refused for the reason a `Vec`
// element is, by the same arm.
use std::collections::HashMap;

fn main() {
    let a: [HashMap<i64, i64>; 2] = [HashMap::new(), HashMap::new()];
    let m = a[0];
    println!("{}", m.len());
}
