// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
//
// A user type's own `iter_mut` method is not the sequence adapter: calling it
// through a `&mut` reference must not require the binding itself to be mutable.
struct S {
    x: i32,
}

impl S {
    fn iter_mut(&mut self) -> i32 {
        self.x
    }
}

fn main() {
    let mut s = S { x: 7 };
    let r = &mut s;
    println!("{}", r.iter_mut());
}
