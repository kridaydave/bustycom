// kind = "error"
// code = "E0433"
//
// A struct literal whose path starts with `::` names an external crate, not this
// crate's own `shapes`: the same refusal a call with a leading `::` gets.
// ---
mod shapes {
    pub struct P {
        pub x: i32,
    }
}

fn main() {
    let p = ::shapes::P { x: 1 };
    println!("{}", p.x);
}
