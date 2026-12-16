// Const promotion cannot place a value whose type has a destructor: the storage is
// read-only data the program never drops, so the destructor would have to run on a
// value the caller still points at. rustc refuses the reference with E0515 rather
// than leave a `Drop` that never runs.
trait Show {
    fn show(&self) -> i64;
}

struct Gone(i64);

impl Drop for Gone {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

impl Show for Gone {
    fn show(&self) -> i64 {
        self.0
    }
}

fn make() -> &'static dyn Show {
    &Gone(1)
}

fn main() {
    println!("{}", make().show());
}
