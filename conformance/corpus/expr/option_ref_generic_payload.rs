// kind = "pass"
// stdout = "5 1 7\n"
// exit = 0
//
// `Option<&'a T>` where the pointee is the enclosing item's own parameter: the
// payload is a thin address and the parameter is what instantiation substitutes.
// A borrowing getter (`Slot::get`) and a borrowing slice probe (`first`) both
// answer it, and the three arms below separate the three answers — a value, an
// absent one, and one read back through the payload — so a compiler that answered
// `None` for every arm or dropped the dereference prints a different line.
// ---
struct Slot<'a, T> {
    cell: &'a T,
}

impl<'a, T> Slot<'a, T> {
    fn get(&self) -> Option<&'a T> {
        Some(self.cell)
    }
}

fn first<'a, T>(items: &'a [T]) -> Option<&'a T> {
    if items.len() == 0 {
        return None;
    }
    Some(&items[0])
}

fn main() {
    let slot = Slot { cell: &5i32 };
    let a = match slot.get() {
        Some(v) => *v,
        None => -1,
    };
    let empty: Vec<u8> = Vec::new();
    let b = match first(&empty[..]) {
        Some(_) => 0,
        None => 1,
    };
    let three = [7i32, 8, 9];
    let c = match first(&three[..]) {
        Some(v) => *v,
        None => -1,
    };
    println!("{} {} {}", a, b, c);
}
