// kind = "pass"
// stdout = "1 2 [2, 3]\n2 10\n"
// exit = 0
//
// `into_iter()` and `iter()` answer the types rustc answers, in a position that
// names nothing and lets the demand arrive at the *use* — a field of
// `alloc::vec::IntoIter`, a later `let` of `core::slice::Iter`. Both calls used to
// be answered only where the position named the type, so `let mut rest =
// rest.into_iter();` bound the vector itself: the call was accepted and its answer
// was the wrong type, which surfaced one statement later as an `E0308` about the
// field (`anyhow`'s `ChainState::Buffered`, `chain.rs:68`). The walk is the shipped
// struct here, so `next` on it is the cursor step and the elements come out in
// order and then `None`.
// ---
extern crate alloc;

struct Buffered {
    rest: alloc::vec::IntoIter<u8>,
}

fn main() {
    let v: Vec<u8> = vec![1, 2, 3];
    let mut rest = v.into_iter();
    let head = rest.next().unwrap();
    let held = Buffered { rest };
    println!("{} {} {:?}", head, held.rest.len(), held.rest.as_slice());

    let w: Vec<u8> = vec![10, 20];
    let viewed = w.iter();
    let walk: core::slice::Iter<u8> = viewed;
    println!("{} {}", walk.len(), walk.as_slice()[0]);
}
