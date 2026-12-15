// kind = "pass"
// stdout = "hi yo hi yo\nowned 2\nhi\n"
// exit = 0
//
// `Cow::clone` copies the variant it was given: the borrowed half keeps its
// reference, the owned half copies its buffer, so the clone is still the variant it
// came from and outlives the binding it was cloned from. The owned `d` is matched
// after the clone, which reads the copied buffer rather than the original's.
// ---
use std::borrow::Cow;

fn main() {
    let a: Cow<str> = Cow::Borrowed("hi");
    let b: Cow<str> = Cow::Owned(String::from("yo"));
    let c = a.clone();
    let d = b.clone();
    println!("{} {} {} {}", a, b, c, d);
    match d {
        Cow::Borrowed(s) => println!("borrowed {}", s),
        Cow::Owned(s) => println!("owned {}", s.len()),
    }
    println!("{}", c.as_ref());
}
