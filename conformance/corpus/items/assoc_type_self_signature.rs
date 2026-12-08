// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `Self::Buffer` in a method *signature* of an impl that binds nothing resolves
// through the block's own trait and its supertraits, not through every trait that
// declares the name: `Other` also declares `Buffer` for the same type, and that is
// not this block's to read.
// ---
trait Sealed {
    type Buffer;
}

trait Enc: Sealed {
    fn e(self) -> Self::Buffer;
}

trait Other {
    type Buffer;
}

struct A {
    v: u32,
}

impl Sealed for A {
    type Buffer = u32;
}

impl Other for A {
    type Buffer = i64;
}

impl Enc for A {
    fn e(self) -> Self::Buffer {
        3u32
    }
}

fn main() {
    println!("{}", A { v: 1 }.e());
}
