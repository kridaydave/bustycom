// kind = "error"
// code = "E0308"
//
// The answer a `Vec<&String>::pop` must keep: `Option<&String>`, the element
// itself, and never an `Option<String>` that copies the string out of a vector
// that still borrows it. rustc refuses the annotation with `E0308`, and this build
// must refuse it with the same code and the same shape of sentence — the whole
// point of the sibling case is that the answer *is* a reference, and a build that
// answered an owning option would print the string here while the vector's drop
// freed the same bytes a second time.
// ---
fn main() {
    let a = String::from("hi");
    let mut v: Vec<&String> = Vec::new();
    v.push(&a);
    let got: Option<String> = v.pop();
    match got {
        Some(s) => println!("{}", s),
        None => println!("none"),
    }
}
