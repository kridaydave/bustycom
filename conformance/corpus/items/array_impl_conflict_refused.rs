// kind = "error"
// code = "E0119"
//
// `impl<T> Tag for [T; 2]` beside `impl Tag for [i64; 2]` is rustc's E0119: the
// element parameter reaches `i64`, and the length is written on both sides, so the
// two headers describe one type. The array arm settled the template at a call but
// the coherence pass filed the open header under its own `Plain` head, where it was
// paired with nothing and the pair was accepted silently. This row is the array
// half of that fix.
// ---
trait Tag {
    fn tag(&self) -> u32;
}

impl<T> Tag for [T; 2] {
    fn tag(&self) -> u32 {
        5
    }
}

impl Tag for [i64; 2] {
    fn tag(&self) -> u32 {
        9
    }
}

fn main() {
    println!("{}", 1);
}
