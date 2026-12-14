// kind = "pass"
// stdout = "false\n"
// exit = 0
//
// `proc_macro::is_available()` is the one member of the crate that answers outside a
// procedural macro, and `false` is its answer: this build compiles crates, it never
// runs an expansion, so the API a macro would use is not available here. proc-macro2
// reads this value before it touches anything else, and takes its own fallback when
// it is false.
// ---
extern crate proc_macro;

fn main() {
    println!("{}", proc_macro::is_available());
}
