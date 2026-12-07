// kind = "error"
// code = "E0574"
//
// A struct literal whose path names a function: rustc says what it found
// (`E0574`), not that the name does not exist — and the name does exist, in the
// value namespace, which is why `E0422` would be the wrong answer.
// ---
mod shapes {
    pub struct P {
        pub x: i32,
    }

    pub fn f() -> i32 {
        1
    }
}

fn main() {
    let p = shapes::f { x: 1 };
    println!("{}", p.x);
}
