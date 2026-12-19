// kind = "error"
// code = "E0596"
// rustc_codes = ["E0596"]
//
// The shared receiver beside `mut_method_on_box_field`: `&self` lends the box
// and nothing behind it, so a `&mut self` method of the pointee has no place to
// borrow. rustc's `E0596`, named on the place the borrow is taken of — `*self.0`
// for the box, where the same program over a plain field names `self.inner`.
//
// The field spelling is the one the old refusal could not reach: the receiver
// read above refused every such place as a move (E0507) before the method was
// looked up, so a `&self` method reached a wrong sentence on one name and no
// sentence at all on another — `self.inner.bump(v)` here compiled and wrote a
// `&` method's field. Both spellings now refuse in rustc's words.
// ---
struct Counter {
    n: u64,
}

impl Counter {
    fn add(&mut self, v: u64) {
        self.n += v;
    }
}

struct Holder(Box<Counter>);

impl Holder {
    fn bad(&self, v: u64) {
        self.0.add(v);
    }
}

fn main() {
    let h = Holder(Box::new(Counter { n: 1 }));
    h.bad(2);
    println!("{}", h.0.n);
}
