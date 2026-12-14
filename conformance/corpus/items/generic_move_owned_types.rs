// kind = "pass"
// stdout = "text\n2 one\n"
// exit = 0
//
// A generic function that takes its argument by value, instantiated at `String` and
// at `Vec<String>`: both instantiations **move**, and the value that moved is read
// once by the body's new owner. It is the other half of the `is_copy` fix — a
// predicate that refused these would be as wrong as one that copied them, and both
// compilers have to agree on what the program prints.
//
// Its release is what the row is for: a copy of either header frees one buffer twice
// (`free(): double free detected`), so a pass here under valgrind is the claim that
// the value moved.
// ---
fn consume<T>(x: T) -> T {
    x
}

fn main() {
    let s = String::from("text");
    let moved = consume(s);
    println!("{}", moved);

    let mut v: Vec<String> = Vec::new();
    v.push(String::from("one"));
    v.push(String::from("two"));
    let moved = consume(v);
    println!("{} {}", moved.len(), moved[0]);
}
