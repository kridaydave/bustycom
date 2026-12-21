// kind = "pass"
// stdout = "9 [4, 2, 3]\n"
// exit = 0
//
// `&mut v[0]` taken once per iteration of a `for` loop: one source occurrence, one
// region per iteration, each ending before the next begins. A check that keys the
// loan on the expression rather than on the region reads the third iteration as a
// third loan of one place and refuses a program rustc runs.
// ---
fn main() {
    let mut v = vec![1u8, 2, 3];
    let mut total = 0u8;
    for _ in 0..3 {
        let r = &mut v[0];
        *r += 1;
        total += *r;
    }
    println!("{} {:?}", total, v);
}
