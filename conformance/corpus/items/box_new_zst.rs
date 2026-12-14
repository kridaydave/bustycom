// kind = "pass"
// stdout = "x 8\n"
// exit = 0
//
// `Box::new` of a zero-sized struct compiles without an allocation: the box holds
// an aligned address and the release frees nothing, because nothing was handed out.
// The `8` is `size_of::<Box<Marker>>()`, which is the pointer's width whatever the
// pointee's size is.
// ---
struct Marker;

fn main() {
    let b = Box::new(Marker);
    println!("x {}", std::mem::size_of::<Box<Marker>>());
}
