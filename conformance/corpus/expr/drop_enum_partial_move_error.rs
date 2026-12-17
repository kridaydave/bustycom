// kind = "error"
// code = "E0509"
//
// A pattern binding moves the payload out of the enum it matched, which leaves a
// `Drop` type with a hole in it: the destructor runs on a value it cannot know is
// partial. rustc refuses with E0509 and this build must too — the alternative is a
// drop that releases a buffer a binding already owns.
//
// The refusal is about the move and not about the enum: `E::A(ref s)` borrows the
// payload and compiles, `E::A(n)` over a payload that copies moves nothing, and an
// enum with no `Drop` impl hands its payload away freely
// (`expr/enum_partial_move_drop_payload.rs`).
// ---
enum E {
    A(String),
    B,
}

impl Drop for E {
    fn drop(&mut self) {
        println!("drop");
    }
}

fn main() {
    let e = E::A(String::from("xy"));
    match e {
        E::A(s) => println!("{}", s),
        E::B => println!("b"),
    }
}
