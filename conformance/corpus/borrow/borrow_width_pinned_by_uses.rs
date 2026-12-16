// kind = "error"
// code = "E0308"
//
// The other side of `borrow_leaves_width_open`: leaving the width open lets a
// later statement settle it, and two statements that name different widths are
// still rustc's `E0308`. A build that stopped asking the question — accepting
// every width at once — would compile this, so the pair is what keeps the two
// directions apart: one annotation settles the literal to `u8`, and the next one
// disagrees with it at `i64`.
// ---
fn sw<T>(x: &mut T) {
    let _ = x;
}

fn main() {
    let mut a = 0;
    sw(&mut a);
    let n: u8 = a;
    let m: i64 = a;
    println!("{} {}", n, m);
}
