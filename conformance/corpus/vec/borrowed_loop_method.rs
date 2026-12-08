// kind = "error"
// code = "E0502"
//
// A `&mut self` method that grows the vector a live `for` is reading: the call
// takes the whole value, so it is the same borrow conflict as writing the field
// directly, and rustc refuses it with E0502.
// ---
struct Hold {
    items: Vec<i64>,
}

impl Hold {
    fn add(&mut self, x: i64) {
        self.items.push(x);
    }
}

fn main() {
    let mut h = Hold { items: Vec::new() };
    h.items.push(1);
    h.items.push(2);
    let mut total = 0;
    for x in &h.items {
        h.add(4);
        total = total + x;
    }
    println!("{}", total);
}
