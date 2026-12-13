// kind = "error"
// code = "E0592"
//
// A name written the two ways is one name: the method an expansion writes and
// the method the block writes by hand are `E0592` together, exactly as two
// written `fn get`s are (`items/impl_duplicate_written.rs` is that pair). An
// expansion that landed in a list of its own would compile this program.
// ---
struct S {
    v: i64,
}

macro_rules! get {
    () => {
        fn get(&self) -> i64 { self.v }
    };
}

impl S {
    get!();
    fn get(&self) -> i64 {
        self.v + 1
    }
}

fn main() {
    let s = S { v: 7 };
    println!("{}", s.get());
}
