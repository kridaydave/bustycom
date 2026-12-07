// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A variant's fields are public by construction: rustc forbids visibility on them,
// so constructing `Color::Rgb(4)` in another module is legal, and matching on it
// here reads the payload back. A struct's private field is not the same thing.
// ---
mod shapes {
    pub enum Color {
        Rgb(i32),
        Empty,
    }

    pub fn shade() -> Color {
        Color::Empty
    }
}

fn widen(color: shapes::Color) -> i32 {
    match color {
        shapes::Color::Rgb(value) => value,
        shapes::Color::Empty => 0,
    }
}

fn main() {
    println!("{}", widen(shapes::Color::Rgb(4)));
}
