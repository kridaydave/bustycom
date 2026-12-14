// kind = "error"
// code = "E0119"
//
// `impl Tag for Option<i64>` beside `impl<T> Tag for Option<T>` is rustc's E0119:
// the parameter reaches every payload, `i64` included, so the two impls describe
// one type. The concrete impl is declared *first* here on purpose — an open
// container header used to be filed under its own head and paired with nothing, so
// this order was accepted silently while the other order was caught. Either order
// is the same conflict, and rustc names the type the two disagree on.
// ---
trait Tag {
    fn tag(&self) -> u32;
}

impl Tag for Option<i64> {
    fn tag(&self) -> u32 {
        9
    }
}

impl<T> Tag for Option<T> {
    fn tag(&self) -> u32 {
        5
    }
}

fn main() {
    println!("{}", 1);
}
