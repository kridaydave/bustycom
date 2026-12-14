// kind = "pass"
// stdout = "4\n2\n"
// exit = 0
//
// `t.as_ref()` where nothing at the call names the target: the parameter's own
// `AsRef<str>` bound does. `AsRef` is a conversion rustc ships as a blanket impl,
// so this build has no impl row to find it by — `as_ref_call` is the surface
// that answers it, and it used to read the target only from the expected type.
// At `t.as_ref().len()` there is no expected type, so the call fell through to a
// lookup that could not find a row and refused a program rustc runs.
//
// Both instantiations are here because they settle differently: `&str` is the
// conversion's identity, `String` is the view of its buffer. The two lengths (4
// and 2) are different so a build that answered one instantiation twice could
// not pass. `d3` of the heck blind-spot set is this shape.
// ---
fn first<T: AsRef<str>>(t: T) -> usize {
    t.as_ref().len()
}

fn main() {
    println!("{}", first("abcd"));
    println!("{}", first(String::from("ab")));
}
