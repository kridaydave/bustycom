// kind = "refuse"
// code = "BUSTY002"
// stdout = "ab\n"
// exit = 0
//
// `&mut String` where a `&mut str` is wanted. rustc accepts the call by the same
// deref coercion the `&String`/`&str` pair uses, and a `&mut String` value now
// exists here, but its `DerefMut` target is a `&mut str`, which this build has no
// type for: `&str` is `Ty::Str`, a reference spelled as itself, so there is no
// `&mut` twin of it. Refused by name at the parameter rather than answered as a
// `&mut String`.
// ---
fn take(x: &mut str) {
    let _ = x;
}

fn main() {
    let mut s = String::from("ab");
    take(&mut s);
    println!("{}", s);
}
