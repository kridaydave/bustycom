// kind = "error"
// code = "E0574"
//
// A struct literal whose path names a module: the same `E0574`, "found module".
// ---
mod shapes {
    pub struct P {
        pub x: i32,
    }
}

fn main() {
    let p = shapes { x: 1 };
    println!("{}", p.x);
}
