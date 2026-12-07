// kind = "error"
// code = "E0433"
//
// A type whose path starts with `::`: it names an external crate, so it is not this
// crate's own `shapes`, and rustc refuses to resolve it. The type position is its
// own parse site, so it gets its own row.
// ---
mod shapes {
    pub struct P {
        pub x: i32,
    }
}

fn widen(p: ::shapes::P) -> i32 {
    p.x
}

fn main() {
    println!("{}", widen(shapes::P { x: 1 }));
}
