// kind = "error"
// code = "E0433"
//
// A pattern whose path starts with `::`: the pattern position is its own parse site
// and answers the same way a type, an expression and a call do.
// ---
mod shapes {
    pub enum C {
        Rgb(i32),
    }
}

fn main() {
    let c = shapes::C::Rgb(1);
    println!("{}", match c { ::shapes::C::Rgb(value) => value });
}
