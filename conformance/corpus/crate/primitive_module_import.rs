// kind = "pass"
// stdout = "65535\n"
// exit = 0
//
// `use core::u16;` names the module, not the type: the type `u16` is spelled without
// a path and wins the name in a value path, which is rustc's rule as well. The
// import itself has to resolve, because a module that cannot be imported is a module
// a crate cannot reach by either spelling.
// ---
use core::u16;

fn main() {
    let max: u16 = u16::MAX;
    println!("{}", max);
}
