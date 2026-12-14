// kind = "pass"
// stdout = "Some(1)\nSome(2)\nNone\nNone\n"
// exit = 0
//
// `Iterator::fuse` as a value, walked by `next` four times. The chain has two
// items, so the third and fourth calls answer `None` — and a fused iterator must
// keep answering it. `serde_core` builds one of these (`iter.fuse()`) and stores
// it in a field typed `iter::Fuse<I>`, so the constructor and the walk are what
// the crate asks for; nothing prints before the four answers, so no neighbouring
// row can stand in for a wrong one.
// ---
fn main() {
    let mut it = [1i64, 2].iter().copied().fuse();
    for _ in 0..4 {
        match it.next() {
            Some(v) => println!("Some({})", v),
            None => println!("None"),
        }
    }
}
