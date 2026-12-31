// kind = "pass"
// stdout = "helper::My\n"
// exit = 0
//
// A generic function with no value parameters carries: its body crosses as a
// template and the dependent instantiates it at the written type.
// ---
fn main() {
    let name = helper::name_of::<helper::My>();
    println!("{}", name);
}
