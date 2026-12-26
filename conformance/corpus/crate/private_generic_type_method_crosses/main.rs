// kind = "pass"
// stdout = "100\n"
// exit = 0
//
// A generic body the dependency carries dispatches on a **private generic type**
// it has already instantiated (`private::Held<u64>`). The template and its
// instantiation are two defs spelling one braced path, so the image used to publish
// two struct records under that path; the dependent attached the method rows to one
// def and resolved the call against the other, and the instantiation stopped at
// `a method of {struct} in the crate that declared it`. The body crosses to the
// dependent only if that path carries exactly one record and one method table.
// ---
fn main() {
    let mut outer = helper::Outer::new(1);
    let n = outer.add(0u8);
    println!("{}", n);
}
