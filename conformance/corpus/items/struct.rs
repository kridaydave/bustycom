// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// #62's proc-macro host is what a `struct` needs, and this build compiles the item
// now: the refusal this case recorded became a pass, so the case asks for the bytes
// both compilers write instead of the code busty used to refuse with.
// ---
struct S;
fn main() { println!("x"); }
