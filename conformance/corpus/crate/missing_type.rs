// kind = "error"
// code = "E0425"
//
// A parameter whose type names nothing. rustc 1.96 reports a missing type
// under `E0425`, the code a missing value gets, not `E0412` — probed rather
// than assumed, and the same at a field, a return type and a qualified path.
// ---
mod shapes {
    pub struct P {
        pub x: i32,
    }
}

fn widen(p: shapes::Nope) -> i32 {
    p.x
}

fn main() {
    println!("{}", widen(shapes::P { x: 1 }));
}
