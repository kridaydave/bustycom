// kind = "error"
// code = "E0573"
//
// `core::u32` is a module and names no type: `let x: core::u32 = 5;` is rustc's
// "expected type, found module". The type is spelled `u32` or `core::primitive::u32`,
// and building the module must not make the path a type.
// ---
fn main() {
    let x: core::u32 = 5;
    println!("{}", x);
}
