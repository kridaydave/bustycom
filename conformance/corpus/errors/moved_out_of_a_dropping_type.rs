// kind = "error"
// code = "E0509"
//
// ---
// A value with a `Drop` impl may not have a field moved out of it, and a box's
// pointee sits at the address that owner's destructor reads: taking it out would
// leave `drop` releasing a value somebody else owns. rustc answers E0509 naming
// the type, and the rule belongs beside the move itself rather than in the box
// machinery — `expr/moved_out_of_a_box_field.rs` is the same program over a type
// with no destructor.
struct D(Box<String>);

impl Drop for D {
    fn drop(&mut self) {
        println!("dropped");
    }
}

fn f(d: D) -> String {
    *d.0
}

fn main() {
    println!("{}", f(D(Box::new(String::from("x")))));
}
