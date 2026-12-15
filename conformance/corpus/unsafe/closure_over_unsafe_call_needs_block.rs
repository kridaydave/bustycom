// kind = "error"
// code = "E0133"
//
// The sibling pass case with the `unsafe` block taken away. It must keep refusing:
// an `unsafe fn` called through a closure with no block anywhere is `E0133`, and a
// build that accepts it has removed the check rather than taught the closure to
// inherit the block. The call is a plain `unsafe fn` over a captured pointer — the
// shape that compiled with no check at all before the fix, because the bare-name
// call path never asked whether the callee was unsafe.
// ---
unsafe fn distance(start: *const u8, end: *const u8) -> usize {
    (end as usize) - (start as usize)
}

fn search(f: impl Fn() -> usize) -> usize {
    f()
}

fn main() {
    let hay = [1u8, 2, 3];
    let start = hay.as_ptr();
    let end = unsafe { hay.as_ptr().add(hay.len()) };
    println!("{}", search(move || distance(start, end)));
}
