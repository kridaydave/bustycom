// kind = "error"
// code = "E0220"
//
// The shorthand walk refuses a hop no trait binds: `V::Nope` is not an associated
// type of a `V: Vector`, and rustc reports it at the hop rather than as a module
// named `V` that does not exist.
// ---
trait Vector: Copy {
    type Mask;
}

impl Vector for u8 {
    type Mask = u8;
}

fn first<V: Vector>(_v: V) -> u8 {
    let mask = V::Nope::MAX;
    mask
}

fn main() {
    println!("{}", first(1u8));
}
