// kind = "pass"
// stdout = "8 8\n4 4\n"
// exit = 0
//
// A receiver on a builtin inside a generic `impl`: the block's parameter is the
// trait's, not the self type's, so the method's `&self` has to be the borrow of
// `String` while the argument `A` is still open. The `u32` impl beside it is the
// same header on a number, which this build already had.
// ---
trait Tagged<A> {
    fn tagged(&self, tag: A) -> usize;
}

impl<A> Tagged<A> for String {
    fn tagged(&self, _tag: A) -> usize {
        self.len() + 5
    }
}

impl<A> Tagged<A> for u32 {
    fn tagged(&self, _tag: A) -> usize {
        4
    }
}

fn main() {
    let s = String::from("abc");
    println!("{} {}", s.tagged(1i64), s.tagged('z'));
    println!("{} {}", 4u32.tagged(1i64), 4u32.tagged("w"));
}
