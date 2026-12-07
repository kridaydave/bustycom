// kind = "error"
// code = "E0422"
//
// A struct literal whose path names a module and a name that module does not
// declare: `E0422`, not the `E0425` the same path gets in expression position
// — a struct literal's path is read as a type, and rustc's "cannot find
// struct, variant or union type" is its own code.
// ---
mod shapes {
    pub struct P {
        pub x: i32,
    }
}

fn main() {
    let p = shapes::Missing { x: 1 };
    println!("{}", p.x);
}
