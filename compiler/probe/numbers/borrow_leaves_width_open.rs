// A borrow of a place leaves the place's width open: the unsuffixed literals
// handed to `&mut T` here are settled by the statement after the borrow, not by
// the borrow itself.
fn fill<T>(x: &mut T, v: T) {
    *x = v;
}

fn sw<T>(x: &mut T, y: &mut T) {
    core::mem::swap(x, y);
}

fn main() {
    let mut a = 0;
    fill(&mut a, 7u8);
    a = 9u8;
    println!("{}", a);

    let mut b = 0;
    let mut c = 1;
    sw(&mut b, &mut c);
    c = 5u8;
    println!("{} {}", b, c);

    let mut d = 0;
    fill(&mut d, -3i64);
    d = d * 2;
    println!("{}", d);

    let mut e = 0;
    let r = &mut e;
    *r = 4u16;
    println!("{}", e);
}
