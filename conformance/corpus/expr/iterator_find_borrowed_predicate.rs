// kind = "pass"
// stdout = "Some(2)\nSome(3)\nSome(2)\nSome(3)\nSome(1)\nSome(3)\n"
// exit = 0
//
// `Iterator::find` hands its predicate `&Self::Item` — rustc's `find<P: FnMut(&Self::Item)
// -> bool>` — and this build handed it the item, so `|&x|` over `usize` items was
// refused as "mismatched types: expected `usize`, found a reference pattern". That
// is clap_lex's `ext.rs:198`, `(0..=n).find(|&x| bytes[x..].starts_with(..))`, and it
// is the wall in front of every other crate in the distance tree.
//
// `find` is the only consumer whose predicate borrows: `position` and `map` take the
// item by value, and the `position` line below is the control that it still does —
// `|&x|` there stays a reference pattern over a `usize` and stays refused.
//
// `is_three` is a function item of type `fn(&usize) -> bool`, which only meets
// `into_iter().find` if the predicate's parameter really is the item behind one
// borrow.
// ---
fn is_three(n: &usize) -> bool {
    *n == 3
}

fn main() {
    let v = vec![1usize, 2, 3];
    println!("{:?}", (0..=3usize).find(|&x| x > 1));
    println!("{:?}", v.iter().cloned().find(is_three));
    println!("{:?}", v.iter().cloned().find(|x| *x == 2));
    println!("{:?}", v.iter().find(|x| **x == 3));
    println!("{:?}", v.iter().position(|x| *x == 2));
    println!("{:?}", v.into_iter().find(is_three));
}
