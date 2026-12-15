// kind = "pass"
// stdout = "5\n3 4\n10\n20\n30\n"
// exit = 0
//
// A written `&P` where the scrutinee is itself a reference: a `let` binding, a
// tuple pattern over a reference to a pair, and an `if let` over an indexed place.
// The reference the pattern names is the one the value already is, so the bindings
// are the pointee's and the reference keeps its owner.
// ---
fn main() {
    let n = 5i32;
    let &copy = &n;
    println!("{}", copy);
    let pair = (3u8, 4u16);
    let r = &pair;
    match r {
        &(a, b) => println!("{} {}", a, b),
    }
    let table = [10i32, 20, 30];
    let mut i = 0usize;
    while i < table.len() {
        if let &v = &table[i] {
            println!("{}", v);
        }
        i += 1;
    }
}
