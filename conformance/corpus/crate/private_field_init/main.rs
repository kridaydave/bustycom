// kind = "error"
// code = "E0451"
//
// Initialising a private field from another module is rustc's `E0451` — writing one,
// where reading one is `E0616`.
// ---
mod a;

fn main() {
    let p = a::P { x: 1, y: 2 };
    println!("{}", p.x);
}
