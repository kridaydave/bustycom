// kind = "pass"
// stdout = "3 4 4\n"
// exit = 0
//
// `&value as *const Point`: a reference to a **struct** cast to a raw pointer.
// `NonNull::from(&value)` is written exactly this way in the wrapper every crate
// carries (`reference as *const T`), and before this row only a reference to a
// scalar had that cast — a struct's reference was refused as a non-primitive
// cast. The pointee's own type decides only what a read through the pointer
// yields, so the two words are the same one word either way.
//
// The three numbers read the struct back through the reference the pointer
// names, through the pointer itself, and through a field of it.
// ---
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let p = Point { x: 3, y: 4 };
    let raw: *const Point = &p as *const Point;
    let back: &Point = unsafe { &*raw };
    println!("{} {} {}", back.x, back.y, unsafe { (*raw).y });
}
