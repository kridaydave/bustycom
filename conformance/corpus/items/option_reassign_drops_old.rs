// kind = "pass"
// stdout = "drop first\nnone\ndrop second\nthird\ndrop third\n"
// exit = 0
//
// An assignment over a binding releases what it held before the store, and for
// an `Option` that means the payload behind the tag: the binding held a live
// `D`, so its
// destructor runs at the assignment, not at the end of the scope. `None` stores
// an empty option and releases nothing further; the payload of the last
// `Some` runs at the end of `main`.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let mut o: Option<D> = Some(D("first"));
    o = None;
    println!("none");
    o = Some(D("second"));
    o = Some(D("third"));
    println!("third");
}
