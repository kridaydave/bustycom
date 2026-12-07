// kind = "error"
// code = "E0531"
//
// A pattern naming a constant of a module that has none: rustc's "cannot find unit
// struct, unit variant or constant", which is its own code and not a type mismatch.
// ---
mod m {
    pub fn f() {
    }
}

fn main() {
    println!("{}", match 1 {
        m::A => 1,
        _ => 2,
    });
}
