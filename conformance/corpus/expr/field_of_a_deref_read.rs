// kind = "pass"
// stdout = "3 two\n5 three\n"
// exit = 0
//
// The second level of a chained field access through a user `Deref`:
// `held.mid.leaf.n`. `held.mid` is reached by the wrapper's `Deref` and is a
// *value* this build produced — the `deref` call hands back a reference and the
// field is read out of that — so the field under it is read off the value, the
// way `P { x: … }.x` is read off a temporary. anyhow writes the shape twice in
// one expression: `outer.inner.ptr` where `outer: ManuallyDrop<Error>`
// (`src/error.rs:609`).
//
// A wrapper whose `Target` owns text is the case that catches a value-sized
// step: the second read must not copy the target, then free it again with the
// wrapper. `counted` returns a `Copy` number for that reason — the chain here is
// only read, never moved out of.
// ---
use std::mem::ManuallyDrop;

struct Leaf {
    n: i64,
}

struct Mid {
    leaf: Leaf,
    name: &'static str,
}

struct Root {
    mid: Mid,
}

fn main() {
    let held = ManuallyDrop::new(Root { mid: Mid { leaf: Leaf { n: 3 }, name: "two" } });
    println!("{} {}", held.mid.leaf.n, held.mid.name);
    let boxed = Box::new(Root { mid: Mid { leaf: Leaf { n: 5 }, name: "three" } });
    println!("{} {}", boxed.mid.leaf.n, boxed.mid.name);
}
