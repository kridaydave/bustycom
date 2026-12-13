// kind = "pass"
// stdout = "false\n6\ntrue\ndiffer\n6 5\n"
// exit = 0
// ---
// A `String` field compared and then used again. rustc's `==` borrows both
// operands, so the text is still there afterwards; a build that reads a field by
// value copies its header, and the copy's drop frees the text the field still
// holds. Before this row `a.name.len()` printed `0` after the comparison and
// `a.name == a.name` was refused `E0382`.
//
// Every line depends on a field surviving a comparison: a length, a comparison
// against a literal, a comparison in an `if`, and both lengths at the end. A build
// that clobbers the field reads `0` on the second line, so this row pins the shape
// and not only an answer.

struct S {
    name: String,
}

fn main() {
    let a = S { name: String::from("keepme") };
    let b = S { name: String::from("other") };
    println!("{}", a.name == b.name);
    println!("{}", a.name.len());
    println!("{}", a.name == "keepme");
    if a.name == b.name {
        println!("same");
    } else {
        println!("differ");
    }
    println!("{} {}", a.name.len(), b.name.len());
}
