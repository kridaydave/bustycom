// kind = "pass"
// stdout = "5\n0\n"
// exit = 0
// ---
// An alias behind a reference is the same type behind it: `&S` is `&String`, so a
// parameter written `&S` takes the string's own methods and `&S::from(..)` builds
// the string first and borrows it. The reference arm reads the qualifier before
// any deref is involved, which is why the alias has to be followed there too.
type S = String;

fn len_of(s: &S) -> usize {
    s.len()
}

fn main() {
    let s: &S = &S::from("hello");
    println!("{}", len_of(s));
    let empty: &S = &S::new();
    println!("{}", len_of(empty));
}
