// kind = "error"
// code = "E0133"
// ---
//
// The other side of `unsafe_method_in_closure`: a closure written *outside* the
// `unsafe` block and called inside it. The block covers the call, not the body the
// call runs, so the `unsafe fn` the body calls needs a block of its own and rustc
// refuses at the body. Carrying the creating scope's depth only where the closure
// was written keeps this an `E0133` rather than accepting it.
struct One {
    needle: u8,
}

fn take<F: Fn(usize, usize) -> Option<usize>>(f: F) -> Option<usize> {
    f(0, 1)
}

impl One {
    unsafe fn find_raw(&self, start: usize, end: usize) -> Option<usize> {
        if start < end && self.needle > 0 {
            Some(start)
        } else {
            None
        }
    }

    fn find(&self) -> Option<usize> {
        let inner = |s: usize, e: usize| self.find_raw(s, e);
        unsafe { take(inner) }
    }
}

fn main() {
    let one = One { needle: 1 };
    println!("{:?}", one.find());
}
