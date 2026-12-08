// kind = "error"
// code = "E0382"
//
// A box whose value was moved out of it is moved: reading it again is rustc's
// "borrow of moved value", and the same code here.
// ---
struct N {
    id: i64,
}

fn main() {
    let b = Box::new(N { id: 1 });
    let p = *b;
    println!("{}", b.id);
    println!("{}", p.id);
}
