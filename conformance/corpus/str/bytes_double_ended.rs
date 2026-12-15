// kind = "pass"
// stdout = "Some(169)\nSome(97)\nSome(195)\nNone\n99 98 97 \n"
// exit = 0
//
// `core::str::Bytes` walks from the end as well as from the front, which is
// rustc's `DoubleEndedIterator for Bytes` and what `.rev()` is built on. A byte
// step is one byte whichever end it comes from, so `"aé"` — 97, 195, 169 — hands
// back 169 from the back, then 97 from the front, then 195, and the window is
// spent; the two directions share one window rather than two counters.
//
// The third line is the one a front-only implementation gets wrong: after the
// front step the remainder is one byte, and the back step must still land on
// 195. The last line is the checker's `Rev<Bytes>`, which asks the type's own
// `next_back` for each step.
// ---
fn main() {
    let mut b = "aé".bytes();
    println!("{:?}", b.next_back());
    println!("{:?}", b.next());
    println!("{:?}", b.next_back());
    println!("{:?}", b.next_back());
    for x in "abc".bytes().rev() {
        print!("{} ", x);
    }
    println!("");
}
