// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
//
// An element read by copy out of a borrowed `Vec<T>`, where the parameter promises
// `Copy`. rustc accepts and runs this — the `stdout` and `exit` lines above are
// what it does — and this build refused it by name (`BUSTY002`, "reading an element
// whose type is the body's own parameter") because `subst_ty` left the element of a
// reference to a container open, so the instance body held a `Ty::Param` nothing
// resolved and there was no codegen path for an element read out of a slot whose own
// type was a binder.
//
// The element settles with the instantiation now (`subst_ty`'s `RefTo` arm), so the
// slot's type is the `u8` the call named and the copy is the one the concrete
// `Vec<u8>` already made. The refusal it grew out of is promoted here rather than
// deleted: the read it pinned is still the read, and the `E0507` that read owes a
// non-`Copy` element is `errors/index_move_out_of_open_element`'s question.
fn first<T: Copy>(v: &Vec<T>) -> T {
    v[0]
}

fn main() {
    let v = vec![7u8, 8u8];
    println!("{}", first(&v));
}
