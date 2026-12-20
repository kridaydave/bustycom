// kind = "error"
// code = "E0507"
//
// ---
// A box reached through a borrow is the borrower's: `*s.boxed` where `s` is a
// `&mut` parameter moves nothing, because the move would deallocate storage the
// caller still owns. rustc answers E0507 on the topped place; the same program
// written over an owned binding (`expr/moved_out_of_a_box_field.rs`) builds and
// prints, so the two halves pin the rule's boundary rather than its wording.
//
// The `&mut self` receiver is the shape csv's `into_kind` would have been if it
// had taken the error by reference — it does not, and that is why the owned
// spelling of this family is the one the corpus runs.
struct S {
    boxed: Box<String>,
}

fn taked(s: &mut S) -> String {
    *s.boxed
}

fn main() {
    println!("{}", taked(&mut S { boxed: Box::new(String::from("hi")) }));
}
