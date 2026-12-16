// kind = "error"
// code = "E0382"
//
// The field a by-value receiver took is gone from the binding it came out of: a
// second read of that field is rustc's "use of moved value: `w.name`". The sibling
// fields stay readable, and this is the direction the partial move must not widen
// into — a read of the field that left is not a second owner's read.
// ---
struct Owned {
    name: String,
    level: u8,
}

impl Owned {
    fn take(self) -> String {
        self.name
    }
}

struct Holder {
    owned: Owned,
    id: u8,
}

fn main() {
    let h = Holder { owned: Owned { name: String::from("ab"), level: 1 }, id: 9 };
    let first = h.owned.take();
    let again = h.owned.take();
    println!("{} {} {}", first, again, h.id);
}
