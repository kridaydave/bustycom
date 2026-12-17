// kind = "error"
// code = "E0308"
//
// ---
// An unsizing is not a `Deref`, so it is not a step of the chain
// `borrow/let_deref_coercion_chain.rs` walks past the first: `&Box<[u8; 2]>` is
// not a `&[u8]`. The array is reached through the box's `Deref`, and `[u8; 2]`'s
// own route to `[u8]` is an unsizing, which rustc applies to the referent of the
// reference written and not to a type one dereference away. Written without the
// box (`let r: &[u8] = &arr;`) the same array unsizes, which is the first step
// and the one `coerce` has always had.
fn main() {
    let boxed: Box<[u8; 2]> = Box::new([1u8, 2]);
    let r: &[u8] = &boxed;
    println!("{:?}", r);
}
