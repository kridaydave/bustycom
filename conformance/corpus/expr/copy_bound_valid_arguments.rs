// kind = "pass"
// stdout = "7 c true 7 1 [1, 2, 3] 7\n"
// exit = 0
//
// What a marker bound admits: the scalars, a shared reference, a tuple and an
// array of scalars, and a struct that derives `Copy` — each of them through the
// call whose bound is now asked.
// ---
#[derive(Clone, Copy)]
struct P {
    x: i32,
}

fn g<T: Copy>(x: T) -> T {
    x
}

fn main() {
    let a = g(7i32);
    let b = g('c');
    let c = g(true);
    let d = g(P { x: 7 });
    let e = g((1i32, 2i32));
    let f = g([1u8, 2, 3]);
    let h = g(&a);
    println!("{} {} {} {} {} {:?} {}", a, b, c, d.x, e.0, f, *h);
}
