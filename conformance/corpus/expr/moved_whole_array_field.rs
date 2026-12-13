// kind = "pass"
// stdout = "3 4 9\n"
// exit = 0
//
// A whole array field moved out of its struct: `[Bag; 2]` where `Bag` holds a
// `Vec<u8>`. An array of `Vec` is a resolve-time limit in this build (an array
// element is a number, a bool, a struct or an enum), so the container-shape row the
// array needs is an array of a struct that *holds* a droppable.
//
// The array owns what its elements own, so the read is a partial move and the field
// is cut from the place it came from. Without the cut the parent's glue ran over
// both elements as well as the moved array, which frees each element's buffer twice.
// The two borrows below read the buffers back through the moved array, so the case
// proves the array is the one owner: the lengths are 3 and 4 and the parent's tail
// is intact.
// ---
struct Bag {
    v: Vec<u8>,
}

struct A {
    bags: [Bag; 2],
    tail: i64,
}

fn main() {
    let a = A {
        bags: [Bag { v: vec![1u8; 3] }, Bag { v: vec![2u8; 4] }],
        tail: 9,
    };
    let xs = a.bags;
    let r0 = &xs[0];
    let r1 = &xs[1];
    println!("{} {} {}", r0.v.len(), r1.v.len(), a.tail);
}
