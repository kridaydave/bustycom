// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A struct field whose type is an associated type: the field type moves into
// the instantiation, which is where the layout is laid out, so the declaration
// is read as written and the instantiation is what gets a size.
// ---
trait Sealed {
    type Buffer;
    fn write(self) -> i64;
}

struct Holder<T: Sealed> {
    b: T::Buffer,
}

struct Buf {
    n: i64,
}

impl Sealed for u8 {
    type Buffer = Buf;
    fn write(self) -> i64 {
        7
    }
}

fn main() {
    let h: Holder<u8> = Holder { b: Buf { n: 3 } };
    println!("{}", h.b.n);
}
