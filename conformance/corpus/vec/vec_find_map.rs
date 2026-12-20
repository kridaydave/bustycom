// kind = "pass"
// stdout = "Some(9)\nNone\n30\nSome(2)\nSome(8)\nSome(\"bb\")\nSome(9)\nSome(3)\n"
// exit = 0
//
// `find_map` — `filter_map`'s closure at `find`'s terminal. rustc's signature is
// `FnMut(Self::Item) -> Option<B>`, so the item reaches the closure by value (not
// through the borrow `find`'s predicate takes) and the first `Some` the closure
// answers ends the walk with that payload; a chain nothing matches answers `None`.
//
// Before this case the call was refused by name — `find_map` was in
// `core::iter::Iterator`'s shipped surface and not in this build's consumer table,
// so a chain fell past `iter_chain_call` to the `Vec` method table's fallback and
// printed `` `find_map` on a `Vec` that is not a place ``.
//
// The shapes are the ones a caller writes, and each is the shape where one of the
// two questions this terminal asks is answered by something other than the closure:
//
// - the answer written at a `let` and in a function's return position are what
//   settles `B` the way rustc's inference does, so `Some(9)` there is a `u32` and
//   not rustc's fallback `i32` (this is the wall's own line, written by a caller);
// - a chain nothing matches, which is `None` rather than a read of a slot no turn
//   filled;
// - the answer taken out with `unwrap`, which is the value the payload is;
// - an address payload out of an `iter()` (`Option<&u8>`), which is the payload the
//   closure answered rather than the pointee by value;
// - an owned payload, a walk behind a `filter`, an owned `into_iter()` walk whose
//   items are values, and an array.
//
// The refusal this cannot become is beside it: a closure that answers a value
// where the signature wants `Option<B>` is rustc's `E0308`, and this build reports
// that code with either the written type or rustc's `Option<_>`
// (`errors/vec_find_map_closure_without_option.rs`).
// ---
fn first_over(v: &[u8]) -> Option<u32> {
    v.iter().find_map(|x| if *x == 2 { Some(9u32) } else { None })
}

fn main() {
    let v = vec![1u8, 2, 3];
    let r: Option<u32> = v.iter().find_map(|x| if *x == 2 { Some(9u32) } else { None });
    println!("{:?}", r);
    let missed: Option<u32> = v.iter().find_map(|x| if *x == 9 { Some(1u32) } else { None });
    println!("{:?}", missed);
    println!("{}", v.iter().find_map(|x| if *x == 3 { Some((*x as u32) * 10) } else { None }).unwrap());
    let held: Option<&u8> = v.iter().find_map(|x| if *x > 1 { Some(x) } else { None });
    println!("{:?}", held);
    let owned = vec![1i64, 2, 3, 4];
    println!("{:?}", owned.into_iter().filter(|x| *x % 2 == 0).find_map(|x| if x > 2 { Some(x * 2) } else { None }));
    let names = vec![String::from("a"), String::from("bb")];
    println!("{:?}", names.iter().find_map(|s| if s.len() == 2 { Some(s.clone()) } else { None }));
    println!("{:?}", first_over(&v));
    let arr = [1u8, 2, 3];
    println!("{:?}", arr.iter().find_map(|x| if *x == 2 { Some(*x as i32 + 1) } else { None }));
}
