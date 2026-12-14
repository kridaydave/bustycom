// `dyn Trait + Send`: an object whose bound list names an auto trait beside its
// own. No vtable entry answers `Send`, and every type this build names holds it,
// so the object is one trait's table either way — but the marker is part of the
// object's *type*, which is what keeps `Box<dyn Error + Send>` and
// `Box<dyn Error + Send + Sync>` two types for coherence and for a `TypeId`.
// Only an auto trait may stand in that position: `dyn A + B` is E0225, as in
// rustc.
trait Shape {
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Shape for Square {
    fn area(&self) -> i64 {
        self.side * self.side
    }
}

fn main() {
    let a = Square { side: 2 };
    let object: &(dyn Shape + Send) = &a;
    println!("{}", object.area());
}
