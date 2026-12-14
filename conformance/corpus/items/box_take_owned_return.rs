// kind = "pass"
// stdout = "drained\n"
// exit = 0
//
// The owning dereference of a box in return position, at a *concrete* pointee:
// `fn drain(b: Box<String>) -> String { *b }`. No generics are involved, and it was
// a silent wrong program on master — the text was freed by the box's glue, printed
// from the freed buffer and freed again (`free(): double free detected`). The cause
// is one predicate: the deref-of-box decision asked `is_copy_ty`, which answers
// "copy" for `String` and `Vec`, so the header was copied out while the box still
// dropped the pointee.
//
// It is its own file because the thing it tests is a drop. Binding the read to a
// local first passed even then, so the row would be worthless if a neighbouring
// statement supplied the same free — the tail expression is the position that was
// wrong, and it is the only statement here.
// ---
fn drain(b: Box<String>) -> String {
    *b
}

fn main() {
    println!("{}", drain(Box::new(String::from("drained"))));
}
