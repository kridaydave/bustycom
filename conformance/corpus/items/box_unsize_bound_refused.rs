// kind = "error"
// code = "E0277"
//
// A `Box<dyn Trait>` is the one unsizing this build already answered, through the
// table a concrete type's `impl` fills. A source that implements nothing has no
// table to fill it with, and rustc refuses with `E0277` — the same code here — so
// the array's new arm is not a door around this one.
//
// The file is beside `items/box_unsize_array.rs` because the two are the same
// question at the two pointers: an array into a boxed slice is a length the type
// fixes, and a concrete value into an object is a table the trait's `impl` fixes.
// Neither may stand in for the other.
// ---
trait Show {
    fn show(&self) -> u8;
}

struct Loud {
    level: u8,
}

fn main() {
    let d: Box<dyn Show> = Box::new(Loud { level: 1 });
    println!("{}", d.show());
}
