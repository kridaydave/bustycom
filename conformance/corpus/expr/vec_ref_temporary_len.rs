// kind = "pass"
// stdout = "3\n2\n"
// exit = 0
//
// A reference to a vector *returned from a generic function* and asked for its
// length straight away, at two element types. The checker is happy - it hands the
// back end a `&Vec<T>` whose pointee is the vector's three words - but a reference
// whose pointee is a vector reaches the sequence walk as an address one step away
// from those words, and the walk knew how to step through a reference to an array
// and not through a reference to a vector. The binding form of the same call
// already worked, which is why this row has to be a temporary: a named `let`
// materialises the vector's own row and never takes the reference path at all.
// ---
fn pass_through<T>(v: &Vec<T>) -> &Vec<T> {
    v
}

fn main() {
    let mut v: Vec<u8> = Vec::new();
    v.push(9);
    v.push(8);
    v.push(7);
    println!("{}", pass_through(&v).len());
    let mut w: Vec<i64> = Vec::new();
    w.push(70);
    w.push(71);
    println!("{}", pass_through(&w).len());
}
