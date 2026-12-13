// kind = "pass"
// stdout = "1\n1\n1\n"
// exit = 0
//
// The address decision, read rather than asserted: a static has one address for
// the process, so two bodies reading it compare equal, and equal literals are one
// global, so the static and a bare `b"shared"` written elsewhere land on the same
// bytes. rustc prints the same three answers.
// ---
static SHARED: &[u8] = b"shared";

fn from_static() -> usize {
    SHARED.as_ptr() as usize
}

fn from_static_again() -> usize {
    SHARED.as_ptr() as usize
}

fn from_literal() -> usize {
    b"shared".as_ptr() as usize
}

fn from_literal_again() -> usize {
    b"shared".as_ptr() as usize
}

fn main() {
    println!("{}", (from_static() == from_static_again()) as i32);
    println!("{}", (from_literal() == from_literal_again()) as i32);
    println!("{}", (from_static() == from_literal()) as i32);
}
