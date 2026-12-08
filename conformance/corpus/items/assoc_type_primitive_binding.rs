// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// A binding of a primitive type, named through `&mut T::Buffer`: the reference is
// to the number the binding gave, which is what a `&i64` is everywhere else.
// ---
trait Sealed {
    type Buffer;
    fn write(self, buf: &mut Self::Buffer) -> i64;
}

impl Sealed for u8 {
    type Buffer = i64;
    fn write(self, buf: &mut Self::Buffer) -> i64 {
        *buf = *buf + self as i64;
        *buf
    }
}

fn fill<T: Sealed>(v: T, buf: &mut T::Buffer) -> i64 {
    v.write(buf)
}

fn main() {
    let mut x: i64 = 41;
    println!("{}", fill(1u8, &mut x));
}
