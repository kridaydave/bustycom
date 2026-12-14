// kind = "error"
// code = "E0507"
//
// A user `Deref` whose `Target` owns a buffer, read as a value: `*w` is the `String`
// the `deref` call lends, so a read of it by value copies a header nobody gave away —
// `W`'s glue released the text and the copy released it again (`free(): double free
// detected`, rc 134; under valgrind, `Invalid free()` of a block already freed).
//
// rustc refuses the read with E0507. This row was a *silent wrong program* until
// `is_copy` stopped answering "copy" for every head that is not a struct: the
// question asked here was `is_copy(Ty::String)`, which answered true.
//
// It is its own file because the thing it tests is a drop, and the read is the tail
// of the statement that matters: a neighbouring print would free the same text.
// ---
use std::ops::Deref;

struct W {
    v: String,
}

impl Deref for W {
    type Target = String;

    fn deref(&self) -> &String {
        &self.v
    }
}

fn main() {
    let w = W { v: String::from("derefed") };
    let s = *w;
    println!("{}", s);
}
