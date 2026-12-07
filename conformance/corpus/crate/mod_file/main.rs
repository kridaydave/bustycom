// kind = "pass"
// stdout = "12\n"
// exit = 0
//
// `mod shapes;` names a file beside the crate root, and a path in `main` crosses into
// it. A resolver that registered every file's names in one scope would pass this; one
// that did not load the file at all would not.
// ---
mod shapes;

fn main() {
    println!("{}", shapes::area(3, 4));
}
