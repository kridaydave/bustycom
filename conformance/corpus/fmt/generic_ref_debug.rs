// kind = "pass"
// stdout = "\"hello\"\n\"world\"\n[1, 2, 3]\nPoint { x: 3, y: 4 }\n"
// exit = 0
//
// A generic `&T` printing the pointee it actually has, for `T` a `String`, the
// unsized `str`, a slice of a vector's bytes, and a struct. Each call binds `T`
// from the value, and `{:?}` of the resulting reference reads the pointee back:
// a `&String` one word over its buffer, a `&str` the two-word pair, a `&[u8]`
// the pair a slice is, and a `&Point` one word over the struct. This is the
// shape that used to fault: `&&str` was read as the `&str` it displays as, so a
// a `&T` whose pointee is a `&str` filled the pair's length from the stack word beside it.
// ---
use core::fmt::Debug;

#[derive(Debug)]
struct Point {
    x: i64,
    y: i64,
}

fn show<T: ?Sized + Debug>(x: &T) {
    println!("{:?}", x);
}

fn main() {
    let s = String::from("hello");
    show(&s);
    let r: &str = "world";
    show(r);
    let v = vec![1u8, 2, 3];
    let sl: &[u8] = &v[..];
    show(sl);
    show(&Point { x: 3, y: 4 });
}
