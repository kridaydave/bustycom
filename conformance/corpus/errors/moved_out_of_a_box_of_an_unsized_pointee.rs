// kind = "error"
// code = "E0308"
//
// ---
// Only a `Sized` pointee can leave a box: `*b` on a `Box<str>` is a `str`, which
// has no value to move, so rustc answers E0308 expecting the box back and the
// chain that moves a `Box<String>`'s contents (`expr/moved_out_of_a_box_field.rs`)
// must not answer this one. A rule keyed on "the star of a box" without the
// pointee's size would compile it and then read three words as two.
struct S {
    boxed: Box<str>,
}

fn taked(s: S) -> Box<str> {
    *s.boxed
}

fn main() {
    println!("{}", taked(S { boxed: Box::from("hi") }));
}
