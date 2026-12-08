// kind = "pass"
// stdout = "8\n9\n"
// exit = 0
//
// A captured `&mut T` is written through without the binding being `mut`, exactly as
// a write through a borrow is outside a closure.
// ---
struct P {
    x: i64,
}

fn main() {
    let mut p = P { x: 7 };
    let r = &mut p;
    let mut f = || {
        r.x = r.x + 1;
        r.x
    };
    println!("{}", f());
    println!("{}", f());
}
