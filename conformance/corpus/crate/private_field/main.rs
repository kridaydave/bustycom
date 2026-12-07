// kind = "error"
// code = "E0616"
//
// Reading a field with no `pub` from another module: `E0616`, the field-level half of
// privacy, which needs the module an access was written in.
// ---
mod a;

fn main() {
    let p = a::make();
    println!("{}", p.y);
}
