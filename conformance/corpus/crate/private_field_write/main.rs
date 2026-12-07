// kind = "error"
// code = "E0616"
//
// Writing a private field from another module is `E0616`, the same rule as reading
// one: the place has to be reachable before it can be assigned.
// ---
mod a;

fn main() {
    let mut p = a::make();
    p.y = 3;
    println!("{}", p.x);
}
